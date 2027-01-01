//! Real worker HTTP exchanges against the migrated database; only command execution and
//! the reverse proxy are scripted.
use super::{
    ALL_WORKER_SCOPES, Arc, AtomicUsize, Body, CommandResultPayload, Ordering, QueueService,
    Request, StatusCode, TestApp, Uuid, WorkerRunEventType, create_queued_task, header, json,
    migrated_test_db_or_skip, seed_account, seed_agent_token, seed_project,
};
use atrium_server::orchestrator_completion::OrchestratorCompletionHook;
use atrium_worker::client::{DEFAULT_MAX_HEADER_BYTES, DEFAULT_MAX_RESPONSE_BYTES, WorkerClient};
use atrium_worker::config::{
    CAPACITY_ENV, DATA_DIR_ENV, RUNTIME_ENV, SERVER_URL_ENV, TOKEN_FILE_ENV, TOOLCHAIN_PATH_ENV,
    WorkerConfig,
};
use atrium_worker::runtime::{
    Cancellation, CommandCancelReason, CommandContext, CommandExecutionResult, CommandHandler,
    HandlerFuture, WorkerRuntime,
};
use axum::response::IntoResponse;
use std::time::Duration;

#[path = "lease_delivery/expiry.rs"]
mod expiry;

struct EmitTwoBatches;

impl CommandHandler for EmitTwoBatches {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            context
                .events
                .emit(WorkerRunEventType::RunStarted, json!({}))
                .await;
            for n in 2..=31 {
                context.events.emit_log("info", format!("entry {n}")).await;
            }
            CommandExecutionResult::succeeded(CommandResultPayload::RunTask(
                serde_json::from_value(json!({
                    "summary":"Delivered once",
                    "head_commit":"abcdef1234567890",
                    "changed_files":["src/lib.rs"],
                    "verify":{"command":"verify.sh","exit_code":0,"timed_out":false,
                              "duration_ms":42,"output":"ok","output_truncated":false},
                    "reviewer":{"verdict":"approve","summary":"Approved"}
                }))
                .expect("run result"),
            ))
        })
    }
}

#[derive(Default)]
struct Proxy {
    events: AtomicUsize,
    results: AtomicUsize,
    replay: tokio::sync::Notify,
}

impl Proxy {
    async fn forward(
        &self,
        req: Request<Body>,
        next: axum::middleware::Next,
        pool: &sqlx::PgPool,
    ) -> axum::response::Response {
        let result = req.uri().path().ends_with("/result");
        let counter = if result {
            &self.results
        } else if req.uri().path().ends_with("/events") {
            &self.events
        } else {
            // During the lost result response the proxy also cannot deliver heartbeats.
            // A live heartbeat would legitimately cancel the now-completed command
            // before the runtime could exercise the replay path.
            if req.uri().path().ends_with("/heartbeat") && self.results.load(Ordering::SeqCst) > 0 {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            return next.run(req).await;
        };
        let attempt = counter.fetch_add(1, Ordering::SeqCst);
        // More than eight fast failures fit well within one healthy lease.
        if attempt < 9 {
            let status = [
                StatusCode::NOT_FOUND,
                StatusCode::BAD_GATEWAY,
                StatusCode::SERVICE_UNAVAILABLE,
                StatusCode::GATEWAY_TIMEOUT,
            ][attempt % 4];
            if attempt == 0 {
                return (status, "404 page not found").into_response();
            }
            return (status, [(header::RETRY_AFTER, "0")]).into_response();
        }
        if attempt == 9 {
            // Actual authorization conflict (no SQL mutation can commit).
            // The same worker must resend the batch and the result.
            let mut lock = pool.begin().await.unwrap();
            sqlx::query("SELECT project_id FROM agent_token_projects FOR UPDATE")
                .fetch_one(lock.as_mut())
                .await
                .unwrap();
            let response = next.run(req).await;
            lock.commit().await.unwrap();
            assert_eq!(response.status(), StatusCode::CONFLICT);
            return response;
        }
        let response = next.run(req).await;
        assert_eq!(response.status(), StatusCode::OK);
        if attempt == 10 {
            // The transaction committed but the client never receives the acknowledgement.
            tokio::time::sleep(Duration::from_secs(12)).await;
            return response;
        }
        if result {
            assert_eq!(response.headers()["x-atrium-idempotent-replay"], "true");
            self.replay.notify_one();
        }
        response
    }
}

#[tokio::test]
async fn deploy_gap_and_post_commit_timeouts_preserve_sequence_and_result() {
    let Some(db) = migrated_test_db_or_skip("deploy_gap").await else {
        return;
    };
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(db.pool())
        .await
        .unwrap();
    eprintln!("delivery fixture: PostgreSQL {version}");
    let app = TestApp::with_hook(&db, None, Arc::new(OrchestratorCompletionHook::new()));
    let account = seed_account(&app.pool, "delivery@example.test", "owner").await;
    let project = seed_project(&app.pool, "delivery", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (_, command) = create_queued_task(
        &QueueService::new(app.pool.clone()),
        project,
        account,
        "Delivery",
        "desc",
        0,
    )
    .await;
    let proxy = Arc::new(Proxy::default());
    let faults = proxy.clone();
    let pool = app.pool.clone();
    let router = app
        .router
        .layer(axum::middleware::from_fn(move |req, next| {
            let faults = faults.clone();
            let pool = pool.clone();
            async move { faults.forward(req, next, &pool).await }
        }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });

    let (runtime, root) = configure_worker(&url, &token.token, EmitTwoBatches);
    let shutdown = Cancellation::new();
    let stop = shutdown.clone();
    let worker = tokio::spawn(async move { runtime.run_with_shutdown(stop).await });
    let delivered = tokio::time::timeout(Duration::from_secs(90), proxy.replay.notified()).await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().expect("worker shutdown");
    server.abort();
    std::fs::remove_dir_all(root).unwrap();
    assert_delivery(&app.pool, command).await;
    delivered.expect("result replay acknowledged");
    assert_eq!(proxy.events.load(Ordering::SeqCst), 13);
    assert_eq!(proxy.results.load(Ordering::SeqCst), 12);
    db.cleanup().await.unwrap();
}

fn configure_worker(
    url: &str,
    token: &str,
    handler: impl CommandHandler,
) -> (WorkerRuntime, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("delivery-{}", Uuid::now_v7()));
    std::fs::create_dir(&root).unwrap();
    let file = root.join("test-token");
    let mut options = std::fs::OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(
        &mut options.write(true).create_new(true).open(&file).unwrap(),
        token.as_bytes(),
    )
    .unwrap();
    let config = WorkerConfig::from_lookup(|key| match key {
        SERVER_URL_ENV => Some(url.to_owned()),
        TOKEN_FILE_ENV => Some(file.to_string_lossy().into_owned()),
        DATA_DIR_ENV | TOOLCHAIN_PATH_ENV => Some(root.to_string_lossy().into_owned()),
        RUNTIME_ENV => Some("fake".into()),
        CAPACITY_ENV => Some("1".into()),
        _ => None,
    });
    std::fs::remove_file(file).unwrap();
    let config = config.expect("worker config");
    let client = WorkerClient::new(&config).unwrap().with_limits(
        Duration::from_secs(2),
        Duration::from_secs(8),
        DEFAULT_MAX_HEADER_BYTES,
        DEFAULT_MAX_RESPONSE_BYTES,
    );
    let runtime = WorkerRuntime::with_client(config, client, Arc::new(handler)).unwrap();
    (runtime, root)
}

async fn assert_delivery(pool: &sqlx::PgPool, command: Uuid) {
    let seq: Vec<i64> = sqlx::query_scalar(
        "SELECT worker_seq FROM events WHERE command_id=$1 AND worker_seq IS NOT NULL ORDER BY seq",
    )
    .bind(command)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(seq, (1..=31).collect::<Vec<_>>());
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action='queue.command_completed' AND target_id=$1",
    )
    .bind(command)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(audit, 1);
    let state: (String, String) = sqlx::query_as(
        "SELECT t.status, r.status FROM worker_commands c JOIN tasks t ON t.id=c.task_id \
         JOIN runs r ON r.id=c.run_id WHERE c.id=$1",
    )
    .bind(command)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(state, ("review".into(), "waiting_for_approval".into()));
    let stored: (String, String) = sqlx::query_as(
        "SELECT status, result->'result'->>'summary' FROM worker_commands WHERE id=$1",
    )
    .bind(command)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(stored, ("completed".into(), "Delivered once".into()));
}
