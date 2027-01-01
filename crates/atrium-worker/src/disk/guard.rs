//! Exercise host pressure through the real runtime with predictable local volumes.

#![allow(clippy::too_many_lines, clippy::similar_names, clippy::assert_is_empty)]

use super::{GIB, Pressure};
use crate as atrium_worker;

include!("../../tests/p2_02_worker_runtime/fixture.rs");

const LOCAL_FREE: u64 = 10 * GIB;

fn host_guard_config(env: &HashMap<String, String>) -> WorkerConfig {
    let mut config = WorkerConfig::from_lookup(|k| env.get(k).cloned()).unwrap();
    config.disk.local_sample = Some((LOCAL_FREE, 40 * GIB));
    config
}

#[test]
fn disk_guard_combines_per_root_limits_with_fixed_host_limits() {
    let fixture = RuntimeFixture::new("disk-mixed");
    let sample = fixture.root.join("host-space.json");
    let mut env = fixture.env("http://127.0.0.1:8080");
    env.insert(super::HOST.into(), sample.to_str().unwrap().into());
    let config = WorkerConfig::from_lookup(|k| env.get(k).cloned()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (host, repo, expected) in [
        (80 * GIB, Some(8 * GIB), Pressure::Normal),
        (80 * GIB, Some(8 * GIB - 1), Pressure::Clean),
        (80 * GIB, Some(4 * GIB), Pressure::Clean),
        (80 * GIB, Some(4 * GIB - 1), Pressure::Stop),
        (40 * GIB, Some(8 * GIB), Pressure::Clean),
        (40 * GIB - 1, Some(8 * GIB), Pressure::Stop),
        (80 * GIB, None, Pressure::Unavailable),
    ] {
        fs::write(
            &sample,
            json!({"sampled_at": now, "free_bytes": host}).to_string(),
        )
        .unwrap();
        let disk = config.disk.measure_with(&config, |path| {
            if path == config.repo_root() {
                repo.map(|free| (free, 40 * GIB))
                    .ok_or_else(|| std::io::ErrorKind::NotFound.into())
            } else {
                // Less free space than the repo, but healthy on this smaller volume.
                Ok((2 * GIB, 10 * GIB))
            }
        });
        assert_eq!(disk.pressure, expected, "host={host}, repo={repo:?}");
        assert_eq!(disk.local_free_bytes, repo.map(|_| 2 * GIB));
        assert_eq!(disk.host_free_bytes, Some(host));
    }
}

#[tokio::test]
async fn disk_guard_waits_for_host_space_without_losing_heartbeats_or_claiming() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("disk-guard");
    let sample = fixture.root.join("host-space.json");
    let mut env = fixture.env(server.base_url());
    env.insert(
        "ATRIUM_WORKER_HOST_SPACE_FILE".into(),
        sample.to_str().unwrap().into(),
    );
    let config = host_guard_config(&env);
    let runtime = WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result())))
        .expect("runtime");
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let task = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    let claims = |state: &FakeState| {
        state
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.path.ends_with("/commands/claim"))
    };
    let beats = |state: &FakeState| {
        state
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.path.ends_with("/heartbeat"))
            .count()
    };
    let publish = |age: u64, free_gib: u64| {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        fs::write(
            &sample,
            serde_json::json!({
                "sampled_at": now - age, "free_bytes": free_gib << 30
            })
            .to_string(),
        )
        .unwrap();
    };
    for (index, expected) in ["unavailable", "unavailable", "unavailable", "stop"]
        .iter()
        .enumerate()
    {
        match index {
            1 => publish(600, 150),
            2 => fs::write(&sample, "{bad reading}").unwrap(),
            3 => publish(0, 39),
            _ => {}
        }
        let before = beats(&server.state);
        assert!(
            server
                .wait_for(Duration::from_secs(5), |s| beats(s) >= before + 3)
                .await
        );
        assert!(
            !claims(&server.state),
            "must not consume an attempt under host pressure"
        );
        let last = server
            .requests()
            .into_iter()
            .rev()
            .find(|r| r.path.ends_with("/heartbeat"))
            .unwrap();
        let body: Value = serde_json::from_str(&last.body).unwrap();
        assert_eq!(body["disk"]["pressure"], *expected);
        assert_eq!(body["disk"]["local_free_bytes"], LOCAL_FREE);
        assert_eq!(body["disk"]["host_required"], true);
        assert!(!last.body.contains("host-space.json"));
    }
    publish(0, 100);
    assert!(server.wait_for(Duration::from_secs(5), claims).await);
    shutdown.cancel(CommandCancelReason::Shutdown);
    assert!(task.await.unwrap().is_ok());
}

#[tokio::test]
async fn disk_guard_renews_a_live_lease_and_waits_for_idle_before_cleanup_and_recovery() {
    struct Hold(Arc<tokio::sync::Notify>);
    impl CommandHandler for Hold {
        fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
            let release = self.0.clone();
            Box::pin(async move {
                if context.command.command_id == id_command(1) {
                    release.notified().await;
                }
                success_result()
            })
        }
    }

    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("disk-live");
    let sample = fixture.root.join("host-space.json");
    let publish = |gib: u64| {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        fs::write(
            &sample,
            json!({"sampled_at": now, "free_bytes": gib << 30}).to_string(),
        )
        .unwrap();
    };
    publish(150);
    let mut env = fixture.env(server.base_url());
    env.insert(
        "ATRIUM_WORKER_HOST_SPACE_FILE".into(),
        sample.to_str().unwrap().into(),
    );
    let config = host_guard_config(&env);
    let release = Arc::new(tokio::sync::Notify::new());
    let runtime = WorkerRuntime::new(config, Arc::new(Hold(release.clone()))).unwrap();
    server.push_command(sample_envelope(id_command(1), id_lease(1), 60_000));
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    let heartbeat = |state: &FakeState, pressure: &str, active: usize, removed: u64| {
        state
            .requests
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|r| r.path.ends_with("/heartbeat"))
            .is_some_and(|r| {
                let value: Value = serde_json::from_str(&r.body).unwrap();
                value["disk"]["pressure"] == pressure
                    && value["disk"]["local_free_bytes"] == LOCAL_FREE
                    && value["disk"]["removed_bytes"] == removed
                    && value["active_leases"].as_array().map_or(0, Vec::len) == active
            })
    };
    let timeout = Duration::from_secs(8);
    assert!(
        server
            .wait_for(timeout, |s| heartbeat(s, "normal", 1, 0))
            .await
    );
    let dir = fixture.tmp_root.join(format!("executor/agent-{RUN_ID}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("work.bin"), "keep").unwrap();
    server.push_command(sample_envelope(id_command(2), id_lease(2), 60_000));
    publish(12);
    assert!(
        server
            .wait_for(timeout, |s| heartbeat(s, "stop", 1, 0))
            .await
    );
    let previous = server.lease_renewals().len();
    assert!(
        server
            .wait_for(timeout, |s| s.lease_renewals.lock().unwrap().len()
                > previous)
            .await
    );
    assert_eq!(fs::read(dir.join("work.bin")).unwrap(), b"keep");
    release.notify_one();
    assert!(
        server
            .wait_for(timeout, |s| heartbeat(s, "stop", 0, 4))
            .await
    );
    assert!(!dir.exists());
    assert_eq!(server.results().len(), 1);
    assert_eq!(server.results()[0].1.status, CommandResultStatus::Succeeded);
    assert_eq!(server.state.commands.lock().unwrap().len(), 1);
    publish(110);
    assert!(
        server
            .wait_for(timeout, |s| s.results.lock().unwrap().len() == 2)
            .await
    );
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
}

#[tokio::test]
async fn disk_guard_can_disable_all_sweeps_without_disabling_admission_checks() {
    let server = FakeWorkerServer::start().await;
    let fixture = RuntimeFixture::new("disk-disabled");
    let mut env = fixture.env(server.base_url());
    env.insert("ATRIUM_WORKER_BUILD_CLEANUP".into(), "0".into());
    let sample = fixture.root.join("host-space.json");
    env.insert(
        "ATRIUM_WORKER_HOST_SPACE_FILE".into(),
        sample.to_str().unwrap().into(),
    );
    let dir = fixture.tmp_root.join("executor/agent-run-orphan");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("output.bin"), "keep").unwrap();
    let config = host_guard_config(&env);
    let runtime =
        WorkerRuntime::new(config, Arc::new(ScriptedHandler::new(success_result()))).unwrap();
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    assert!(
        server
            .wait_for(Duration::from_secs(5), |s| {
                s.requests
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|r| {
                        r.path.ends_with("/heartbeat")
                            && r.body.contains("\"cleanup_enabled\":false")
                    })
                    .count()
                    >= 3
            })
            .await
    );
    assert!(
        !server
            .requests()
            .iter()
            .any(|r| r.path.ends_with("/commands/claim"))
    );
    let last = server
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.path.ends_with("/heartbeat"))
        .unwrap();
    let body: Value = serde_json::from_str(&last.body).unwrap();
    assert_eq!(body["disk"]["pressure"], "unavailable");
    assert_eq!(body["disk"]["local_free_bytes"], LOCAL_FREE);
    assert_eq!(body["disk"]["host_required"], true);
    assert_eq!(fs::read(dir.join("output.bin")).unwrap(), b"keep");
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
}
