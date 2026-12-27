//! P3-09 worker signed update tests: trusted key/verifier configuration (fixture verifier only,
//! production fail-closed), verification/staging/swap/restart flow, preserved old release on every
//! rejection, drain explicit clock/timeout behavior and stale renderer `design.render` blocking.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal,
    clippy::field_reassign_with_default
)]

mod p3_09_support;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, RunId, TaskId, WorkerId};
use atrium_contracts::renderer::{RenderLimits, RenderVariantRequest, RendererAdapter, Viewport};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    PlatformExpectation, TrustedUpdateKey, TrustedUpdateKeys, UpdateJobStatus,
    UpdateVerificationFailure, WorkerUpdateJobDispatch,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    CommandEnvelope, CommandError, CommandPayload, CommandResultPayload,
    DesignRenderCommandPayload, WORKER_PROTOCOL_VERSION, WorkerRunEvent,
};
use atrium_worker::runtime::{
    Cancellation, CommandContext, CommandExecutionResult, CommandHandler, EventSink, HandlerFuture,
};
use atrium_worker::update::drain::{DrainController, DrainFinish, DrainGateError, DrainMode};
use atrium_worker::update::gate::{
    NoPendingUpdateDispatch, PendingUpdateDispatchProvider, StaleBuildGuard, UpdateAwareExecutor,
};
use atrium_worker::update::install::{
    ExitForRestartRequester, UnavailableArtifactFetcher, UpdateExecutor, read_current_pointer,
};
use atrium_worker::update::policy::{
    FailClosedUpdateVerifier, FixtureUpdateVerifier, GIT_ALLOW_LOCAL_REMOTE_ENV,
    UPDATE_RESTART_MODE_ENV, UPDATE_ROOT_ENV, UPDATE_TRUSTED_KEYS_ENV, UpdateConfigError,
    UpdateVerifierConfig, WorkerBuildProfile, WorkerUpdateConfig, parse_trusted_keys,
};
use atrium_worker::update::policy::{GIT_CREDENTIAL_HELPER_ENV, UPDATE_MAX_ARTIFACT_BYTES_ENV};
use p3_09_support::{
    EXPECTED_COMMIT, FIXTURE_KEY_ID, FIXTURE_PUBLIC_KEY, FixtureFetcher, PROJECT_ID,
    RecordingDrainGate, RecordingRestartRequester, TARGET_VERSION, TestEnv, WORKER_TOKEN,
    fixture_bundle, fixture_renderers, fixture_trusted_keys, now_ts, seed_old_release, wire_ts,
};

fn fixture_executor(
    env: &TestEnv,
    fetcher: Arc<FixtureFetcher>,
    drain: Arc<RecordingDrainGate>,
    restart: Arc<RecordingRestartRequester>,
) -> UpdateExecutor {
    let verifier = UpdateVerifierConfig::with_verifier(
        fixture_trusted_keys(),
        Arc::new(FixtureUpdateVerifier),
    );
    UpdateExecutor::new(
        env.data_dir.join("updates"),
        verifier,
        fetcher,
        drain,
        restart,
        10 * 1024 * 1024,
    )
}

fn assert_old_release_intact(executor: &UpdateExecutor, old_release: &str, old_binary: &str) {
    let pointer = executor.current_pointer().expect("current pointer");
    assert_eq!(pointer.release_id, old_release);
    assert_eq!(
        fs::read(old_binary).expect("old binary intact"),
        b"old-worker-binary".to_vec()
    );
}

#[test]
fn update_target_check_requires_a_full_configured_commit_and_a_valid_bundle() {
    use atrium_worker::update::manifest_matches_expectation;
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let manifest = &bundle.dispatch.signed_manifest.manifest;
    let mut expected = PlatformExpectation {
        expected_version: Some(TARGET_VERSION.to_owned()),
        expected_commit: Some(EXPECTED_COMMIT.to_owned()),
        expected_renderers: fixture_renderers(TARGET_VERSION),
    };
    assert!(manifest_matches_expectation(manifest, &expected));
    let mut incomplete = manifest.clone();
    incomplete.dependencies.clear();
    assert!(!manifest_matches_expectation(&incomplete, &expected));
    for pin in [
        None,
        Some(EXPECTED_COMMIT[..12].to_owned()),
        Some(format!("{EXPECTED_COMMIT}{}", "a".repeat(24))),
    ] {
        expected.expected_commit = pin;
        assert!(!manifest_matches_expectation(manifest, &expected));
    }
}

#[test]
fn signed_update_stages_verifies_swaps_and_requests_restart_safely() {
    let env = TestEnv::new();
    let update_root = env.data_dir.join("updates");
    let (old_release, old_binary) = seed_old_release(&update_root);
    let sentinel = env.fixture_home.join(".gitconfig");
    fs::write(&sentinel, "sentinel-config\n").expect("sentinel");
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    assert!(bundle.manifest.validate().is_ok());
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let drain = Arc::new(RecordingDrainGate::drained(0));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let executor = fixture_executor(
        &env,
        Arc::clone(&fetcher),
        Arc::clone(&drain),
        Arc::clone(&restart),
    );

    let report = executor.execute(&bundle.dispatch, wire_ts(1_800_000_100));
    assert!(report.succeeded(), "failure: {:?}", report.failure);
    assert_eq!(
        report.events,
        vec![
            UpdateJobStatus::Verified,
            UpdateJobStatus::Draining,
            UpdateJobStatus::Installed,
            UpdateJobStatus::Restarted
        ]
    );
    assert_eq!(report.installed_version.as_deref(), Some(TARGET_VERSION));
    assert!(report.drained);
    assert!(report.restart_scheduled);
    assert_eq!(report.restart_exit_code, Some(75));
    assert!(!report.already_installed);
    assert_eq!(
        report.previous_release.as_deref(),
        Some(old_release.as_str())
    );
    let new_release = report.release_id.clone().expect("new release");
    assert_ne!(new_release, old_release);
    assert_eq!(drain.calls(), 1);
    assert_eq!(fetcher.calls(), 5);
    assert_eq!(restart.plans.lock().expect("lock").len(), 1);
    let plan = restart.plans.lock().expect("lock")[0].clone();
    assert_eq!(plan.installed_version, TARGET_VERSION);
    assert_eq!(plan.expected_commit, EXPECTED_COMMIT);
    assert_eq!(plan.previous_release.as_deref(), Some(old_release.as_str()));

    // Current pointer points at the new release, old release remains intact for rollback.
    let pointer = executor.current_pointer().expect("pointer");
    assert_eq!(pointer.release_id, new_release);
    assert_eq!(pointer.version, TARGET_VERSION);
    assert_eq!(pointer.commit, EXPECTED_COMMIT);
    assert!(pointer.manifest_hash.starts_with("sha256:"));
    assert_eq!(
        fs::read(&old_binary).expect("old release binary remains"),
        b"old-worker-binary".to_vec()
    );

    let release_dir = update_root.join("releases").join(&new_release);
    for (relative, expected) in [
        ("worker/atrium-worker", &bundle.artifacts["worker"]),
        (
            "renderers/static-html/adapter",
            &bundle.artifacts["static-html"],
        ),
        (
            "renderers/playwright-web/adapter",
            &bundle.artifacts["playwright-web"],
        ),
        (
            "renderers/blazor-static/adapter",
            &bundle.artifacts["blazor-static"],
        ),
        (
            "dependencies/runtime-deps/bundle",
            &bundle.artifacts["runtime-deps"],
        ),
    ] {
        let actual = fs::read(release_dir.join(relative))
            .unwrap_or_else(|_| panic!("missing release component {relative}"));
        assert_eq!(&actual, expected, "component {relative}");
    }
    assert!(release_dir.join("manifest.json").is_file());
    let staging_entries =
        fs::read_dir(update_root.join("staging")).map_or(0, std::iter::Iterator::count);
    assert_eq!(staging_entries, 0, "staging directory must be cleaned");

    // Repeated execution is idempotent: no re-download/re-swap, same pointer, restart still requested.
    let replay = executor.execute(&bundle.dispatch, wire_ts(1_800_000_200));
    assert!(replay.succeeded(), "replay failure: {:?}", replay.failure);
    assert!(replay.already_installed);
    assert_eq!(replay.release_id.as_deref(), Some(new_release.as_str()));
    assert_eq!(
        replay.previous_release.as_deref(),
        Some(new_release.as_str())
    );
    assert_eq!(fetcher.calls(), 5, "idempotent replay must not re-fetch");
    assert_eq!(
        executor.current_pointer().expect("pointer").release_id,
        new_release
    );
    assert_eq!(restart.plans.lock().expect("lock").len(), 2);
    assert_eq!(
        fs::read_to_string(&sentinel).expect("sentinel"),
        "sentinel-config\n"
    );
}

#[test]
fn redelivered_update_rechecks_installed_bytes_before_restart() {
    let mut failures = Vec::new();
    for relative in [
        "worker/atrium-worker",
        "renderers/static-html/adapter",
        "dependencies/runtime-deps/bundle",
        "manifest.json",
    ] {
        for active in [true, false] {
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
            let restart = Arc::new(RecordingRestartRequester::handed_off());
            let executor = fixture_executor(
                &env,
                Arc::new(FixtureFetcher::new(&bundle.artifacts)),
                Arc::new(RecordingDrainGate::drained(0)),
                restart.clone(),
            );
            let installed = executor.execute(&bundle.dispatch, wire_ts(1_800_000_100));
            assert!(installed.succeeded());
            let release = installed.release_id.unwrap();
            let file = root.join("releases").join(&release).join(relative);
            let mut bytes = fs::read(&file).unwrap();
            bytes[0] ^= 1;
            fs::write(file, bytes).unwrap();
            if !active {
                seed_old_release(&root);
            }
            let report = executor.execute(&bundle.dispatch, wire_ts(1_800_000_200));
            let expected = if active { &release } else { &old };
            assert_eq!(
                &executor.current_pointer().unwrap().release_id,
                expected,
                "{relative}"
            );
            if report.succeeded() || restart.plans.lock().unwrap().len() != 1 {
                failures.push((relative, active));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "unverified release selected for restart: {failures:?}"
    );
}

#[test]
fn update_rejects_an_aliased_release_component_or_current_pointer() {
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let mut failures = Vec::new();
    for relative in ["worker/atrium-worker", "manifest.json", "current"] {
        let env = TestEnv::new();
        let root = env.data_dir.join("updates");
        seed_old_release(&root);
        let restart = Arc::new(RecordingRestartRequester::handed_off());
        let executor = fixture_executor(
            &env,
            Arc::new(FixtureFetcher::new(&bundle.artifacts)),
            Arc::new(RecordingDrainGate::drained(0)),
            restart.clone(),
        );
        let installed = executor.execute(&bundle.dispatch, wire_ts(1_800_000_100));
        let release = root.join("releases").join(installed.release_id.unwrap());
        let source = if relative == "current" {
            root.join(relative)
        } else {
            release.join(relative)
        };
        let alias = env.fixture_home.join("alias");
        fs::hard_link(&source, &alias).unwrap();
        let expected = fs::read(&alias).unwrap();
        let outcome = executor.execute(&bundle.dispatch, wire_ts(1_800_000_200));
        assert_eq!(fs::read(&alias).unwrap(), expected);
        if outcome.succeeded() || restart.plans.lock().unwrap().len() != 1 {
            failures.push(relative);
        }
    }
    assert!(
        failures.is_empty(),
        "linked release data reached restart: {failures:?}"
    );
}

#[test]
fn update_never_overwrites_a_changed_current_pointer_or_installs_after_expiry() {
    use atrium_worker::update::{UpdateArtifactFetcher, UpdateFailure};
    struct DuringFetch {
        fetcher: FixtureFetcher,
        pointer: PathBuf,
        replacement: Option<Vec<u8>>,
    }
    impl UpdateArtifactFetcher for DuringFetch {
        fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateFailure> {
            if self.fetcher.calls() == 0 {
                if let Some(bytes) = &self.replacement {
                    fs::write(&self.pointer, bytes).unwrap();
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            self.fetcher.fetch(url, max_bytes)
        }
    }
    let mut failures = Vec::new();
    for changed in [true, false] {
        let env = TestEnv::new();
        let root = env.data_dir.join("updates");
        seed_old_release(&root);
        let pointer = root.join("current");
        let mut current: serde_json::Value =
            serde_json::from_slice(&fs::read(&pointer).unwrap()).unwrap();
        current["release_id"] = serde_json::json!("rolled-back-during-fetch");
        let replacement = changed.then(|| serde_json::to_vec(&current).unwrap());
        let expected = replacement
            .clone()
            .unwrap_or_else(|| fs::read(&pointer).unwrap());
        let bundle = fixture_bundle(
            TARGET_VERSION,
            EXPECTED_COMMIT,
            wire_ts(1_800_000_000),
            wire_ts(1_800_000_600),
            BTreeMap::new(),
        );
        let now = if changed {
            wire_ts(1_800_000_100)
        } else {
            Timestamp::from_unix_millis(bundle.manifest.expires_at.unix_millis() - 50).unwrap()
        };
        let restart = Arc::new(RecordingRestartRequester::handed_off());
        let executor = UpdateExecutor::new(
            &root,
            UpdateVerifierConfig::with_verifier(
                fixture_trusted_keys(),
                Arc::new(FixtureUpdateVerifier),
            ),
            Arc::new(DuringFetch {
                fetcher: FixtureFetcher::new(&bundle.artifacts),
                pointer: pointer.clone(),
                replacement,
            }),
            Arc::new(RecordingDrainGate::drained(0)),
            restart.clone(),
            10 * 1024 * 1024,
        );
        let report = executor.execute(&bundle.dispatch, now);
        if report.succeeded()
            || fs::read(&pointer).unwrap() != expected
            || !restart.plans.lock().unwrap().is_empty()
        {
            failures.push(if changed {
                "concurrent rollback"
            } else {
                "expired manifest"
            });
        }
    }
    assert!(
        failures.is_empty(),
        "stale release activation: {failures:?}"
    );
}

#[test]
fn update_rejects_an_inconsistent_drain_or_dispatch_before_fetching() {
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let mut failures = Vec::new();
    for case in [
        "busy",
        "over time",
        "cancelled",
        "terminal",
        "unclaimed",
        "payload signature",
    ] {
        let mut dispatch = bundle.dispatch.clone();
        let env = TestEnv::new();
        let (old, _) = seed_old_release(&env.data_dir.join("updates"));
        let gate = Arc::new(RecordingDrainGate::drained(1));
        {
            let mut observed = gate.report.lock().unwrap();
            let report = observed.as_mut().unwrap();
            match case {
                "busy" => report.active_at_end = 1,
                "over time" => report.waited_ms = dispatch.payload.drain_timeout_ms + 1,
                "cancelled" => report.cancelled = true,
                "terminal" => dispatch.status = UpdateJobStatus::Failed,
                "unclaimed" => dispatch.attempt = 0,
                _ => dispatch.payload.signature = "inconsistent".to_owned(),
            }
        }
        let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
        let restart = Arc::new(RecordingRestartRequester::handed_off());
        let executor = fixture_executor(&env, fetcher.clone(), gate, restart.clone());
        let outcome = executor.execute(&dispatch, wire_ts(1_800_000_100));
        if outcome.succeeded()
            || fetcher.calls() != 0
            || !restart.plans.lock().unwrap().is_empty()
            || executor.current_pointer().unwrap().release_id != old
        {
            failures.push(case);
        }
    }
    assert!(
        failures.is_empty(),
        "installation started despite invalid evidence: {failures:?}"
    );
}

#[test]
fn update_rejections_leave_old_release_intact() {
    let env = TestEnv::new();
    let update_root = env.data_dir.join("updates");
    let (old_release, old_binary) = seed_old_release(&update_root);
    let now = wire_ts(1_800_000_100);

    let run_case = |label: &str,
                    dispatch: WorkerUpdateJobDispatch,
                    fetcher: Arc<FixtureFetcher>,
                    drain: Arc<RecordingDrainGate>,
                    verifier: Option<UpdateVerifierConfig>,
                    expected_code: &str| {
        let restart = Arc::new(RecordingRestartRequester::handed_off());
        let verifier = verifier.unwrap_or_else(|| {
            UpdateVerifierConfig::with_verifier(
                fixture_trusted_keys(),
                Arc::new(FixtureUpdateVerifier),
            )
        });
        let executor = UpdateExecutor::new(
            update_root.clone(),
            verifier,
            fetcher.clone(),
            drain.clone(),
            restart.clone(),
            10 * 1024 * 1024,
        );
        let report = executor.execute(&dispatch, now);
        assert!(
            !report.succeeded(),
            "{label}: expected rejection, got success"
        );
        assert_eq!(
            report.error_code(),
            Some(expected_code),
            "{label}: report={report:?}"
        );
        assert_eq!(report.terminal_status(), UpdateJobStatus::Failed);
        assert_eq!(report.events.last(), Some(&UpdateJobStatus::Failed));
        assert!(restart.plans.lock().expect("lock").is_empty(), "{label}");
        assert!(
            report
                .failure
                .as_ref()
                .is_some_and(|failure| !failure.message.contains(WORKER_TOKEN)),
            "{label}: secret leaked"
        );
        assert_old_release_intact(&executor, &old_release, &old_binary);
    };

    // Baseline bundle for rejection cases.
    let base = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );

    // Unsigned manifest.
    let mut unsigned = base.dispatch.clone();
    unsigned.signed_manifest.signature.clear();
    run_case(
        "unsigned",
        unsigned,
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "unsigned_manifest",
    );

    // Unknown signing key.
    let mut untrusted = base.dispatch.clone();
    untrusted.signed_manifest.signing_key_id = "unknown-key".to_owned();
    run_case(
        "unknown key",
        untrusted,
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "unknown_signing_key",
    );

    // Trusted key id with wrong public key material -> signature invalid.
    let wrong_key = TrustedUpdateKeys::new(vec![TrustedUpdateKey {
        key_id: FIXTURE_KEY_ID.to_owned(),
        public_key: "TEST_WRONG_FIXTURE_PUBLIC_KEY".to_owned(),
    }]);
    let wrong_verifier =
        UpdateVerifierConfig::with_verifier(wrong_key, Arc::new(FixtureUpdateVerifier));
    run_case(
        "wrong key material",
        base.dispatch.clone(),
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        Some(wrong_verifier),
        "invalid_signature",
    );

    // No trusted key configured -> fail closed.
    run_case(
        "no trusted key",
        base.dispatch.clone(),
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        Some(UpdateVerifierConfig::with_verifier(
            TrustedUpdateKeys::default(),
            Arc::new(FixtureUpdateVerifier),
        )),
        "no_trusted_key",
    );

    // Keys configured but production verifier unavailable -> fail closed.
    run_case(
        "production verifier unavailable",
        base.dispatch.clone(),
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        Some(UpdateVerifierConfig::with_verifier(
            fixture_trusted_keys(),
            Arc::new(FailClosedUpdateVerifier),
        )),
        "verifier_unavailable",
    );

    // Wrong artifact hash (tampered worker bytes).
    let tampered = Arc::new(FixtureFetcher::new(&base.artifacts).with_url(
        "https://updates.atrium.invalid/worker.bin",
        b"TAMPERED-worker-binary".to_vec(),
    ));
    run_case(
        "wrong hash",
        base.dispatch.clone(),
        tampered,
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "size_mismatch",
    );

    // Same size but wrong hash -> hash_mismatch.
    let same_size_wrong = vec![b'X'; base.artifacts["worker"].len()];
    let tampered_hash = Arc::new(
        FixtureFetcher::new(&base.artifacts)
            .with_url("https://updates.atrium.invalid/worker.bin", same_size_wrong),
    );
    run_case(
        "wrong hash same size",
        base.dispatch.clone(),
        tampered_hash,
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "hash_mismatch",
    );

    // Wrong commit in command payload -> payload/manifest mismatch.
    let mut wrong_commit = base.dispatch.clone();
    wrong_commit.payload.expected_commit = "c".repeat(40);
    run_case(
        "wrong commit",
        wrong_commit,
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "payload_manifest_mismatch",
    );

    // Wrong renderer bundle hash -> bundle rejected, old release intact.
    let wrong_render_bytes = vec![b'Z'; base.artifacts["static-html"].len()];
    let fetcher = Arc::new(FixtureFetcher::new(&base.artifacts).with_url(
        "https://updates.atrium.invalid/static-html.bin",
        wrong_render_bytes,
    ));
    run_case(
        "wrong renderer bundle",
        base.dispatch.clone(),
        fetcher,
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "renderer_bundle_mismatch",
    );

    // Wrong dependency bundle hash -> rejected.
    let wrong_dep_fetcher = Arc::new(FixtureFetcher::new(&base.artifacts).with_url(
        "https://updates.atrium.invalid/runtime-deps.bin",
        vec![b'Q'; base.artifacts["runtime-deps"].len()],
    ));
    run_case(
        "wrong dependency bundle",
        base.dispatch.clone(),
        wrong_dep_fetcher,
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "renderer_bundle_mismatch",
    );

    // Expired manifest.
    let expired_bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_050),
        BTreeMap::new(),
    );
    run_case(
        "expired manifest",
        expired_bundle.dispatch.clone(),
        Arc::new(FixtureFetcher::new(&expired_bundle.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "manifest_expired",
    );

    // Manifest missing a first-party renderer -> manifest invalid.
    let mut missing_renderer = base.signed.clone();
    missing_renderer
        .manifest
        .renderers
        .retain(|renderer| renderer.name != RendererAdapter::PlaywrightWeb);
    let mut missing_dispatch = base.dispatch.clone();
    missing_dispatch.signed_manifest = missing_renderer;
    run_case(
        "missing renderer bundle",
        missing_dispatch,
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        None,
        "manifest_invalid",
    );

    // Drain timeout -> no fetch, no install, old release intact.
    let drain_fetcher = Arc::new(FixtureFetcher::new(&base.artifacts));
    let drain_timeout = Arc::new(RecordingDrainGate::timed_out(2));
    let restart = Arc::new(RecordingRestartRequester::handed_off());
    let executor = fixture_executor(
        &env,
        Arc::clone(&drain_fetcher),
        Arc::clone(&drain_timeout),
        Arc::clone(&restart),
    );
    let report = executor.execute(&base.dispatch, now);
    assert_eq!(report.error_code(), Some("drain_timeout"));
    assert_eq!(
        report.events,
        vec![
            UpdateJobStatus::Verified,
            UpdateJobStatus::Draining,
            UpdateJobStatus::Failed
        ]
    );
    assert_eq!(drain_fetcher.calls(), 0);
    assert!(restart.plans.lock().expect("lock").is_empty());
    assert_eq!(drain_timeout.calls(), 1);
    assert_old_release_intact(&executor, &old_release, &old_binary);

    // Unwired drain gate fails closed before fetch/install.
    let unwired = UpdateExecutor::new(
        update_root.clone(),
        UpdateVerifierConfig::with_verifier(
            fixture_trusted_keys(),
            Arc::new(FixtureUpdateVerifier),
        ),
        Arc::new(FixtureFetcher::new(&base.artifacts)),
        Arc::new(atrium_worker::update::drain::UnwiredDrainGate),
        Arc::new(RecordingRestartRequester::handed_off()),
        10 * 1024 * 1024,
    );
    let unwired_report = unwired.execute(&base.dispatch, now);
    assert_eq!(unwired_report.error_code(), Some("drain_gate_unavailable"));
    assert_old_release_intact(&unwired, &old_release, &old_binary);

    // Default fail-closed fetcher/restart adapters are constructible and never claim success.
    let _ = UnavailableArtifactFetcher;
    let _ = ExitForRestartRequester::default();
}

#[test]
fn drain_controller_explicit_clock_wait_drained_timeout_cancel() {
    let mut wait_only = DrainController::new(1000, DrainMode::WaitOnly);
    wait_only.begin(100, 2);
    let obs = wait_only.observe(2, 100);
    assert!(!obs.may_proceed);
    let obs = wait_only.observe(1, 1099);
    assert!(!obs.may_proceed);
    assert_eq!(obs.finish, None);
    let obs = wait_only.observe(0, 1200);
    assert!(obs.may_proceed);
    assert_eq!(obs.finish, Some(DrainFinish::Drained));
    assert_eq!(wait_only.active_at_start(), 2);

    let mut timeout = DrainController::new(50, DrainMode::WaitOnly);
    timeout.begin(0, 1);
    assert!(!timeout.observe(1, 49).may_proceed);
    let timed = timeout.observe(1, 50);
    assert!(!timed.may_proceed);
    assert_eq!(timed.finish, Some(DrainFinish::TimedOut));
    assert!(!timeout.cancelled_remaining());

    let mut cancel = DrainController::new(50, DrainMode::CancelAtDeadline);
    cancel.begin(0, 1);
    assert!(!cancel.observe(1, 49).may_proceed);
    let cancelled = cancel.observe(1, 50);
    assert!(cancelled.may_proceed);
    assert_eq!(cancelled.finish, Some(DrainFinish::CancelledRemaining));
    assert!(cancel.cancelled_remaining());

    let mut immediate = DrainController::new(500, DrainMode::WaitOnly);
    immediate.begin(0, 0);
    let ready = immediate.observe(0, 0);
    assert!(ready.may_proceed);
    assert_eq!(ready.finish, Some(DrainFinish::Drained));
}

#[test]
fn worker_config_trusted_keys_and_fail_closed_verification() {
    let env = TestEnv::new();
    let config = WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |name| match name {
        UPDATE_ROOT_ENV => Some(
            env.data_dir
                .join("custom-updates")
                .to_string_lossy()
                .into_owned(),
        ),
        UPDATE_TRUSTED_KEYS_ENV => Some(format!("{FIXTURE_KEY_ID}={FIXTURE_PUBLIC_KEY}")),
        UPDATE_RESTART_MODE_ENV => Some("exit".to_owned()),
        UPDATE_MAX_ARTIFACT_BYTES_ENV => Some("1048576".to_owned()),
        GIT_ALLOW_LOCAL_REMOTE_ENV => Some("false".to_owned()),
        GIT_CREDENTIAL_HELPER_ENV => Some(
            env.root
                .join("credential-helper")
                .to_string_lossy()
                .into_owned(),
        ),
        _ => None,
    })
    .expect("valid config");
    assert_eq!(config.update_root, env.data_dir.join("custom-updates"));
    assert_eq!(config.trusted_keys.keys.len(), 1);
    assert_eq!(config.trusted_keys.keys[0].key_id, FIXTURE_KEY_ID);
    assert_eq!(config.max_artifact_bytes, 1_048_576);
    assert!(!config.allow_local_remote);
    assert!(config.credential_helper.is_some());
    assert_eq!(config.restart_mode.as_str(), "exit");

    let defaults =
        WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |_| None).expect("defaults");
    assert!(defaults.trusted_keys.is_empty());
    assert_eq!(defaults.update_root, env.data_dir.join("updates"));
    assert!(!defaults.allow_local_remote);
    assert!(defaults.credential_helper.is_none());

    for (lookup_name, value) in [
        (UPDATE_TRUSTED_KEYS_ENV, "not-a-key-entry"),
        (UPDATE_TRUSTED_KEYS_ENV, "dup=a,dup=b"),
        (UPDATE_RESTART_MODE_ENV, "reboot-loop"),
        (UPDATE_MAX_ARTIFACT_BYTES_ENV, "0"),
        (GIT_ALLOW_LOCAL_REMOTE_ENV, "maybe"),
        (GIT_CREDENTIAL_HELPER_ENV, "relative/helper"),
    ] {
        let result = WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |name| {
            (name == lookup_name).then(|| value.to_owned())
        });
        assert!(result.is_err(), "{lookup_name}={value}");
    }
    assert_eq!(
        parse_trusted_keys("bad").expect_err("bad"),
        UpdateConfigError::InvalidTrustedKeys
    );
    let parsed = parse_trusted_keys(&format!(
        "# comment\n{FIXTURE_KEY_ID}={FIXTURE_PUBLIC_KEY}\n"
    ))
    .expect("parsed");
    assert_eq!(parsed.keys.len(), 1);

    // Production config fails closed even with trusted keys (real release verifier not wired).
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let production = UpdateVerifierConfig::from_worker_config(&config);
    let error = production
        .verify(
            &bundle.signed,
            TARGET_VERSION,
            EXPECTED_COMMIT,
            &bundle.dispatch.payload.artifact_url,
            &bundle.dispatch.payload.sha256,
            &bundle.dispatch.payload.sha256,
            wire_ts(1_800_000_100),
        )
        .expect_err("production fail closed");
    assert_eq!(error, UpdateVerificationFailure::VerifierUnavailable);
    let no_key = UpdateVerifierConfig::with_verifier(
        TrustedUpdateKeys::default(),
        Arc::new(FixtureUpdateVerifier),
    );
    assert_eq!(
        no_key
            .verify(
                &bundle.signed,
                TARGET_VERSION,
                EXPECTED_COMMIT,
                &bundle.dispatch.payload.artifact_url,
                &bundle.dispatch.payload.sha256,
                &bundle.dispatch.payload.sha256,
                wire_ts(1_800_000_100),
            )
            .expect_err("no key"),
        UpdateVerificationFailure::NoTrustedKey
    );
    let fixture_verifier = UpdateVerifierConfig::with_verifier(
        fixture_trusted_keys(),
        Arc::new(FixtureUpdateVerifier),
    );
    assert!(
        fixture_verifier
            .verify(
                &bundle.signed,
                TARGET_VERSION,
                EXPECTED_COMMIT,
                &bundle.dispatch.payload.artifact_url,
                &bundle.dispatch.payload.sha256,
                &bundle.dispatch.payload.sha256,
                wire_ts(1_800_000_100),
            )
            .is_ok()
    );
}

struct RecordingInnerHandler {
    calls: Arc<AtomicUsize>,
}

impl CommandHandler for RecordingInnerHandler {
    fn handle(&self, _context: CommandContext) -> HandlerFuture<'_> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            CommandExecutionResult::failed(CommandError::new(
                "inner_called",
                ProtocolFailureClass::Infrastructure,
                false,
                "Inner handler invoked.",
            ))
        })
    }
}

struct FixedDispatchProvider {
    dispatch: Mutex<Option<WorkerUpdateJobDispatch>>,
}

impl PendingUpdateDispatchProvider for FixedDispatchProvider {
    fn dispatch_for(
        &self,
        _payload: &atrium_contracts::worker::WorkerUpdateCommandPayload,
    ) -> Option<WorkerUpdateJobDispatch> {
        self.dispatch.lock().expect("lock").clone()
    }
}

fn context_for(
    services: &Arc<atrium_worker::runtime::WorkerServices>,
    payload: CommandPayload,
) -> (CommandContext, tokio::sync::mpsc::Receiver<WorkerRunEvent>) {
    let kind = payload.kind();
    let issued_at = now_ts();
    let expires_at = Timestamp::from_unix_millis(issued_at.unix_millis() + 60_000).expect("ts");
    let command = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e10").expect("command"),
        idempotency_key: format!("p309:{kind:?}"),
        attempt: 1,
        kind,
        lease_id: LeaseId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e11").expect("lease"),
        lease_token: "TEST_p309_lease_token".to_owned(),
        project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").expect("project"),
        task_id: Some(TaskId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e03").expect("task")),
        run_id: Some(RunId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e04").expect("run")),
        issued_at,
        expires_at,
        payload,
    };
    let (events, receiver) = EventSink::channel(atrium_core::redaction::RedactionConfig::default());
    let context = CommandContext {
        command: Arc::new(command),
        worker_id: WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").expect("worker"),
        lease_expires_at: expires_at,
        events,
        cancellation: Cancellation::new(),
        services: Arc::clone(services),
        phase_budget_gate: None,
    };
    (context, receiver)
}

fn design_render_payload() -> DesignRenderCommandPayload {
    DesignRenderCommandPayload {
        request_id: None,
        adapter: RendererAdapter::StaticHtml,
        source_commit: Some(EXPECTED_COMMIT.to_owned()),
        source_ref: None,
        adapter_config: Metadata::new(),
        variants: vec![RenderVariantRequest {
            id: "desktop".to_owned(),
            name: "Desktop 1440".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: None,
            theme: None,
        }],
        limits: RenderLimits::default(),
        output_prefix: "out".to_owned(),
    }
}

#[tokio::test]
async fn worker_update_command_cannot_install_another_payload_or_repeat_a_completed_handoff() {
    let env = TestEnv::new();
    let services = env.services();
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let executor = Arc::new(fixture_executor(
        &env,
        fetcher.clone(),
        Arc::new(RecordingDrainGate::drained(0)),
        restart.clone(),
    ));
    let source = Arc::new(FixedDispatchProvider {
        dispatch: Mutex::new(None),
    });
    let router = UpdateAwareExecutor::new(
        Arc::new(RecordingInnerHandler {
            calls: Arc::default(),
        }),
        WorkerBuildProfile::current(vec![]),
        PlatformExpectation::default(),
        executor.clone(),
        source.clone(),
        Arc::new(|| wire_ts(1_800_000_100)),
    );
    for status in [
        UpdateJobStatus::Restarted,
        UpdateJobStatus::Failed,
        UpdateJobStatus::Requested,
    ] {
        let mut dispatch = bundle.dispatch.clone();
        dispatch.status = status;
        let mut payload = dispatch.payload.clone();
        if !status.is_terminal() {
            payload.expected_commit = "b".repeat(40);
        }
        *source.dispatch.lock().unwrap() = Some(dispatch);
        let (context, _events) = context_for(&services, CommandPayload::WorkerUpdate(payload));
        let rejected = router.handle(context).await;
        assert!(rejected.result.is_none(), "{status:?}");
        assert_eq!(
            rejected.error.unwrap().classification,
            ProtocolFailureClass::Infrastructure
        );
        assert!(executor.current_pointer().is_none());
        assert_eq!(fetcher.calls(), 0);
        assert!(restart.plans.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn stale_renderer_blocks_design_render_and_reports_stale() {
    let env = TestEnv::new();
    let services = env.services();
    let expected = PlatformExpectation {
        expected_version: Some(TARGET_VERSION.to_owned()),
        expected_commit: Some(EXPECTED_COMMIT.to_owned()),
        expected_renderers: fixture_renderers(TARGET_VERSION),
    };
    let stale_profile = WorkerBuildProfile {
        version: TARGET_VERSION.to_owned(),
        build_commit: EXPECTED_COMMIT.to_owned(),
        renderers: fixture_renderers("0.1.0"),
    };
    let evaluation = stale_profile.evaluate(&expected);
    assert!(evaluation.stale_renderer);
    assert!(evaluation.degraded);
    assert!(!evaluation.design_render_allowed);
    assert!(
        evaluation.reasons.iter().any(|reason| reason.code
            == atrium_contracts::updates::StaleReasonCode::RendererVersionMismatch)
    );

    let calls = Arc::new(AtomicUsize::new(0));
    let inner: Arc<dyn CommandHandler> = Arc::new(RecordingInnerHandler {
        calls: Arc::clone(&calls),
    });
    let guard = StaleBuildGuard::new(Arc::clone(&inner), stale_profile.clone(), expected.clone());
    let (context, _rx) = context_for(
        &services,
        CommandPayload::DesignRender(design_render_payload()),
    );
    let result = guard.handle(context).await;
    assert_eq!(calls.load(Ordering::SeqCst), 0, "inner must not run");
    assert_eq!(
        result.status,
        atrium_contracts::worker::CommandResultStatus::Failed
    );
    let error = result.error.expect("error");
    assert_eq!(error.code, "renderer_stale_build");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(!error.retryable);
    assert_eq!(
        error.details.get("stale_renderer"),
        Some(&serde_json::json!(true))
    );

    // Unknown reported build commit/version also blocks and stays honest (unknown + stale).
    let unknown_profile = WorkerBuildProfile {
        version: "unknown".to_owned(),
        build_commit: "unknown".to_owned(),
        renderers: fixture_renderers(TARGET_VERSION),
    };
    let unknown_eval = unknown_profile.evaluate(&expected);
    assert_eq!(
        unknown_eval.build_status,
        atrium_contracts::updates::Freshness::Unknown
    );
    assert!(unknown_eval.stale_build);
    assert!(!unknown_eval.design_render_allowed);

    // With no expectation configured, unknown is not stale and design.render is not blocked.
    let unconfigured = stale_profile.evaluate(&PlatformExpectation::default());
    assert!(!unconfigured.degraded);
    assert!(unconfigured.design_render_allowed);

    // Non-stale profile delegates to the inner handler (which is invoked).
    let fresh_profile = WorkerBuildProfile {
        version: TARGET_VERSION.to_owned(),
        build_commit: EXPECTED_COMMIT.to_owned(),
        renderers: fixture_renderers(TARGET_VERSION),
    };
    let fresh_guard = StaleBuildGuard::new(inner, fresh_profile.clone(), expected.clone());
    let (context, _rx) = context_for(
        &services,
        CommandPayload::DesignRender(design_render_payload()),
    );
    let result = fresh_guard.handle(context).await;
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(result.error.expect("inner error").code, "inner_called");

    // UpdateAwareExecutor routes worker.update dispatch and blocks stale design.render.
    let bundle = fixture_bundle(
        TARGET_VERSION,
        EXPECTED_COMMIT,
        wire_ts(1_800_000_000),
        wire_ts(1_800_000_600),
        BTreeMap::new(),
    );
    let (old_release, old_binary) = seed_old_release(&env.data_dir.join("updates"));
    let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
    let drain = Arc::new(RecordingDrainGate::drained(0));
    let restart = Arc::new(RecordingRestartRequester::handed_off());
    let executor = Arc::new(fixture_executor(&env, Arc::clone(&fetcher), drain, restart));
    let dispatch = bundle.dispatch.clone();
    let router = UpdateAwareExecutor::new(
        Arc::new(RecordingInnerHandler {
            calls: Arc::clone(&calls),
        }),
        fresh_profile,
        expected,
        executor,
        Arc::new(FixedDispatchProvider {
            dispatch: Mutex::new(Some(dispatch)),
        }),
        Arc::new(|| wire_ts(1_800_000_100)),
    );
    let (context, _rx) = context_for(
        &services,
        CommandPayload::WorkerUpdate(bundle.dispatch.payload.clone()),
    );
    let result = router.handle(context).await;
    assert_eq!(
        result.status,
        atrium_contracts::worker::CommandResultStatus::Succeeded,
        "error: {:?}",
        result.error
    );
    match result.result {
        Some(CommandResultPayload::WorkerUpdate(update_result)) => {
            assert_eq!(update_result.installed_version, TARGET_VERSION);
            assert!(update_result.restart_scheduled);
            assert!(update_result.drained);
        }
        other => panic!("unexpected result {other:?}"),
    }
    let pointer = read_current_pointer(&env.data_dir.join("updates")).expect("pointer");
    assert_ne!(pointer.release_id, old_release);
    assert!(PathBuf::from(&old_binary).exists());

    // No pending dispatch fails closed with missing_signed_manifest.
    let no_dispatch_router = UpdateAwareExecutor::new(
        Arc::new(RecordingInnerHandler {
            calls: Arc::new(AtomicUsize::new(0)),
        }),
        WorkerBuildProfile::current(Vec::new()),
        PlatformExpectation::default(),
        Arc::new(fixture_executor(
            &env,
            Arc::clone(&fetcher),
            Arc::new(RecordingDrainGate::drained(0)),
            Arc::new(RecordingRestartRequester::handed_off()),
        )),
        Arc::new(NoPendingUpdateDispatch),
        Arc::new(now_ts),
    );
    let (context, _rx) = context_for(
        &services,
        CommandPayload::WorkerUpdate(bundle.dispatch.payload.clone()),
    );
    let result = no_dispatch_router.handle(context).await;
    assert_eq!(result.error.expect("error").code, "missing_signed_manifest");

    let _ = PROJECT_ID;
    let _ = DrainGateError::Unavailable;
}
