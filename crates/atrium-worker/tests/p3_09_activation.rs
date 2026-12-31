//! Offline managed launcher and configuration regression tests.
#![cfg(target_os = "linux")]
#[path = "p3_09_activation/ack.rs"]
mod ack;
#[path = "p3_09_activation/control.rs"]
mod control;
#[path = "p3_09_activation/direct.rs"]
mod direct;
#[path = "p3_09_activation/exit.rs"]
mod exit;
mod p3_09_support;
#[path = "p3_09_activation/wire.rs"]
mod wire;

use atrium_contracts::updates::{WorkerUpdateJobDispatch, canonical_manifest_bytes};
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_BIN_ENV, REPO_ROOT_ENV, SERVER_URL_ENV, TMP_ROOT_ENV, TOKEN_FILE_ENV,
    TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV,
};
use atrium_worker::update::bridge::WorkerUpdateBridge;
use atrium_worker::update::delivery::{MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use atrium_worker::update::policy::UPDATE_JOB_ENV;
use atrium_worker::update::policy::{UPDATE_TRUSTED_KEYS_ENV, UPDATE_TRUSTED_KEYS_FILE_ENV};
use atrium_worker::update::{UpdateVerifierConfig, WorkerUpdateConfig, parse_trusted_keys};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use p3_09_support::{
    EXPECTED_COMMIT, FixtureFetcher, RecordingDrainGate, RecordingRestartRequester, fixture_bundle,
    now_ts, sha256_prefixed, wire_ts,
};
use p3_09_support::{TestEnv, WORKER_TOKEN};
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::process::Command;
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    sync::Arc,
};

fn worker(env: &TestEnv) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_atrium-worker"));
    cmd.env_clear()
        .env(SERVER_URL_ENV, "http://127.0.0.1:9")
        .env(TOKEN_FILE_ENV, &env.token_file)
        .env(DATA_DIR_ENV, &env.data_dir)
        .env(REPO_ROOT_ENV, &env.repo_root)
        .env(WORKTREE_ROOT_ENV, &env.worktree_root)
        .env(TMP_ROOT_ENV, &env.tmp_root)
        .env(TOOLCHAIN_PATH_ENV, env.toolchain_path_string())
        .env(OPENCODE_BIN_ENV, "missing-opencode");
    cmd
}

#[test]
fn check_config_validates_release_settings_before_success() {
    let env = TestEnv::new();
    let mut cmd = worker(&env);
    cmd.arg("--check-config");
    assert!(cmd.output().unwrap().status.success());
    cmd.env(MANIFEST_PIN_ENV, "sensitive-invalid");
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert!(!format!("{out:?}").contains("sensitive-invalid"));
    assert!(!format!("{out:?}").contains(WORKER_TOKEN));
    for key in [
        RELEASE_BASE_ENV,
        RESTART_APPROVAL_ENV,
        UPDATE_TRUSTED_KEYS_ENV,
        UPDATE_TRUSTED_KEYS_FILE_ENV,
    ] {
        let out = cmd.env(key, "sensitive-invalid").output().unwrap();
        assert_eq!(out.status.code(), Some(3));
        assert!(!format!("{out:?}").contains("sensitive-invalid"));
    }
}

const BASE: &str = "https://updates.atrium.invalid/";

fn fixture(env: &TestEnv) -> Vec<u8> {
    let src = env.root.join("harmless.rs");
    let bin = env.root.join("harmless");
    fs::write(
        &src,
        r#"
fn main() {
    assert!(std::env::var_os("ATRIUM_WORKER_UPDATE_RESTART_APPROVAL").is_none());
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("atrium-worker 9.0.0 (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)");
    } else {
        assert_eq!(std::env::args().count(), 1);
        println!("fixture launched");
    }
}
"#,
    )
    .unwrap();
    assert!(
        Command::new("rustc")
            .arg(src)
            .arg("-o")
            .arg(&bin)
            .status()
            .unwrap()
            .success()
    );
    fs::read(bin).unwrap()
}

struct Managed {
    fetcher: Arc<FixtureFetcher>,
    drain: Arc<RecordingDrainGate>,
    restart: Arc<RecordingRestartRequester>,
    bridge: WorkerUpdateBridge,
    dispatch: WorkerUpdateJobDispatch,
    pin: String,
    keys: String,
}

fn managed(env: &TestEnv, bytes: Vec<u8>, version: &str) -> Managed {
    let seconds = now_ts().unix_millis() / 1000;
    let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap();
    let keys = format!(
        "release=ed25519:{}",
        STANDARD.encode(pair.public_key().as_ref())
    );
    let bundle = fixture_bundle(
        version,
        EXPECTED_COMMIT,
        wire_ts(seconds - 60),
        wire_ts(seconds + 600),
        BTreeMap::from([("worker".to_owned(), bytes)]),
    );
    let mut dispatch = bundle.dispatch;
    let signed = &mut dispatch.signed_manifest;
    let canonical = canonical_manifest_bytes(&signed.manifest).unwrap();
    signed.signing_key_id = "release".into();
    signed.signature = format!(
        "ed25519:{}",
        STANDARD.encode(pair.sign(&canonical).as_ref())
    );
    dispatch.payload = signed
        .manifest
        .to_update_command_payload(&signed.signature)
        .unwrap();
    let pin = sha256_prefixed(&canonical).as_str().to_owned();
    let verifier =
        UpdateVerifierConfig::approved(parse_trusted_keys(&keys).unwrap(), |name| match name {
            RELEASE_BASE_ENV => Some(BASE.into()),
            MANIFEST_PIN_ENV | RESTART_APPROVAL_ENV => Some(pin.clone()),
            _ => None,
        })
        .unwrap()
        .for_managed_job(dispatch.job_id.clone())
        .unwrap();
    let debug = format!("{verifier:?}");
    for value in [BASE, pin.as_str(), dispatch.job_id.as_str(), "ed25519:"] {
        assert!(!debug.contains(value));
    }
    let payload = &dispatch.payload;
    verifier
        .verify(
            &dispatch.signed_manifest,
            &payload.target_version,
            &payload.expected_commit,
            &payload.artifact_url,
            &payload.sha256,
            &payload.sha256,
            now_ts(),
        )
        .expect("independent managed manifest verification");
    let config = WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |_| None).unwrap();
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let drain = Arc::new(RecordingDrainGate::drained(0));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        verifier,
        fetcher.clone(),
        drain.clone(),
        restart.clone(),
    );
    Managed {
        fetcher,
        drain,
        restart,
        bridge,
        dispatch,
        pin,
        keys,
    }
}

fn private_root(env: &TestEnv) -> std::path::PathBuf {
    let root = env.data_dir.join("updates");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    root
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn fixed_launcher_requires_commit_signature_identity_and_intact_bundle() {
    let env = TestEnv::new();
    let root = private_root(&env);
    let now = now_ts();
    let bytes = fixture(&env);
    let wrong = managed(&env, bytes.clone(), "9.0.1");
    wire::rejected_probe(&env, wrong.bridge, &wrong.dispatch).await;
    assert!(!root.join("current").exists());
    assert!(!root.join("pending").exists());
    let Managed {
        bridge,
        dispatch,
        pin,
        keys,
        ..
    } = managed(&env, bytes, "9.0.0");
    let executor = bridge.executor();
    let command = || {
        let mut cmd = worker(&env);
        cmd.env(UPDATE_JOB_ENV, &dispatch.job_id)
            .env(UPDATE_TRUSTED_KEYS_ENV, &keys)
            .env(RELEASE_BASE_ENV, BASE)
            .env(MANIFEST_PIN_ENV, &pin)
            .env(RESTART_APPROVAL_ENV, &pin);
        cmd
    };
    for args in [vec![], vec!["--check-config"]] {
        assert_eq!(
            command().args(args).output().unwrap().status.code(),
            Some(3)
        );
    }
    let launch = || {
        let mut cmd = command();
        cmd.arg("--launch-managed");
        cmd
    };
    assert!(
        launch()
            .arg("--check-config")
            .output()
            .unwrap()
            .status
            .success()
    );
    for (name, value) in [
        (UPDATE_JOB_ENV, "invalid"),
        (RESTART_APPROVAL_ENV, "mismatched"),
        (UPDATE_TRUSTED_KEYS_ENV, "release=malformed"),
        (
            RELEASE_BASE_ENV,
            "https://sensitive-invalid@updates.invalid/",
        ),
    ] {
        let out = launch()
            .env(name, value)
            .arg("--check-config")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3));
        assert!(!format!("{out:?}").contains("sensitive-invalid"));
    }
    let alias = env.root.join("alias");
    symlink(&root, &alias).unwrap();
    assert_eq!(
        launch()
            .env("ATRIUM_WORKER_UPDATE_ROOT", alias)
            .arg("--check-config")
            .output()
            .unwrap()
            .status
            .code(),
        Some(3)
    );
    let reject = || {
        let out = launch().output().unwrap();
        assert_eq!(out.status.code(), Some(3), "{out:?}");
        assert!(!format!("{out:?}").contains(WORKER_TOKEN));
    };
    ack::handoff(&bridge, &dispatch, &env, reject).await;
    let dir = root
        .join("releases")
        .join(executor.current_pointer().unwrap().release_id);
    let binary = dir.join("worker/atrium-worker");
    assert_eq!(
        fs::metadata(&binary).unwrap().permissions().mode() & 0o777,
        0o500
    );
    let committed = root.join("committed");
    let state = fs::read(&committed).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&state).unwrap();
    assert_eq!(json["previous_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        json["previous_commit"],
        atrium_worker::config::build_commit()
    );
    assert_eq!(json["dispatch"]["job_id"], dispatch.job_id);
    assert_eq!(
        launch()
            .env(UPDATE_JOB_ENV, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98")
            .output()
            .unwrap()
            .status
            .code(),
        Some(3)
    );
    let check = launch().arg("--check-config").output().unwrap();
    assert!(check.status.success());
    assert!(!String::from_utf8_lossy(&check.stdout).contains("fixture launched"));
    let out = launch().output().unwrap();
    assert_eq!(out.stdout, b"fixture launched\n", "{out:?}");
    assert!(out.status.success());
    assert_eq!(
        executor.execute(&dispatch, now).error_code(),
        Some("managed_runtime_required")
    );
    json["dispatch"]["signed_manifest"]["signature"] = "invalid".into();
    json["dispatch"]["payload"]["signature"] = "invalid".into();
    fs::write(&committed, serde_json::to_vec(&json).unwrap()).unwrap();
    reject();
    fs::write(&committed, &state).unwrap();
    let sibling = dir.join("worker/unlisted");
    fs::write(&sibling, b"unexpected sibling").unwrap();
    reject();
    fs::remove_file(sibling).unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    reject();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o500)).unwrap();
    let receipt = root.join(format!("restart-{}", &pin[7..]));
    fs::write(&receipt, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e98").unwrap();
    reject();
    fs::write(&receipt, &dispatch.job_id).unwrap();
    let other = root.join("other");
    fs::hard_link(&binary, &other).unwrap();
    reject();
    fs::remove_file(&other).unwrap();
    fs::rename(&binary, &other).unwrap();
    symlink(&other, &binary).unwrap();
    reject();
    fs::remove_file(&binary).unwrap();
    fs::rename(other, &binary).unwrap();
    fs::write(dir.join("dependencies/runtime-deps/bundle"), b"damaged").unwrap();
    reject();
}
