//! Offline release approval, staged evidence and one-shot handoff with ephemeral keys.

#[path = "p3_09_release/loopback.rs"]
mod loopback;
mod p3_09_support;

use atrium_contracts::updates::{
    TrustedUpdateKeys, UpdateJobStatus, WorkerUpdateJobDispatch, canonical_manifest_bytes,
};
use atrium_worker::exec;
use atrium_worker::update::delivery::{MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use atrium_worker::update::{UpdateExecutor, UpdateVerifierConfig, parse_trusted_keys};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use p3_09_support::{
    EXPECTED_COMMIT, FixtureFetcher, RecordingDrainGate, RecordingRestartRequester, TARGET_VERSION,
    TestEnv, fixture_bundle, seed_old_release, sha256_prefixed, wire_ts,
};
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::{collections::BTreeMap, fs, sync::Arc};

const BASE: &str = "https://updates.atrium.invalid/";

fn key() -> Ed25519KeyPair {
    let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap()
}

fn keys(pair: &Ed25519KeyPair) -> TrustedUpdateKeys {
    let encoded = STANDARD.encode(pair.public_key().as_ref());
    parse_trusted_keys(&format!("release=ed25519:{encoded}")).unwrap()
}

fn sign(dispatch: &mut WorkerUpdateJobDispatch, pair: &Ed25519KeyPair) -> String {
    let signed = &mut dispatch.signed_manifest;
    let bytes = canonical_manifest_bytes(&signed.manifest).unwrap();
    signed.signing_key_id = "release".into();
    signed.signature = format!("ed25519:{}", STANDARD.encode(pair.sign(&bytes).as_ref()));
    dispatch.payload = signed
        .manifest
        .to_update_command_payload(&signed.signature)
        .unwrap();
    sha256_prefixed(&bytes).as_str().to_owned()
}

fn approval(pair: &Ed25519KeyPair, pin: &str) -> UpdateVerifierConfig {
    UpdateVerifierConfig::approved(keys(pair), |name| match name {
        MANIFEST_PIN_ENV | RESTART_APPROVAL_ENV => Some(pin.into()),
        RELEASE_BASE_ENV => Some(BASE.into()),
        _ => None,
    })
    .unwrap()
}

#[test]
fn incomplete_or_unsafe_approval_never_enables_delivery() {
    let pair = key();
    let pin = format!("sha256:{}", "a".repeat(64));
    for (field, invalid) in [
        (MANIFEST_PIN_ENV, None),
        (RESTART_APPROVAL_ENV, None),
        (RESTART_APPROVAL_ENV, Some("exit")),
        (RELEASE_BASE_ENV, None),
        (RELEASE_BASE_ENV, Some("http://updates.invalid/")),
        (RELEASE_BASE_ENV, Some("https://secret@updates.invalid/")),
        (RELEASE_BASE_ENV, Some("https://updates.invalid/no-slash")),
    ] {
        let error = UpdateVerifierConfig::approved(keys(&pair), |name| {
            if name == field {
                invalid.map(str::to_owned)
            } else if name == RELEASE_BASE_ENV {
                Some(BASE.into())
            } else {
                Some(pin.clone())
            }
        })
        .unwrap_err();
        assert!(!error.to_string().contains("secret"));
    }
    for bad in [
        TrustedUpdateKeys::default(),
        parse_trusted_keys("release=fixture").unwrap(),
    ] {
        assert!(
            UpdateVerifierConfig::approved(bad, |name| {
                Some(if name == RELEASE_BASE_ENV {
                    BASE.into()
                } else {
                    pin.clone()
                })
            })
            .is_err()
        );
    }
}

#[test]
fn signed_release_rejects_another_key_pin_or_source_before_drain() {
    let env = TestEnv::new();
    let root = env.data_dir.join("updates");
    let (old, _) = seed_old_release(&root);
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let mut dispatch = bundle.dispatch;
    let pair = key();
    let pin = sign(&mut dispatch, &pair);
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let drain = Arc::new(RecordingDrainGate::drained(0));
    let executor = |config| {
        UpdateExecutor::new(
            &root,
            config,
            fetcher.clone(),
            drain.clone(),
            restart.clone(),
            1024 * 1024,
        )
    };
    let now = wire_ts(1_800_000_100);
    let valid = || executor(approval(&pair, &pin));
    assert_eq!(
        executor(approval(&key(), &pin))
            .execute(&dispatch, now)
            .error_code(),
        Some("invalid_signature")
    );
    let mut other = dispatch.clone();
    other.signed_manifest.manifest.renderers[0].adapter_version = "4.0.0".into();
    sign(&mut other, &pair);
    assert_eq!(
        valid().execute(&other, now).error_code(),
        Some("hash_mismatch")
    );
    other.signed_manifest.manifest.dependencies[0].artifact_url =
        "https://elsewhere.invalid/secret".into();
    let other_pin = sign(&mut other, &pair);
    let report = executor(approval(&pair, &other_pin)).execute(&other, now);
    assert_eq!(report.error_code(), Some("manifest_invalid"));
    assert!(!format!("{report:?}").contains("secret"));
    let mut bad = dispatch.clone();
    bad.signed_manifest.signature = "fixture:v1:bad".into();
    bad.payload
        .signature
        .clone_from(&bad.signed_manifest.signature);
    assert_eq!(
        valid().execute(&bad, now).error_code(),
        Some("invalid_signature")
    );
    assert_eq!(valid().current_pointer().unwrap().release_id, old);
    assert_eq!(drain.calls(), 0);
    assert_eq!(fetcher.calls(), 0);
}

#[test]
fn exact_signed_release_requires_approval_and_consumes_restart_once() {
    let env = TestEnv::new();
    let root = env.data_dir.join("updates");
    seed_old_release(&root);
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let mut dispatch = bundle.dispatch;
    let pair = key();
    let pin = sign(&mut dispatch, &pair);
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let drain = Arc::new(RecordingDrainGate::drained(0));
    let now = wire_ts(1_800_000_100);
    let valid = || {
        UpdateExecutor::new(
            &root,
            approval(&pair, &pin),
            fetcher.clone(),
            drain.clone(),
            restart.clone(),
            1024 * 1024,
        )
    };
    let old_pointer = fs::read(root.join("current")).unwrap();
    let mut newer = valid().current_pointer().unwrap();
    newer.version = "999.0.0".into();
    fs::write(root.join("current"), serde_json::to_vec(&newer).unwrap()).unwrap();
    assert_eq!(
        valid().execute(&dispatch, now).error_code(),
        Some("install_conflict")
    );
    assert_eq!(valid().current_pointer().unwrap(), newer);
    assert_eq!(fetcher.calls(), 0);
    fs::write(root.join("current"), old_pointer).unwrap();
    let report = valid().execute(&dispatch, now);
    assert!(report.succeeded(), "{report:?}");
    assert_eq!(report.restart_exit_code, Some(75));
    let pointer = valid().current_pointer().unwrap();
    assert_eq!(pointer.manifest_hash, pin);
    let release = root.join("releases").join(&pointer.release_id);
    assert_eq!(
        fs::read(release.join("worker/atrium-worker")).unwrap(),
        bundle.artifacts["worker"]
    );
    assert_eq!(
        fs::read_to_string(release.join("delivery")).unwrap(),
        dispatch.job_id
    );
    let receipt = root.join(format!("restart-{}", &pin[7..]));
    assert_eq!(fs::read_to_string(receipt).unwrap(), dispatch.job_id);
    dispatch.status = UpdateJobStatus::Installed;
    dispatch.attempt += 1;
    assert_eq!(
        valid().execute(&dispatch, now).error_code(),
        Some("install_conflict")
    );
    assert_eq!(valid().current_pointer().unwrap(), pointer);
    assert_eq!(fetcher.calls(), 5);
    assert_eq!(restart.plans.lock().unwrap().len(), 1);

    // Reconstruct the pre-handoff point in a separate disposable root: the
    // pointer and job binding are durable, but no restart was requested yet.
    let pending = env.data_dir.join("pending");
    let pending_release = pending.join("releases").join(&pointer.release_id);
    for path in [
        "delivery",
        "manifest.json",
        "worker/atrium-worker",
        "renderers/static-html/adapter",
        "renderers/playwright-web/adapter",
        "renderers/blazor-static/adapter",
        "dependencies/runtime-deps/bundle",
    ] {
        let destination = pending_release.join(path);
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(release.join(path), destination).unwrap();
    }
    fs::copy(root.join("current"), pending.join("current")).unwrap();
    let resumed = UpdateExecutor::new(
        pending,
        approval(&pair, &pin),
        fetcher.clone(),
        drain,
        restart.clone(),
        1024 * 1024,
    );
    let mut different = dispatch.clone();
    different.job_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98".into();
    assert_eq!(
        resumed.execute(&different, now).error_code(),
        Some("install_conflict")
    );
    let report = resumed.execute(&dispatch, now);
    assert!(report.succeeded() && report.already_installed, "{report:?}");
    assert_eq!(fetcher.calls(), 5);
    assert_eq!(restart.plans.lock().unwrap().len(), 2);
}
