//! Lose both post-install replies after reading the POST. Only exact retries may progress.
use super::wire::{control, receipt_view, request, respond};
use super::{TestEnv, WORKER_TOKEN, now_ts};
use atrium_contracts::ids::WorkerId;
use atrium_contracts::updates::{UpdateJobStatus, WorkerUpdateJobDispatch};
use atrium_worker::client::WorkerClient;
use atrium_worker::config::SecretToken;
use atrium_worker::runtime::{RuntimeError, UnavailableExecutorHandler, WorkerRuntime};
use atrium_worker::update::bridge::WorkerUpdateBridge;
use serde_json::json;

fn assert_pending_receipt(
    root: &std::path::Path,
    body: &[u8],
    dispatch: &WorkerUpdateJobDispatch,
    status: UpdateJobStatus,
) {
    assert!(root.join("pending").exists());
    assert!(!root.join("committed").exists());
    // The v1 wire format omits attempt 1. Decode it as the server does.
    let typed: atrium_contracts::updates::WorkerUpdateStateReport =
        serde_json::from_slice(body).unwrap();
    assert_eq!(typed.attempt, dispatch.attempt);
    let receipt = std::fs::read_dir(root).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("restart-")
    });
    assert_eq!(receipt, status == UpdateJobStatus::Restarted);
}

pub(super) async fn handoff(
    bridge: &WorkerUpdateBridge,
    dispatch: &WorkerUpdateJobDispatch,
    env: &TestEnv,
    pending: impl FnOnce(),
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let client = WorkerClient::from_url_and_token(&url, SecretToken::new(WORKER_TOKEN)).unwrap();
    let worker_id = WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").unwrap();
    let root = env.data_dir.join("updates");
    // A standalone caller has no runtime heartbeat and cannot authorize activation.
    assert!(matches!(
        bridge.claim_and_execute(&client, worker_id, now_ts()).await,
        Err(atrium_worker::client::ClientError::Conflict { .. })
    ));
    let worker = WorkerRuntime::new(
        env.config_at(&url, "fake"),
        std::sync::Arc::new(UnavailableExecutorHandler),
    )
    .unwrap()
    .with_updates(std::sync::Arc::new(bridge.clone()));
    let server = async {
        let (socket, path, _) = request(&listener).await;
        assert_eq!(path, "/api/v1/worker/register");
        respond(socket, &control(true, false)).await;
        let mut pending = Some(pending);
        let mut lost = None;
        let mut stale = true;
        for status in [
            UpdateJobStatus::Requested,
            UpdateJobStatus::Verified,
            UpdateJobStatus::Draining,
            UpdateJobStatus::Installed,
            UpdateJobStatus::Installed,
            UpdateJobStatus::Installed,
            UpdateJobStatus::Restarted,
            UpdateJobStatus::Restarted,
        ] {
            let (socket, body) = loop {
                let (socket, path, body) = request(&listener).await;
                if path != "/api/v1/worker/heartbeat" {
                    break (socket, body);
                }
                respond(socket, &control(false, false)).await;
            };
            let job = if status == UpdateJobStatus::Requested {
                json!(dispatch)
            } else {
                let report: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(report["status"], json!(status));
                if matches!(
                    status,
                    UpdateJobStatus::Installed | UpdateJobStatus::Restarted
                ) {
                    assert_pending_receipt(&root, &body, dispatch, status);
                    if let Some(first) = lost.take() {
                        assert_eq!(body, first);
                        if stale {
                            stale = false;
                            let mut wrong = receipt_view(dispatch, &report, status);
                            wrong["attempt"] = json!(dispatch.attempt + 1);
                            respond(socket, &json!({"job":wrong}).to_string()).await;
                            lost = Some(body);
                            continue;
                        }
                    } else {
                        if status == UpdateJobStatus::Restarted {
                            pending.take().unwrap()();
                        }
                        lost = Some(body);
                        continue;
                    }
                }
                receipt_view(dispatch, &report, status)
            };
            let body = json!({"job":job}).to_string();
            respond(socket, &body).await;
        }
        loop {
            let (socket, path, _) = request(&listener).await;
            assert_eq!(path, "/api/v1/worker/heartbeat");
            respond(socket, &control(false, false)).await;
        }
    };
    let result = tokio::select! {
        result = worker.run() => result,
        () = server => unreachable!(),
        () = tokio::time::sleep(std::time::Duration::from_secs(30)) => panic!("worker stalled"),
    };
    assert_eq!(result, Err(RuntimeError::RestartRequired { exit_code: 75 }));
    assert!(!root.join("pending").exists());
    assert!(root.join("committed").exists());
}

#[tokio::test]
async fn idle_claim_recovers_after_a_malformed_reply_without_an_accepted_dispatch() {
    use atrium_worker::client::ClientError;
    use atrium_worker::update::UpdateJobOutcome;
    use tokio::io::AsyncWriteExt;

    let env = TestEnv::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker_id = WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").unwrap();
    let client = WorkerClient::from_url_and_token(&url, SecretToken::new(WORKER_TOKEN)).unwrap();
    let bridge = WorkerUpdateBridge::production(&env.config_at(&url, "fake"), &[]).unwrap();
    let server = async {
        for poll in 0..10 {
            let (mut socket, path, body) = request(&listener).await;
            assert_eq!(path, "/api/v1/worker/update-jobs/claim");
            let claim: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(claim, json!({"worker_id": worker_id}));
            if poll == 0 {
                respond(socket, "{").await;
            } else {
                socket
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            }
        }
    };
    let run = async {
        for poll in 0..10 {
            let result = bridge.claim_and_execute(&client, worker_id, now_ts()).await;
            if poll == 0 {
                assert_eq!(result, Err(ClientError::Decode));
            } else {
                assert_eq!(result, Ok(UpdateJobOutcome::NoJob));
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(server, run);
    })
    .await
    .unwrap();
    assert!(!bridge.update_root().join("current").exists());
}

#[tokio::test]
async fn stale_managed_approval_never_reports_failure_for_a_different_first_job() {
    let env = TestEnv::new();
    let root = super::private_root(&env);
    let selection = super::managed(&env, b"unused".to_vec(), "9.0.0");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut dispatch = selection.dispatch.clone();
    dispatch.job_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0f".into();
    assert_ne!(dispatch.job_id, selection.dispatch.job_id);
    let worker = WorkerRuntime::new(
        env.config_at(&url, "fake"),
        std::sync::Arc::new(UnavailableExecutorHandler),
    )
    .unwrap()
    .with_updates(std::sync::Arc::new(selection.bridge));
    let mut claim = None;
    let server = async {
        loop {
            let (socket, path, body) = request(&listener).await;
            match path.as_str() {
                "/api/v1/worker/register" => respond(socket, &control(true, false)).await,
                "/api/v1/worker/heartbeat" => respond(socket, &control(false, false)).await,
                "/api/v1/worker/update-jobs/claim" => {
                    assert!(claim.is_none());
                    claim = Some(serde_json::from_slice::<serde_json::Value>(&body).unwrap());
                    respond(socket, &json!({"job":dispatch}).to_string()).await;
                }
                _ => panic!("worker must not report or run the unapproved job: {path}"),
            }
        }
    };
    let result = tokio::select! {
        result = worker.run() => result,
        () = server => unreachable!(),
        () = tokio::time::sleep(std::time::Duration::from_secs(10)) => panic!("worker stalled"),
    };
    assert_eq!(result, Err(RuntimeError::UpdateReconciliation));
    assert_eq!(claim.unwrap()["expected_job_id"], selection.dispatch.job_id);
    assert_eq!(selection.fetcher.calls(), 0);
    assert!(selection.restart.plans.lock().unwrap().is_empty());
    assert!(!root.join("current").exists());
    assert!(!root.join("pending").exists());
}

#[tokio::test]
async fn uncertain_transition_cannot_be_replaced_by_a_different_job() {
    let env = TestEnv::new();
    let root = super::private_root(&env);
    let selection = super::managed(&env, b"unused".to_vec(), "9.0.0");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut dispatch = selection.dispatch;
    let worker = WorkerRuntime::new(
        env.config_at(&url, "fake"),
        std::sync::Arc::new(UnavailableExecutorHandler),
    )
    .unwrap()
    .with_updates(std::sync::Arc::new(selection.bridge));
    let mut claims = 0;
    let server = async {
        loop {
            let (socket, path, body) = request(&listener).await;
            match path.as_str() {
                "/api/v1/worker/register" => {
                    respond(socket, &control(true, false)).await;
                }
                "/api/v1/worker/heartbeat" => {
                    respond(socket, &control(false, false)).await;
                }
                "/api/v1/worker/update-jobs/claim" => {
                    claims += 1;
                    assert!(claims <= 2);
                    if claims == 2 {
                        dispatch.attempt += 1;
                        dispatch.job_id = "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0f".into();
                    }
                    respond(socket, &json!({"job":dispatch}).to_string()).await;
                }
                _ => {
                    assert_eq!(claims, 1, "new job must not be reported or executed");
                    let report: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(report["status"], "verified");
                    drop(socket);
                }
            }
        }
    };
    let result = tokio::select! {
        result = worker.run() => result,
        () = server => unreachable!(),
        () = tokio::time::sleep(std::time::Duration::from_secs(10)) => panic!("worker stalled"),
    };
    assert_eq!(claims, 2);
    assert_eq!(result, Err(RuntimeError::UpdateReconciliation));
    assert!(!root.join("current").exists());
}

#[tokio::test]
async fn malformed_claim_transition_and_terminal_replies_have_a_shared_finite_budget() {
    use super::{
        EXPECTED_COMMIT, FixtureFetcher, RecordingDrainGate, RecordingRestartRequester,
        WorkerUpdateConfig, fixture_bundle, wire_ts,
    };
    use crate::p3_09_support::fixture_trusted_keys;
    use atrium_worker::client::ClientError;
    use atrium_worker::update::{FixtureUpdateVerifier, UpdateVerifierConfig};
    use std::sync::Arc;
    let worker_id = WorkerId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d").unwrap();
    for phase in ["claim", "verified", "failed"] {
        let env = TestEnv::new();
        let mut bundle = fixture_bundle(
            "9.0.0",
            EXPECTED_COMMIT,
            wire_ts(1_800_000_000),
            wire_ts(1_800_000_600),
            std::collections::BTreeMap::new(),
        );
        if phase == "failed" {
            bundle.dispatch.signed_manifest.signature.clear();
        }
        let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
        let fetcher = Arc::new(FixtureFetcher::new(&bundle.artifacts));
        let bridge = WorkerUpdateBridge::with_verifier(
            WorkerUpdateConfig::from_lookup(&env.data_dir, &env.tmp_root, |_| None).unwrap(),
            UpdateVerifierConfig::with_verifier(
                fixture_trusted_keys(),
                Arc::new(FixtureUpdateVerifier),
            ),
            fetcher.clone(),
            Arc::new(RecordingDrainGate::drained(0)),
            restart.clone(),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let client =
            WorkerClient::from_url_and_token(&url, SecretToken::new(WORKER_TOKEN)).unwrap();
        let server = async {
            let mut previous = None;
            for attempt in 1..=8 {
                if phase == "verified" || (phase == "failed" && attempt == 1) {
                    let (socket, _, _) = request(&listener).await;
                    bundle.dispatch.attempt = attempt;
                    respond(socket, &json!({"job":bundle.dispatch}).to_string()).await;
                }
                let (socket, _, body) = request(&listener).await;
                if phase != "claim" {
                    let report: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(report["status"], phase);
                    if phase == "failed" {
                        assert_eq!(previous.get_or_insert_with(|| body.clone()), &body);
                    }
                }
                respond(socket, "{").await;
            }
        };
        let run = async {
            for attempt in 1..=9 {
                let error = bridge
                    .clone()
                    .claim_and_execute(&client, worker_id, wire_ts(1_800_000_100))
                    .await
                    .unwrap_err();
                if attempt < 8 {
                    assert_eq!(error, ClientError::Decode);
                } else {
                    assert!(
                        matches!(error, ClientError::Conflict { code, .. } if code == "update_delivery_exhausted")
                    );
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            tokio::join!(server, run);
        })
        .await
        .unwrap();
        assert_eq!(fetcher.calls(), 0);
        assert!(restart.plans.lock().unwrap().is_empty());
        assert!(!bridge.update_root().join("current").exists());
    }
}
