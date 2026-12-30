//! Linux preflight must remain bounded even with inherited output or a FIFO.
#![cfg(target_os = "linux")]
mod p3_09_support;
#[path = "p3_09_activation/wire.rs"]
mod wire;

use atrium_contracts::updates::canonical_manifest_bytes;
use atrium_worker::config::{
    DATA_DIR_ENV, OPENCODE_BIN_ENV, REPO_ROOT_ENV, SERVER_URL_ENV, TMP_ROOT_ENV, TOKEN_FILE_ENV,
    TOOLCHAIN_PATH_ENV, WORKTREE_ROOT_ENV,
};
use atrium_worker::update::delivery::{MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use atrium_worker::update::policy::UPDATE_TRUSTED_KEYS_FILE_ENV;
use atrium_worker::update::{
    UpdateVerifierConfig, WorkerUpdateBridge, WorkerUpdateConfig, parse_trusted_keys,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use p3_09_support::{
    EXPECTED_COMMIT, FixtureFetcher, RecordingDrainGate, RecordingRestartRequester, TestEnv,
    WORKER_TOKEN, fixture_bundle, now_ts, sha256_prefixed, wire_ts,
};
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn preflight(env: &TestEnv, path: &Path) -> i32 {
    let mut child = Command::new(env!("CARGO_BIN_EXE_atrium-worker"))
        .env_clear()
        .env(SERVER_URL_ENV, "http://127.0.0.1:9")
        .env(TOKEN_FILE_ENV, &env.token_file)
        .env(DATA_DIR_ENV, &env.data_dir)
        .env(REPO_ROOT_ENV, &env.repo_root)
        .env(WORKTREE_ROOT_ENV, &env.worktree_root)
        .env(TMP_ROOT_ENV, &env.tmp_root)
        .env(TOOLCHAIN_PATH_ENV, env.toolchain_path_string())
        .env(OPENCODE_BIN_ENV, "missing-opencode")
        .env(UPDATE_TRUSTED_KEYS_FILE_ENV, path)
        .arg("--check-config")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() >= Duration::from_secs(2) {
            let _ = child.kill();
            child.wait().unwrap();
            panic!("key file preflight blocked");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let result = child.wait_with_output().unwrap();
    for output in [result.stdout, result.stderr] {
        let text = String::from_utf8_lossy(&output);
        assert!(!text.contains("private-marker") && !text.contains(WORKER_TOKEN));
    }
    result.status.code().unwrap()
}

#[test]
fn fifo_without_writer_is_rejected_promptly() {
    let env = TestEnv::new();
    let fifo = env.root.join("private-marker");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(preflight(&env, &fifo), 3);
}

#[test]
fn key_file_rejects_links_and_oversize() {
    let env = TestEnv::new();
    let file = env.root.join("private-marker");
    let mut bytes = b"release=private-marker\n#".to_vec();
    bytes.resize(64 * 1024, b'x');
    fs::write(&file, &bytes).unwrap();
    assert_eq!(preflight(&env, &file), 0);
    let alias = env.root.join("alias");
    symlink(&file, &alias).unwrap();
    assert_eq!(preflight(&env, &alias), 3);
    let parent_alias = env.root.join("parent-alias");
    symlink(&env.root, &parent_alias).unwrap();
    assert_eq!(preflight(&env, &parent_alias.join("private-marker")), 3);
    bytes.push(b'x');
    fs::write(&file, &bytes).unwrap();
    assert_eq!(preflight(&env, &file), 3);
    assert_eq!(preflight(&env, &env.root), 3);
    fs::write(&file, b"release=private-marker").unwrap();
    fs::hard_link(&file, env.root.join("second-name")).unwrap();
    assert_eq!(preflight(&env, &file), 3);
}

#[tokio::test]
async fn inherited_stdout_cannot_outlive_probe_deadline() {
    let env = TestEnv::new();
    let root = env.data_dir.join("updates");
    fs::create_dir(&root).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    let source = env.root.join("probe.rs");
    let binary = env.root.join("probe");
    let pid_path = env.root.join("descendant");
    // Even the original blocking implementation reaches EOF after nine seconds.
    fs::write(
        &source,
        format!(
            r#"
fn main() {{
    assert_eq!(std::env::args().nth(1).as_deref(), Some("--version"));
    println!("atrium-worker 9.0.0 ({EXPECTED_COMMIT})");
    let child = std::process::Command::new("/bin/sleep").arg("9").spawn().unwrap();
    std::fs::write({pid_path:?}, child.id().to_string()).unwrap();
}}
"#
        ),
    )
    .unwrap();
    assert!(
        Command::new("rustc")
            .arg(source)
            .arg("-o")
            .arg(&binary)
            .status()
            .unwrap()
            .success()
    );
    let now = now_ts();
    let seconds = now.unix_millis() / 1000;
    let bundle = fixture_bundle(
        "9.0.0",
        EXPECTED_COMMIT,
        wire_ts(seconds - 60),
        wire_ts(seconds + 120),
        BTreeMap::from([("worker".into(), fs::read(binary).unwrap())]),
    );
    let mut job = bundle.dispatch;
    let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(doc.as_ref()).unwrap();
    let public = STANDARD.encode(pair.public_key().as_ref());
    let signed = &mut job.signed_manifest;
    let bytes = canonical_manifest_bytes(&signed.manifest).unwrap();
    signed.signing_key_id = "release".into();
    signed.signature = format!("ed25519:{}", STANDARD.encode(pair.sign(&bytes).as_ref()));
    job.payload = signed
        .manifest
        .to_update_command_payload(&signed.signature)
        .unwrap();
    let verifier = UpdateVerifierConfig::approved(
        parse_trusted_keys(&format!("release=ed25519:{public}")).unwrap(),
        |name| match name {
            RELEASE_BASE_ENV => Some("https://updates.atrium.invalid/".into()),
            MANIFEST_PIN_ENV | RESTART_APPROVAL_ENV => {
                Some(sha256_prefixed(&bytes).as_str().into())
            }
            _ => None,
        },
    )
    .unwrap()
    .for_managed_job(job.job_id.clone())
    .unwrap();
    let mut config =
        WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |_| None).unwrap();
    config.max_artifact_bytes = 32 * 1024 * 1024;
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        verifier,
        Arc::new(FixtureFetcher::new(&bundle.artifacts)),
        Arc::new(RecordingDrainGate::drained(0)),
        Arc::new(RecordingRestartRequester::exit_for_restart()),
    );
    let start = Instant::now();
    wire::rejected_probe(&env, bridge, &job).await;
    assert!(
        start.elapsed() < Duration::from_secs(8),
        "probe blocked on inherited stdout"
    );
    assert!(!root.join("current").exists() && !root.join("pending").exists());
    let pid = fs::read_to_string(pid_path)
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let start = Instant::now();
    while let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
        if stat.contains(") Z ") {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "probe left its descendant running"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
