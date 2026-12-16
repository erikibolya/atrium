//! P5-06 worker proof tests: bounded proof artifact collection, fake-runtime executor upload
//! success/failure infrastructure classification/recovery, retry/cancellation safety and
//! secret-free debug/error output.

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::assert_is_empty)]

#[path = "p2_06_worker_support/mod.rs"]
mod support;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atrium_contracts::capture::RoundArtifactKind;
use atrium_contracts::domain::{ProtocolFailureClass, TaskKind};
use atrium_contracts::ids::{CommandId, LeaseId, RunId};
use atrium_contracts::worker::{
    CommandPayload, CommandResultPayload, CommandResultStatus, RunTaskResult, WorkerRunEventType,
};
use atrium_core::{FailureReason, RunFailureClassifier};
use atrium_worker::executor::AtriumExecutor;
use atrium_worker::opencode::{FakeRuntime, FakeScript};
use atrium_worker::proof::{
    CollectedProof, ProofCollectError, ProofRoundUploadReceipt, ProofRoundUploadRequest,
    ProofRoundUploader, ProofRoundWire, ProofUploadError, ProofUploadErrorKind, ProofUploadFuture,
    RetryingProofUploader, collect_worktree_proof,
};
use atrium_worker::runtime::{Cancellation, CommandCancelReason};
use serde_json::json;

use support::*;

fn has_signal(events: &[atrium_contracts::worker::WorkerRunEvent], signal: &str) -> bool {
    events.iter().any(|event| {
        event.event_type == WorkerRunEventType::RunLog
            && event
                .payload
                .get("signal")
                .and_then(serde_json::Value::as_str)
                == Some(signal)
    })
}

fn phases(events: &[atrium_contracts::worker::WorkerRunEvent]) -> Vec<String> {
    events
        .iter()
        .filter(|event| event.event_type == WorkerRunEventType::RunPhaseChanged)
        .filter_map(|event| {
            event
                .payload
                .get("phase")
                .and_then(serde_json::Value::as_str)
        })
        .map(ToOwned::to_owned)
        .collect()
}

fn expect_run_result(execution: &atrium_worker::runtime::CommandExecutionResult) -> &RunTaskResult {
    match execution.result.as_ref() {
        Some(CommandResultPayload::RunTask(result)) => result,
        other => panic!("expected run_task result, got {other:?}"),
    }
}

struct RecordingUploader {
    requests: Mutex<Vec<ProofRoundUploadRequest>>,
    fail: AtomicBool,
    cancelled: AtomicBool,
}

impl RecordingUploader {
    fn new(fail: bool) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            fail: AtomicBool::new(fail),
            cancelled: AtomicBool::new(false),
        }
    }

    fn set_failing(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }

    fn requests(&self) -> Vec<ProofRoundUploadRequest> {
        self.requests.lock().map_or_default(|guard| guard.clone())
    }
}

impl ProofRoundUploader for RecordingUploader {
    fn upload_proof_round(
        &self,
        request: ProofRoundUploadRequest,
        cancellation: Cancellation,
    ) -> ProofUploadFuture<'_> {
        if let Ok(mut requests) = self.requests.lock() {
            requests.push(request.clone());
        }
        let fail = self.fail.load(Ordering::SeqCst);
        Box::pin(async move {
            if cancellation.is_cancelled() {
                self.cancelled.store(true, Ordering::SeqCst);
                return Err(ProofUploadError::cancelled());
            }
            if fail {
                return Err(ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "simulated proof upload failure",
                    true,
                ));
            }
            Ok(ProofRoundUploadReceipt {
                round_id: "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e99".to_owned(),
                round_number: 2,
                artifact_ids: vec!["artifact-proof-1".to_owned()],
            })
        })
    }
}

fn proof_script() -> Vec<FakeScript> {
    let agent = FakeScript::success("Implemented the visual fix.")
        .with_file_edit("src/lib.rs", "pub fn fixed() -> bool { true }\n")
        .with_file_edit(".atrium/proof/manifest.json", r#"{"proof":"screenshot"}"#);
    let reviewer = FakeScript::success(approve_json());
    vec![agent, reviewer]
}

fn visual_payload() -> atrium_contracts::worker::RunTaskPayload {
    run_task_payload_with(
        Some(&verify_ok_command()),
        TaskKind::VisualTask,
        "Visual proof task",
        &reviewer_template_text(),
    )
}

#[tokio::test]
async fn fake_runtime_uploads_worktree_proof_round_and_records_artifact_refs() {
    let env = TestEnv::new("p56proofok");
    let repo = env.init_repo(PROJECT_ID);
    let before_git = host_git_config_snapshot();
    let runtime: Arc<dyn atrium_worker::opencode::OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(proof_script()));
    let uploader = Arc::new(RecordingUploader::new(false));
    let executor = AtriumExecutor::with_runtime(runtime).with_proof_uploader(uploader.clone());
    let services = env.services();
    let payload = visual_payload();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload.clone()),
        Cancellation::new(),
    );
    let (execution, events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        execution.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        execution.error
    );
    assert!(execution.error.is_none());
    let result = expect_run_result(&execution);
    assert!(result.failure.is_none());
    assert!(!result.dirty_tree);
    assert_eq!(result.artifacts.len(), 1);
    let artifact = &result.artifacts[0];
    assert_eq!(artifact.kind, "proof_manifest");
    assert_eq!(artifact.path, ".atrium/proof/manifest.json");
    assert_eq!(artifact.mime, "application/json");
    assert_eq!(
        artifact.size_bytes,
        r#"{"proof":"screenshot"}"#.len() as u64
    );

    let requests = uploader.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.run_id.to_string(), RUN_ID);
    assert_eq!(request.command_id.to_string(), COMMAND_ID);
    assert_eq!(request.lease_id.to_string(), LEASE_ID);
    assert_eq!(request.idempotency_key, format!("proof-round-{COMMAND_ID}"));
    assert_eq!(request.artifacts.len(), 1);
    assert_eq!(request.artifacts[0].kind, RoundArtifactKind::Manifest);
    assert_eq!(request.artifacts[0].filename, "manifest.json");
    assert_eq!(request.artifacts[0].mime, "application/json");
    assert_eq!(request.artifacts[0].size_bytes, artifact.size_bytes);
    assert_eq!(
        request.artifacts[0]
            .path
            .file_name()
            .and_then(|name| name.to_str()),
        Some("manifest.json")
    );
    let debug = format!("{request:?}");
    assert!(!debug.contains(LEASE_TOKEN));
    assert!(!debug.contains(WORKER_TOKEN));
    assert!(debug.contains("[REDACTED]"));
    let summary = request.summary.as_deref().unwrap_or_default();
    assert!(!summary.contains(WORKER_TOKEN));
    assert!(!summary.contains(LEASE_TOKEN));
    assert!(summary.contains("Worker proof round"));

    assert!(has_signal(&events, "proof.uploaded"));
    assert!(!has_signal(&events, "proof.upload_failed"));
    let phase_list = phases(&events);
    assert!(phase_list.iter().any(|phase| phase == "proof_upload"));
    assert!(phase_list.iter().any(|phase| phase == "cleanup"));
    let events_json = serde_json::to_string(
        &events
            .iter()
            .map(|event| event.payload.clone())
            .collect::<Vec<_>>(),
    )
    .expect("events json");
    assert!(!events_json.contains(LEASE_TOKEN));
    assert!(!events_json.contains(WORKER_TOKEN));
    assert!(events_json.contains("artifact-proof-1"));
    assert_eq!(host_git_config_snapshot(), before_git);
    assert!(!env.worktree_path().exists());
    assert!(env.branch_exists(&repo, &format!("atrium/task-{TASK_ID}")));
}

#[tokio::test]
async fn proof_upload_failure_is_infrastructure_and_recovery_succeeds() {
    let env = TestEnv::new("p56prooffail");
    let _repo = env.init_repo(PROJECT_ID);
    let runtime: Arc<dyn atrium_worker::opencode::OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(proof_script()));
    let uploader = Arc::new(RecordingUploader::new(true));
    let executor = AtriumExecutor::with_runtime(runtime).with_proof_uploader(uploader.clone());
    let services = env.services();
    let payload = visual_payload();
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload.clone()),
        Cancellation::new(),
    );
    let (execution, events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(execution.status, CommandResultStatus::Failed);
    let error = execution.error.as_ref().expect("command error");
    assert_eq!(error.code, "proof_upload_failed");
    assert_eq!(error.classification, ProtocolFailureClass::Infrastructure);
    assert!(error.retryable);
    let result = expect_run_result(&execution);
    let failure = result.failure.as_ref().expect("run failure");
    assert_eq!(
        failure.reason,
        atrium_contracts::domain::FailureReason::ArtifactIoFailed
    );
    assert_eq!(failure.classification, ProtocolFailureClass::Infrastructure);
    assert!(result.artifacts.is_empty());
    assert!(
        RunFailureClassifier::classify(FailureReason::ArtifactIoFailed, None).is_infrastructure()
    );
    assert!(has_signal(&events, "proof.upload_failed"));
    assert!(!has_signal(&events, "proof.uploaded"));
    assert_eq!(uploader.requests().len(), 1);
    let events_json = serde_json::to_string(
        &events
            .iter()
            .map(|event| event.payload.clone())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(!events_json.contains(LEASE_TOKEN));
    assert!(!events_json.contains(WORKER_TOKEN));
    assert!(!events_json.contains("proof.uploaded"));

    // Recovery: a retry run with a healthy uploader uploads the proof round and succeeds.
    uploader.set_failing(false);
    let runtime: Arc<dyn atrium_worker::opencode::OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(proof_script()));
    let executor = AtriumExecutor::with_runtime(runtime).with_proof_uploader(uploader.clone());
    let (context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        Cancellation::new(),
    );
    let (recovered, recovered_events) = run_context(executor, context, &mut receiver).await;
    assert_eq!(
        recovered.status,
        CommandResultStatus::Succeeded,
        "{:?}",
        recovered.error
    );
    let recovered_result = expect_run_result(&recovered);
    assert_eq!(recovered_result.artifacts.len(), 1);
    assert!(has_signal(&recovered_events, "proof.uploaded"));
    assert_eq!(uploader.requests().len(), 2);
    // Same command idempotency key on retry so server replays instead of duplicating.
    let requests = uploader.requests();
    assert_eq!(requests[0].idempotency_key, requests[1].idempotency_key);
}

#[tokio::test]
async fn proof_upload_cancellation_prevents_fake_success() {
    let env = TestEnv::new("p56proofcancel");
    let _repo = env.init_repo(PROJECT_ID);
    let runtime: Arc<dyn atrium_worker::opencode::OpenCodeRuntime> =
        Arc::new(FakeRuntime::with_scripts(proof_script()));
    let uploader = Arc::new(RecordingUploader::new(false));
    let executor = AtriumExecutor::with_runtime(runtime).with_proof_uploader(uploader.clone());
    let services = env.services();
    let payload = visual_payload();
    let cancellation = Cancellation::new();
    let (mut context, mut receiver) = context_for(
        &services,
        CommandPayload::RunTask(payload),
        cancellation.clone(),
    );
    cancellation.cancel(CommandCancelReason::Shutdown);
    context.cancellation = cancellation;
    let (execution, events) = run_context(executor, context, &mut receiver).await;
    assert_ne!(execution.status, CommandResultStatus::Succeeded);
    assert!(uploader.requests().is_empty());
    assert!(!has_signal(&events, "proof.uploaded"));
}

struct ScriptedWire {
    attempts: AtomicUsize,
    fail_until: usize,
}

impl ProofRoundWire for ScriptedWire {
    fn send_once<'a>(&'a self, _request: &'a ProofRoundUploadRequest) -> ProofUploadFuture<'a> {
        Box::pin(async move {
            let attempt = self.attempts.fetch_add(1, Ordering::SeqCst);
            if attempt < self.fail_until {
                Err(ProofUploadError::new(
                    ProofUploadErrorKind::Transport,
                    "transient transport error",
                    true,
                ))
            } else {
                Ok(ProofRoundUploadReceipt {
                    round_id: "proof-round-1".to_owned(),
                    round_number: 2,
                    artifact_ids: vec!["artifact-1".to_owned()],
                })
            }
        })
    }
}

fn upload_request_fixture() -> ProofRoundUploadRequest {
    ProofRoundUploadRequest {
        run_id: RunId::parse(RUN_ID).unwrap(),
        command_id: CommandId::parse(COMMAND_ID).unwrap(),
        lease_id: LeaseId::parse(LEASE_ID).unwrap(),
        lease_token: LEASE_TOKEN.to_owned(),
        idempotency_key: format!("proof-round-{COMMAND_ID}"),
        summary: Some("Worker proof round".to_owned()),
        annotations: Vec::new(),
        artifacts: Vec::new(),
    }
}

#[tokio::test]
async fn retrying_uploader_retries_transient_failures_and_honors_cancellation() {
    let wire = ScriptedWire {
        attempts: AtomicUsize::new(0),
        fail_until: 2,
    };
    let uploader = RetryingProofUploader::new(wire, 3, Duration::from_millis(1));
    let receipt = uploader
        .upload_proof_round(upload_request_fixture(), Cancellation::new())
        .await
        .expect("retry succeeds");
    assert_eq!(receipt.round_id, "proof-round-1");
    assert_eq!(receipt.round_number, 2);
    assert_eq!(uploader.wire().attempts.load(Ordering::SeqCst), 3);

    let wire = ScriptedWire {
        attempts: AtomicUsize::new(0),
        fail_until: 5,
    };
    let uploader = RetryingProofUploader::new(wire, 2, Duration::from_millis(1));
    let error = uploader
        .upload_proof_round(upload_request_fixture(), Cancellation::new())
        .await
        .expect_err("attempts exhausted");
    assert_eq!(error.kind, ProofUploadErrorKind::Transport);
    assert!(error.retryable);
    assert_eq!(uploader.wire().attempts.load(Ordering::SeqCst), 2);

    let wire = ScriptedWire {
        attempts: AtomicUsize::new(0),
        fail_until: 10,
    };
    let uploader = RetryingProofUploader::new(wire, 5, Duration::from_secs(30));
    let cancelled = Cancellation::new();
    cancelled.cancel(CommandCancelReason::Shutdown);
    let error = uploader
        .upload_proof_round(upload_request_fixture(), cancelled)
        .await
        .expect_err("cancelled");
    assert_eq!(error.kind, ProofUploadErrorKind::Cancelled);
    assert_eq!(uploader.wire().attempts.load(Ordering::SeqCst), 0);

    // Cancellation during retry backoff aborts promptly instead of sleeping 30 seconds.
    let wire = ScriptedWire {
        attempts: AtomicUsize::new(0),
        fail_until: 10,
    };
    let uploader = RetryingProofUploader::new(wire, 5, Duration::from_secs(30));
    let cancel_token = Cancellation::new();
    let cancel_clone = cancel_token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        cancel_clone.cancel(CommandCancelReason::Shutdown);
    });
    let started = Instant::now();
    let error = uploader
        .upload_proof_round(upload_request_fixture(), cancel_token)
        .await
        .expect_err("cancelled during backoff");
    assert_eq!(error.kind, ProofUploadErrorKind::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(uploader.wire().attempts.load(Ordering::SeqCst), 1);
}

fn unique_temp_root(label: &str) -> PathBuf {
    static SEQ: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "atrium-p506-{label}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("temp root");
    root
}

#[test]
fn proof_collection_is_bounded_sorted_hashed_and_path_safe() {
    let root = unique_temp_root("collect");
    assert!(
        collect_worktree_proof(&root)
            .expect("missing dir ok")
            .is_none()
    );
    let proof_dir = root.join(".atrium").join("proof");
    fs::create_dir_all(&proof_dir).unwrap();
    let manifest = br#"{"proof":"manifest"}"#;
    fs::write(proof_dir.join("manifest.json"), manifest).unwrap();
    let image = b"\x89PNG\r\n\x1a\nfake";
    fs::write(proof_dir.join("screen.png"), image).unwrap();
    fs::write(proof_dir.join(".hidden.png"), b"hidden").unwrap();
    fs::write(proof_dir.join("notes.txt"), b"ignored").unwrap();
    let collected = collect_worktree_proof(&root)
        .expect("collect ok")
        .expect("proof present");
    assert_eq!(collected.artifacts.len(), 2);
    assert_eq!(collected.artifacts[0].filename, "manifest.json");
    assert_eq!(collected.artifacts[0].kind, RoundArtifactKind::Manifest);
    assert_eq!(collected.artifacts[0].mime, "application/json");
    assert_eq!(collected.artifacts[0].size_bytes, manifest.len() as u64);
    assert_eq!(collected.artifacts[0].sha256.to_string(), {
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(manifest);
        let mut hex = String::new();
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(hex, "{byte:02x}");
        }
        format!("sha256:{hex}")
    });
    assert_eq!(collected.artifacts[1].filename, "screen.png");
    assert_eq!(collected.artifacts[1].kind, RoundArtifactKind::Screenshot);
    assert_eq!(collected.artifacts[1].mime, "image/png");

    // Too many proof artifacts -> fixed TooManyArtifacts error.
    let many = unique_temp_root("collectmany");
    let many_dir = many.join(".atrium").join("proof");
    fs::create_dir_all(&many_dir).unwrap();
    for index in 0..13 {
        fs::write(many_dir.join(format!("proof-{index}.json")), b"{}").unwrap();
    }
    assert_eq!(
        collect_worktree_proof(&many).unwrap_err(),
        ProofCollectError::TooManyArtifacts
    );

    // Oversized JSON proof artifact -> TooLarge.
    let large = unique_temp_root("collectlarge");
    let large_dir = large.join(".atrium").join("proof");
    fs::create_dir_all(&large_dir).unwrap();
    fs::write(
        large_dir.join("trace.json"),
        vec![b'x'; usize::try_from(5 * 1024 * 1024 + 1).unwrap()],
    )
    .unwrap();
    assert_eq!(
        collect_worktree_proof(&large).unwrap_err(),
        ProofCollectError::TooLarge
    );

    // Proof path that is a file instead of directory -> UnsafePath.
    let unsafe_root = unique_temp_root("collectunsafe");
    fs::create_dir_all(unsafe_root.join(".atrium")).unwrap();
    fs::write(unsafe_root.join(".atrium").join("proof"), b"not a dir").unwrap();
    assert_eq!(
        collect_worktree_proof(&unsafe_root).unwrap_err(),
        ProofCollectError::UnsafePath
    );

    let empty = CollectedProof {
        artifacts: Vec::new(),
    };
    assert!(empty.artifacts.is_empty());
    let _ = json!({"ok": true});
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&many);
    let _ = fs::remove_dir_all(&large);
    let _ = fs::remove_dir_all(&unsafe_root);
}
