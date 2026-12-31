//! Drive a signed managed release through the runtime, including concurrent
//! control replies. Only a disposable fixture executable and loopback are used.
use super::wire::{self as ack, control};
use super::{TestEnv, fixture, managed, private_root};
use atrium_contracts::updates::{UpdateJobStatus, WorkerUpdateJobDispatch};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, RuntimeError, UnavailableExecutorHandler, WorkerRuntime,
};
use serde_json::{Value, json};
use std::{fs, sync::Arc, time::Duration};
use tokio::net::TcpListener;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    FastRevoked,
    FastConfirmed,
    FastShutdown,
    Revoked,
    Confirmed,
    Unavailable,
    FailedHandoff,
}

fn receipt(
    case: Case,
    root: &std::path::Path,
    dispatch: &WorkerUpdateJobDispatch,
    body: &[u8],
) -> (UpdateJobStatus, String) {
    let report: Value = serde_json::from_slice(body).unwrap();
    let status = serde_json::from_value(report["status"].clone()).unwrap();
    let mut view = ack::receipt_view(dispatch, &report, status);
    if status == UpdateJobStatus::Installed && case == Case::FailedHandoff {
        assert!(root.join("pending").exists());
        // Lose the pointer between the installed report and the restart check.
        fs::remove_file(root.join("current")).unwrap();
    }
    if status == UpdateJobStatus::Failed {
        assert!(case == Case::FailedHandoff);
        assert_eq!(report["error_code"], "install_conflict");
        view.as_object_mut().unwrap().remove("error_code");
        view.as_object_mut().unwrap().remove("error_message");
        view["last_error_code"] = report["error_code"].clone();
        view["last_error_message"] = report["error_message"].clone();
        view["installed_version"] = json!(dispatch.payload.target_version);
        view["drained"] = json!(true);
        view["restart_scheduled"] = json!(false);
    }
    (status, json!({"job":view}).to_string())
}

#[allow(clippy::too_many_lines)]
async fn run(case: Case) {
    let fast = matches!(
        case,
        Case::FastRevoked | Case::FastConfirmed | Case::FastShutdown
    );
    let shutdown = Cancellation::new();
    let mut after_ack = false;
    let env = TestEnv::new();
    let root = private_root(&env);
    let selection = managed(&env, fixture(&env), "9.0.0");
    let dispatch = &selection.dispatch;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = WorkerRuntime::new(
        env.config_at(&url, "fake"),
        Arc::new(UnavailableExecutorHandler),
    )
    .unwrap()
    .with_updates(Arc::new(selection.bridge.clone()));
    let mut terminal = false;
    let mut heartbeat = None;
    let mut claimed = false;
    let serve = async {
        loop {
            let (socket, path, body) = ack::request(&listener).await;
            match path.as_str() {
                "/api/v1/worker/register" if fast => {
                    let mut reply: Value = serde_json::from_str(&control(true, false)).unwrap();
                    reply["heartbeat_interval_ms"] = json!(60_000);
                    ack::respond(socket, &reply.to_string()).await;
                }
                "/api/v1/worker/register" => ack::respond(socket, &control(true, false)).await,
                "/api/v1/worker/heartbeat" if fast => {
                    assert!(!after_ack, "duplicate control request");
                    after_ack = true;
                    assert!(terminal && root.join("pending").exists());
                    assert!(!root.join("committed").exists());
                    if case == Case::FastShutdown {
                        shutdown.cancel(CommandCancelReason::Shutdown);
                        std::future::pending::<()>().await;
                    }
                    ack::respond(socket, &control(false, case == Case::FastRevoked)).await;
                }
                "/api/v1/worker/heartbeat" if case == Case::FailedHandoff => {
                    ack::respond(socket, &control(false, false)).await;
                }
                "/api/v1/worker/heartbeat" => assert!(heartbeat.replace(socket).is_none()),
                "/api/v1/worker/update-jobs/claim" => {
                    assert!(!claimed, "duplicate update claim");
                    claimed = true;
                    ack::respond(socket, &json!({"job":dispatch}).to_string()).await;
                }
                _ => {
                    assert_eq!(
                        path,
                        format!("/api/v1/worker/update-jobs/{}/state", dispatch.job_id),
                        "work resumed despite an unresolved handoff"
                    );
                    let (status, reply) = receipt(case, &root, dispatch, &body);
                    if !fast && status == UpdateJobStatus::Restarted && heartbeat.is_none() {
                        // The first heartbeat is due one interval after registration.
                        // Ensure overlap even when all local stages were very fast.
                        let (beat, route, _) = ack::request(&listener).await;
                        assert_eq!(route, "/api/v1/worker/heartbeat");
                        heartbeat = Some(beat);
                    }
                    ack::respond(socket, &reply).await;
                    if status.is_terminal() {
                        assert!(
                            !terminal,
                            "terminal report repeated despite a valid receipt"
                        );
                        terminal = true;
                        if !fast && status == UpdateJobStatus::Restarted {
                            let held = heartbeat.take().expect("concurrent heartbeat");
                            // Give the receipt time to complete while the worker
                            // still has no answer to its authorization check.
                            tokio::time::sleep(Duration::from_millis(350)).await;
                            assert!(
                                !root.join("committed").exists(),
                                "activation before heartbeat"
                            );
                            if case == Case::Unavailable {
                                drop(held);
                            } else {
                                ack::respond(held, &control(false, case == Case::Revoked)).await;
                            }
                        }
                    }
                }
            }
        }
    };
    let result = tokio::select! {
        result = worker.run_with_shutdown(shutdown.clone()) => result,
        () = serve => unreachable!(),
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("worker stalled"),
    };
    assert!(claimed && terminal);
    assert_eq!(after_ack, fast);
    match case {
        Case::FastShutdown => assert_eq!(result, Ok(())),
        Case::Revoked | Case::FastRevoked => assert_eq!(result, Err(RuntimeError::Revoked)),
        Case::Confirmed | Case::FastConfirmed => {
            assert_eq!(result, Err(RuntimeError::RestartRequired { exit_code: 75 }));
        }
        Case::FailedHandoff | Case::Unavailable => {
            assert_eq!(result, Err(RuntimeError::UpdateReconciliation));
        }
    }
    let confirmed = matches!(case, Case::Confirmed | Case::FastConfirmed);
    assert_eq!(root.join("committed").exists(), confirmed);
    assert_eq!(root.join("pending").exists(), !confirmed);
    assert_eq!(
        selection.bridge.executor().launch_managed(true).is_ok(),
        confirmed
    );
}

#[tokio::test]
async fn fast_update_requires_control_confirmation_before_activation() {
    run(Case::FastRevoked).await;
    run(Case::FastConfirmed).await;
}

#[tokio::test]
async fn shutdown_interrupts_the_final_control_request() {
    run(Case::FastShutdown).await;
}

#[tokio::test]
async fn empty_redeliveries_after_lost_transition_do_not_resume_work() {
    use tokio::io::AsyncWriteExt;
    for lost in [UpdateJobStatus::Verified, UpdateJobStatus::Draining] {
        let env = TestEnv::new();
        let root = private_root(&env);
        let selection = managed(&env, fixture(&env), "9.0.0");
        let dispatch = &selection.dispatch;
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let worker = WorkerRuntime::new(
            env.config_at(&url, "fake"),
            Arc::new(UnavailableExecutorHandler),
        )
        .unwrap()
        .with_updates(Arc::new(selection.bridge));
        let mut claims = 0;
        let serve = async {
            loop {
                let (mut socket, path, body) = ack::request(&listener).await;
                match path.as_str() {
                    "/api/v1/worker/register" => ack::respond(socket, &control(true, false)).await,
                    "/api/v1/worker/heartbeat" => {
                        ack::respond(socket, &control(false, false)).await;
                    }
                    "/api/v1/worker/update-jobs/claim" => {
                        claims += 1;
                        if claims == 1 {
                            ack::respond(socket, &json!({"job":dispatch}).to_string()).await;
                        } else {
                            socket
                                .write_all(b"HTTP/1.1 204 No Content\r\n\r\n")
                                .await
                                .unwrap();
                        }
                    }
                    _ if path.ends_with("/state") => {
                        let (status, reply) = receipt(Case::Confirmed, &root, dispatch, &body);
                        if status != lost {
                            assert_eq!(status, UpdateJobStatus::Verified);
                            ack::respond(socket, &reply).await;
                        }
                    }
                    _ => panic!("work resumed after lost {lost:?}: {path}"),
                }
            }
        };
        let result = tokio::select! {
            result = worker.run() => result,
            () = serve => unreachable!(),
            () = tokio::time::sleep(Duration::from_secs(20)) => panic!("worker stalled"),
        };
        assert_eq!(result, Err(RuntimeError::UpdateDeliveryExhausted));
        assert_eq!(claims, 8);
        assert!(!root.join("pending").exists());
        assert!(!root.join("current").exists());
    }
}

#[tokio::test]
async fn revocation_after_restart_report_blocks_durable_activation() {
    run(Case::Revoked).await;
}

#[tokio::test]
async fn unavailable_heartbeat_blocks_durable_activation() {
    run(Case::Unavailable).await;
}

#[tokio::test]
async fn confirmed_heartbeat_allows_the_acknowledged_activation() {
    run(Case::Confirmed).await;
}

#[tokio::test]
async fn failed_managed_handoff_never_returns_to_work() {
    run(Case::FailedHandoff).await;
}
