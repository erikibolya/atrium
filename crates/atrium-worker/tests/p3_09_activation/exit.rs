//! Check the actual service exit status. A supervisor must not start another
//! eight attempts after a broken update response.

use super::{TestEnv, WORKER_TOKEN, now_ts, worker};
use atrium_contracts::worker::WORKER_PROTOCOL_VERSION;
use atrium_worker::config::{POLL_INTERVAL_ENV, RUNTIME_ENV, SERVER_URL_ENV};
use serde_json::json;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Exhausted,
    Registration(u16),
    Heartbeat(u16),
    ManagedClaim(u16),
    Revoked,
    RejectedReceipt,
}

async fn reply(stream: TcpStream, attempts: &mut usize, stop: Stop, terminal: &mut bool) {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).await.unwrap();
    let mut size = None;
    loop {
        let mut line = String::new();
        assert!(reader.read_line(&mut line).await.unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(raw) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            size = Some(raw.trim().parse::<usize>().unwrap());
        }
    }
    let mut body = vec![0; size.unwrap()];
    reader.read_exact(&mut body).await.unwrap();
    let path = request.split_whitespace().nth(1).unwrap();
    let mut response = json!({
        "server_time": now_ts(), "protocol_version": WORKER_PROTOCOL_VERSION,
        "heartbeat_interval_ms": 25, "lease_ttl_ms": 4000, "claim_wait_max_ms": 0,
        "desired_state": "run", "stale_build": false,
    });
    let status = match (path, stop) {
        ("/api/v1/worker/register", Stop::Registration(code))
        | ("/api/v1/worker/update-jobs/claim", Stop::ManagedClaim(code))
        | ("/api/v1/worker/heartbeat", Stop::Heartbeat(code)) => code,
        ("/api/v1/worker/update-jobs/claim", Stop::RejectedReceipt) if *attempts == 1 => 409,
        _ => 200,
    };
    assert!(!*terminal, "request after permanent rejection: {path}");
    *terminal = status != 200 || (stop == Stop::Revoked && path == "/api/v1/worker/heartbeat");
    let data = match path {
        "/api/v1/worker/register" => {
            response["worker_id"] = json!("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e0d");
            response.to_string()
        }
        "/api/v1/worker/heartbeat" => {
            response["revoked"] = json!(stop == Stop::Revoked);
            response["cancel_requested"] = json!([]);
            response.to_string()
        }
        "/api/v1/worker/update-jobs/claim" => {
            *attempts += 1;
            assert!(*attempts <= 8);
            "{".to_owned()
        }
        _ => panic!("unexpected worker request during delivery: {path}"),
    };
    let data = if status == 200 {
        data
    } else {
        json!({"error":{"code":"denied","message":"Access denied."}}).to_string()
    };
    let response = format!(
        "HTTP/1.1 {status} Reply\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",
        data.len()
    );
    reader
        .into_inner()
        .write_all(response.as_bytes())
        .await
        .unwrap();
}

async fn run(stop: Stop) -> String {
    let env = TestEnv::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut cmd = worker(&env);
    if matches!(stop, Stop::ManagedClaim(_)) {
        super::private_root(&env);
        let selection = super::managed(&env, b"unused".to_vec(), "9.0.0");
        cmd.arg("--launch-managed")
            .env(super::UPDATE_JOB_ENV, selection.dispatch.job_id)
            .env(super::UPDATE_TRUSTED_KEYS_ENV, selection.keys)
            .env(super::RELEASE_BASE_ENV, super::BASE)
            .env(super::MANIFEST_PIN_ENV, &selection.pin)
            .env(super::RESTART_APPROVAL_ENV, &selection.pin);
    }
    let mut child = cmd
        .env(SERVER_URL_ENV, url)
        .env(RUNTIME_ENV, "fake")
        .env(POLL_INTERVAL_ENV, "15")
        .env("ATRIUM_WORKER_DISK_CLEAN_GIB", "2")
        .env("ATRIUM_WORKER_DISK_STOP_GIB", "1")
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let status = tokio::task::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                child.wait().unwrap();
                panic!("worker did not stop after a terminal response");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        child.wait_with_output().unwrap()
    });
    let mut attempts = 0;
    let mut terminal = false;
    let output = tokio::select! {
        result = status => result.unwrap(),
        () = async {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                reply(stream, &mut attempts, stop, &mut terminal).await;
            }
        } => unreachable!(),
    };
    if stop == Stop::Exhausted {
        assert_eq!(attempts, 8);
    } else {
        assert!(terminal);
    }
    assert!(!format!("{output:?}").contains(WORKER_TOKEN));
    assert_eq!(output.status.code(), Some(3));
    assert!(!env.data_dir.join("updates/current").exists());
    String::from_utf8(output.stderr).unwrap()
}

#[tokio::test]
async fn exhausted_delivery_stops_the_process_with_exit_three() {
    assert!(
        run(Stop::Exhausted)
            .await
            .contains("update_delivery_exhausted")
    );
}

#[tokio::test]
async fn permanent_delivery_rejection_requires_manual_reconciliation() {
    assert!(
        run(Stop::RejectedReceipt)
            .await
            .contains("update receipt rejected")
    );
}

#[tokio::test]
async fn approved_job_cannot_silently_disable_updates_after_first_claim_denial() {
    for code in [401, 403] {
        let error = run(Stop::ManagedClaim(code)).await;
        assert!(error.contains("authentication failed"));
    }
}

#[tokio::test]
async fn refused_managed_job_pin_requires_manual_reconciliation() {
    let error = run(Stop::ManagedClaim(409)).await;
    assert!(error.contains("reconciliation"), "{error}");
}

#[tokio::test]
async fn permanent_registration_rejection_stops_the_process_without_restarting() {
    for code in [401, 403, 426] {
        let error = run(Stop::Registration(code)).await;
        assert!(error.contains(if code == 426 {
            "protocol version"
        } else {
            "authentication failed"
        }));
    }
}

#[tokio::test]
async fn revoked_heartbeat_stops_the_process_without_restarting() {
    assert!(
        run(Stop::Revoked)
            .await
            .contains("registration was revoked")
    );
    for code in [401, 403] {
        assert!(
            run(Stop::Heartbeat(code))
                .await
                .contains("authentication failed")
        );
    }
}

#[test]
fn service_restarts_for_handoff_and_transient_errors_only() {
    let template = include_str!("../../../../deploy/wsl/atrium-worker.service");
    let directives: Vec<_> = template.lines().map(str::trim).collect();
    assert!(directives.contains(&"Restart=always"));
    let prevent: Vec<_> = directives
        .iter()
        .filter_map(|s| s.strip_prefix("RestartPreventExitStatus="))
        .collect();
    assert_eq!(prevent, ["3"]);
}
