//! Loopback worker protocol shared by activation and executable probe tests.
use super::now_ts;
use atrium_contracts::updates::{UpdateJobStatus, WorkerUpdateJobDispatch};
use atrium_contracts::worker::WORKER_PROTOCOL_VERSION;
use atrium_worker::runtime::{RuntimeError, UnavailableExecutorHandler, WorkerRuntime};
use atrium_worker::update::WorkerUpdateBridge;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

pub(super) async fn request(
    listener: &tokio::net::TcpListener,
) -> (tokio::net::TcpStream, String, Vec<u8>) {
    let (socket, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(socket);
    let mut request = String::new();
    reader.read_line(&mut request).await.unwrap();
    let path = request.split_whitespace().nth(1).unwrap().to_owned();
    let mut length = 0;
    loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).await.unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = size.trim().parse::<usize>().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.unwrap();
    (reader.into_inner(), path, body)
}

pub(super) async fn respond(mut socket: tokio::net::TcpStream, body: &str) {
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

pub(super) fn receipt_view(
    dispatch: &WorkerUpdateJobDispatch,
    report: &serde_json::Value,
    status: UpdateJobStatus,
) -> serde_json::Value {
    let mut view = json!(dispatch.payload);
    view.as_object_mut().unwrap().remove("signature");
    view.as_object_mut()
        .unwrap()
        .extend(report.as_object().unwrap().clone());
    view["job_id"] = json!(dispatch.job_id);
    view["attempt"] = json!(dispatch.attempt);
    view["signing_key_id"] = json!(dispatch.signed_manifest.signing_key_id);
    view["manifest"] = json!(dispatch.signed_manifest.manifest);
    view["created_at"] = json!(now_ts());
    view["updated_at"] = json!(now_ts());
    if status == UpdateJobStatus::Draining {
        view["drain_deadline_at"] = json!(now_ts());
    }
    if status.is_terminal() {
        view["finished_at"] = json!(now_ts());
    }
    view
}

pub(super) fn control(register: bool, revoked: bool) -> String {
    let mut reply = json!({
        "server_time": now_ts(), "protocol_version": WORKER_PROTOCOL_VERSION,
        "heartbeat_interval_ms": 25, "lease_ttl_ms": 4000, "claim_wait_max_ms": 0,
        "desired_state": "run", "stale_build": false,
    });
    if register {
        reply["worker_id"] = json!("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d");
    } else {
        reply["revoked"] = json!(revoked);
        reply["cancel_requested"] = json!([]);
    }
    reply.to_string()
}

pub(super) async fn rejected_probe(
    env: &super::TestEnv,
    bridge: WorkerUpdateBridge,
    job: &WorkerUpdateJobDispatch,
) {
    use std::sync::Arc;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = WorkerRuntime::new(
        env.config_at(&url, "fake"),
        Arc::new(UnavailableExecutorHandler),
    )
    .unwrap()
    .with_updates(Arc::new(bridge));
    let mut expected = [
        UpdateJobStatus::Verified,
        UpdateJobStatus::Draining,
        UpdateJobStatus::Failed,
    ]
    .into_iter();
    let serve = async {
        loop {
            let (socket, path, body) = request(&listener).await;
            let reply = match path.as_str() {
                "/api/v1/worker/register" => control(true, false),
                "/api/v1/worker/heartbeat" => control(false, false),
                "/api/v1/worker/update-jobs/claim" => json!({"job":job}).to_string(),
                _ => {
                    assert_eq!(
                        path,
                        format!("/api/v1/worker/update-jobs/{}/state", job.job_id)
                    );
                    let report: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let status = expected.next().unwrap();
                    assert_eq!(report["status"], json!(status));
                    let mut view = receipt_view(job, &report, status);
                    if status == UpdateJobStatus::Failed {
                        assert_eq!(report["error_code"], "install_conflict");
                        for key in ["error_code", "error_message"] {
                            view.as_object_mut().unwrap().remove(key);
                            view[format!("last_{key}")] = report[key].clone();
                        }
                    }
                    json!({"job":view}).to_string()
                }
            };
            respond(socket, &reply).await;
        }
    };
    let result = tokio::select! {
        result = worker.run() => result,
        () = serve => unreachable!(),
        () = tokio::time::sleep(std::time::Duration::from_secs(8)) => panic!("worker stalled"),
    };
    assert_eq!(result, Err(RuntimeError::UpdateReconciliation));
    assert!(expected.next().is_none());
}
