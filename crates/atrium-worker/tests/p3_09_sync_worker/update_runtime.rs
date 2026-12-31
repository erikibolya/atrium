//! Exercise the real control loop while a synchronous artifact fetch cannot be interrupted.
use super::{FakeState, TestEnv, runtime_config, update_config, wire_after};
use crate::p3_09_support::{
    EXPECTED_COMMIT, FixtureFetcher, RecordingRestartRequester, fixture_bundle,
    fixture_trusted_keys, seed_old_release,
};
use atrium_contracts::updates::{UpdateJobStatus, WorkerUpdateJobDispatch};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, RuntimeError, UnavailableExecutorHandler, WorkerRuntime,
};
use atrium_worker::update::bridge::WorkerUpdateBridge;
use atrium_worker::update::drain::ImmediateDrainGate;
use atrium_worker::update::install::read_current_pointer;
use atrium_worker::update::{
    FixtureUpdateVerifier, UpdateArtifactFetcher, UpdateFailure, UpdateVerifierConfig,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

struct SlowFetch {
    inner: FixtureFetcher,
    release: Mutex<Option<mpsc::Receiver<()>>>,
}

impl UpdateArtifactFetcher for SlowFetch {
    fn fetch(&self, url: &str, limit: u64) -> Result<Vec<u8>, UpdateFailure> {
        let bytes = self.inner.fetch(url, limit)?;
        if let Some(release) = self.release.lock().unwrap().take() {
            release
                .recv_timeout(Duration::from_secs(10))
                .expect("fetch gate");
        }
        Ok(bytes)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Finish {
    Shutdown,
    Revoke,
    Restart,
}

fn receipt(dispatch: &WorkerUpdateJobDispatch, report: &Value, status: UpdateJobStatus) -> Value {
    let mut job = json!(dispatch.payload);
    job.as_object_mut().unwrap().remove("signature");
    job.as_object_mut()
        .unwrap()
        .extend(report.as_object().unwrap().clone());
    job["job_id"] = json!(dispatch.job_id);
    job["attempt"] = json!(dispatch.attempt);
    job["signing_key_id"] = json!(dispatch.signed_manifest.signing_key_id);
    job["manifest"] = json!(dispatch.signed_manifest.manifest);
    job["created_at"] = json!(wire_after(-1));
    job["updated_at"] = json!(wire_after(0));
    if status == UpdateJobStatus::Draining {
        job["drain_deadline_at"] = json!(wire_after(60));
    }
    if status.is_terminal() {
        job["finished_at"] = json!(wire_after(0));
    }
    json!({"job":job})
}

async fn request(listener: &TcpListener) -> (tokio::net::TcpStream, String, Value) {
    let mut reader = BufReader::new(listener.accept().await.unwrap().0);
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    let path = line
        .strip_prefix("POST ")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    let mut length = 0;
    loop {
        line.clear();
        assert!(reader.read_line(&mut line).await.unwrap() > 0);
        if line == "\r\n" {
            break;
        }
        if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = size.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await.unwrap();
    (
        reader.into_inner(),
        path,
        serde_json::from_slice(&body).unwrap(),
    )
}

fn exercise(finish: Finish) {
    let env = TestEnv::new();
    let config = update_config(&env);
    let root = config.update_root.clone();
    let (_, old_binary) = seed_old_release(&root);
    let current = root.join("current");
    let old = std::fs::read(&current).unwrap();
    let bundle = fixture_bundle(
        "9.0.0",
        EXPECTED_COMMIT,
        wire_after(-60),
        wire_after(600),
        std::collections::BTreeMap::new(),
    );
    let dispatch = bundle.dispatch;
    let (release, gate) = mpsc::channel();
    let fetch = Arc::new(SlowFetch {
        inner: FixtureFetcher::new(&bundle.artifacts),
        release: Mutex::new(Some(gate)),
    });
    let restart = Arc::new(RecordingRestartRequester::exit_for_restart());
    let bridge = WorkerUpdateBridge::with_verifier(
        config,
        UpdateVerifierConfig::with_verifier(
            fixture_trusted_keys(),
            Arc::new(FixtureUpdateVerifier),
        ),
        fetch.clone(),
        Arc::new(ImmediateDrainGate),
        restart.clone(),
    );
    let mut reports = Vec::new();
    let mut beats = 0;
    let mut claimed = false;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let runtime = WorkerRuntime::new(
            runtime_config(&env, &url),
            Arc::new(UnavailableExecutorHandler),
        )
        .unwrap()
        .with_updates(Arc::new(bridge));
        let shutdown = Cancellation::new();
        let run = if finish == Finish::Shutdown {
            tokio::spawn(runtime.run_with_shutdown(shutdown.clone()))
        } else {
            tokio::spawn(runtime.run())
        };
        let state = FakeState::new();
        let serve = async {
            loop {
                let (mut socket, path, body) = request(&listener).await;
                let response = match path.as_str() {
                    "/api/v1/worker/register" | "/api/v1/worker/heartbeat" => {
                        let reply = state.respond("POST", &path, "");
                        let mut value: Value = serde_json::from_str(&reply.body).unwrap();
                        if path.ends_with("/heartbeat") && fetch.inner.calls() > 0 && beats < 3 {
                            beats += 1;
                            if beats == 3 {
                                assert_eq!(std::fs::read(&current).unwrap(), old);
                                match finish {
                                    Finish::Shutdown => {
                                        shutdown.cancel(CommandCancelReason::Shutdown);
                                    }
                                    Finish::Revoke => value["revoked"] = json!(true),
                                    Finish::Restart => release.send(()).unwrap(),
                                }
                            }
                        }
                        value
                    }
                    "/api/v1/worker/update-jobs/claim" => {
                        assert!(!claimed, "duplicate update claim");
                        claimed = true;
                        json!({"job":dispatch})
                    }
                    _ => {
                        assert_eq!(
                            path,
                            format!("/api/v1/worker/update-jobs/{}/state", dispatch.job_id),
                            "unexpected request during update"
                        );
                        let status = serde_json::from_value(body["status"].clone()).unwrap();
                        reports.push(status);
                        receipt(&dispatch, &body, status)
                    }
                }
                .to_string();
                let wire = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                );
                socket.write_all(wire.as_bytes()).await.unwrap();
            }
        };
        let result = tokio::select! {
            result = run => Some(result.unwrap()),
            () = serve => unreachable!(),
            () = tokio::time::sleep(Duration::from_secs(5)) => None,
        };
        let Some(result) = result else {
            let _ = release.send(());
            panic!(
                "worker stalled: {beats} heartbeats during fetch, {} fetches, reports {reports:?}",
                fetch.inner.calls()
            );
        };
        match finish {
            Finish::Restart => assert!(
                matches!(result, Err(RuntimeError::RestartRequired { exit_code: 75 })),
                "{result:?}"
            ),
            Finish::Shutdown => result.unwrap(),
            Finish::Revoke => assert!(matches!(result, Err(RuntimeError::Revoked)), "{result:?}"),
        }
    });
    assert_eq!(beats, 3);
    if finish != Finish::Restart {
        // Return valid bytes only after the control loop has exited.
        release.send(()).unwrap();
    }
    // Dropping the runtime joins even detached spawn_blocking tasks before disk assertions.
    drop(rt);
    assert_eq!(std::fs::read(old_binary).unwrap(), b"old-worker-binary");
    let mut expected = vec![UpdateJobStatus::Verified, UpdateJobStatus::Draining];
    if finish == Finish::Restart {
        expected.extend([UpdateJobStatus::Installed, UpdateJobStatus::Restarted]);
        let pointer = read_current_pointer(&root).unwrap();
        assert_eq!(pointer.commit, EXPECTED_COMMIT);
        assert_eq!(restart.plans.lock().unwrap().len(), 1);
        assert_eq!(
            std::fs::read(
                root.join("releases")
                    .join(pointer.release_id)
                    .join("worker/atrium-worker")
            )
            .unwrap(),
            bundle.artifacts["worker"]
        );
    } else {
        assert_eq!(std::fs::read(current).unwrap(), old);
        assert!(restart.plans.lock().unwrap().is_empty());
        assert_eq!(fetch.inner.calls(), 1);
    }
    assert_eq!(reports, expected);
}

#[test]
fn shutdown_stops_a_blocked_install_before_publication() {
    exercise(Finish::Shutdown);
}

#[test]
fn heartbeat_revocation_stops_a_blocked_install_before_publication() {
    exercise(Finish::Revoke);
}

#[test]
fn heartbeats_continue_through_slow_install_and_restart_exits_75() {
    exercise(Finish::Restart);
}
