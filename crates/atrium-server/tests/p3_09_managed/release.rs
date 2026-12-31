use std::{env, fs, path::Path, process::Stdio, sync::Arc};
use tokio::io::AsyncWriteExt;

use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::updates::{SignedUpdateManifest, canonical_manifest_bytes};
use atrium_worker::config::WorkerConfig;
use atrium_worker::runtime::{RuntimeError, UnavailableExecutorHandler, WorkerRuntime};
use atrium_worker::update::policy::UPDATE_JOB_ENV;
use atrium_worker::update::{
    ExitForRestartRequester, ImmediateDrainGate, UpdateArtifactFetcher, UpdateFailure,
    UpdateVerifierConfig, WorkerUpdateBridge, WorkerUpdateConfig,
};
use sha2::{Digest, Sha256};
use tokio::process::Command;

use crate::p3_09_support::fixture_manifest;

pub const VERSION: &str = "9.0.0";
pub const BASE: &str = "https://updates.atrium.invalid/";
const WORKER: &str = "https://updates.atrium.invalid/worker.bin";
const EVIDENCE: [&str; 4] = [
    "https://updates.atrium.invalid/static-html.bin",
    "https://updates.atrium.invalid/playwright-web.bin",
    "https://updates.atrium.invalid/blazor-static.bin",
    "https://updates.atrium.invalid/deps.bin",
];

fn hash(bytes: &[u8]) -> Sha256Hash {
    Sha256Hash::parse(&format!("sha256:{:x}", Sha256::digest(bytes))).unwrap()
}

pub async fn sign(binary: &Path, base: &str) -> (SignedUpdateManifest, String, String) {
    let mut manifest = fixture_manifest("managed-registration");
    manifest.target_version = VERSION.into();
    manifest.worker.version = VERSION.into();
    manifest.worker.artifact_url = WORKER.replace(BASE, base);
    let bytes = fs::read(binary).unwrap();
    manifest.worker.size_bytes = bytes.len() as u64;
    manifest.worker.sha256 = hash(&bytes);
    drop(bytes);
    for renderer in &mut manifest.renderers {
        renderer.artifact_url = renderer.artifact_url.replace(BASE, base);
        renderer.adapter_version = VERSION.into();
        renderer.size_bytes = renderer.artifact_url.len() as u64;
        renderer.sha256 = hash(renderer.artifact_url.as_bytes());
    }
    let deps = &mut manifest.dependencies[0];
    deps.artifact_url = deps.artifact_url.replace(BASE, base);
    deps.size_bytes = deps.artifact_url.len() as u64;
    deps.sha256 = hash(deps.artifact_url.as_bytes());
    let canonical = canonical_manifest_bytes(&manifest).unwrap();
    // The ephemeral private key never leaves the signer process.
    let mut signer = Command::new(env::var_os("P309_NODE").expect("run scripts/ci-managed-worker.mjs"))
        .env_clear()
        .args(["-e", r"
            const {generateKeyPairSync, sign} = require('node:crypto');
            const {privateKey, publicKey} = generateKeyPairSync('ed25519');
            console.log(Buffer.from(publicKey.export({format:'jwk'}).x, 'base64url').toString('base64'));
            console.log(sign(null, require('node:fs').readFileSync(0), privateKey).toString('base64'));
        "])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn().unwrap();
    signer
        .stdin
        .take()
        .unwrap()
        .write_all(&canonical)
        .await
        .unwrap();
    let output = signer.wait_with_output().await.unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    let (public, signature) = text.trim().split_once('\n').unwrap();
    let envelope = SignedUpdateManifest {
        manifest,
        signing_key_id: "offline".into(),
        signature: format!("ed25519:{signature}"),
    };
    (
        envelope,
        format!("offline=ed25519:{public}"),
        hash(&canonical).as_str().into(),
    )
}

struct Offline;

impl UpdateArtifactFetcher for Offline {
    fn fetch(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateFailure> {
        let bytes = if url == WORKER {
            let path = env::var_os("P309_REPLACEMENT").unwrap();
            assert!(fs::metadata(&path).unwrap().len() <= max_bytes);
            fs::read(path).unwrap()
        } else {
            assert!(EVIDENCE.contains(&url));
            url.as_bytes().to_vec()
        };
        assert!(bytes.len() as u64 <= max_bytes);
        Ok(bytes)
    }
}

// First boot only: real registration, claim, verification, installation, reports
// and restart request. The transport never resolves a hostname or opens a socket.
#[tokio::test]
#[ignore = "child of managed_registration; requires its isolated environment"]
async fn deliver() {
    assert_eq!(env::var("P309_CHILD").unwrap(), "deliver");
    let worker = WorkerConfig::from_env().unwrap();
    let lookup = |key: &str| env::var(key).ok();
    let config =
        WorkerUpdateConfig::from_lookup(worker.data_dir(), worker.tmp_root(), lookup).unwrap();
    let verifier = UpdateVerifierConfig::approved(config.trusted_keys.clone(), lookup)
        .unwrap()
        .for_managed_job(env::var(UPDATE_JOB_ENV).unwrap())
        .unwrap();
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        verifier,
        Arc::new(Offline),
        Arc::new(ImmediateDrainGate),
        Arc::new(ExitForRestartRequester::default()),
    );
    bridge.executor().launch_managed(false).unwrap();
    let result = WorkerRuntime::new(worker, Arc::new(UnavailableExecutorHandler))
        .unwrap()
        .with_updates(Arc::new(bridge))
        .run()
        .await;
    let Err(RuntimeError::RestartRequired { exit_code }) = result else {
        panic!("no restart request: {result:?}");
    };
    std::process::exit(exit_code);
}
