//! A legacy claim, a live worker, and an unavailable command renewal route.
use super::*;
use atrium_contracts::time::Timestamp;
use atrium_server::queue::QueueConfig;
use axum::body::to_bytes;
use axum::middleware::Next;
use axum::response::Response;
use serde_json::Value;
use time::{Duration as Span, OffsetDateTime};
use tokio::sync::{Notify, mpsc};

#[path = "expiry/active.rs"]
mod active;

const TTL_MS: i64 = 4000;

struct AwaitLoss(mpsc::UnboundedSender<(Option<CommandCancelReason>, OffsetDateTime)>);

impl CommandHandler for AwaitLoss {
    fn handle(&self, context: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async move {
            context.cancellation.cancelled().await;
            self.0
                .send((context.cancellation.reason(), OffsetDateTime::now_utc()))
                .unwrap();
            let mut result = CommandExecutionResult::cancelled(None);
            result.usage = Some(
                serde_json::from_value(json!({
                    "input_tokens":40,"output_tokens":10,"cost_micros":25
                }))
                .unwrap(),
            );
            result
        })
    }
}

struct Outage {
    pool: sqlx::PgPool,
    command: Uuid,
    allow_one: bool,
    renewals: AtomicUsize,
    results: AtomicUsize,
    recovered: Notify,
    delivered: Notify,
}

async fn body_json(body: Body) -> Value {
    serde_json::from_slice(&to_bytes(body, DEFAULT_MAX_RESPONSE_BYTES).await.unwrap()).unwrap()
}

impl Outage {
    async fn forward(&self, req: Request<Body>, next: Next) -> Response {
        let path = req.uri().path();
        if path.contains("/leases/") {
            let n = self.renewals.fetch_add(1, Ordering::SeqCst);
            if self.allow_one && n == 0 {
                // Production renewal honors the worker's requested extension.
                return next.run(req).await;
            }
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        if path.ends_with("/result") {
            self.results.fetch_add(1, Ordering::SeqCst);
            // Hold the real worker POST until the short-TTL queue has swept the lease.
            // The HTTP handlers themselves use the production 120s configuration.
            self.recovered.notified().await;
            let (parts, body) = req.into_parts();
            let bytes = to_bytes(body, DEFAULT_MAX_RESPONSE_BYTES).await.unwrap();
            let payload: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(payload["status"], "cancelled");
            assert_eq!(payload["error"]["code"], "lease_lost");
            assert_eq!(payload["usage"]["cost_micros"], 25);
            let deliver = async |next: Next| {
                let response = next
                    .run(Request::from_parts(
                        parts.clone(),
                        Body::from(bytes.clone()),
                    ))
                    .await;
                assert_eq!(response.status(), StatusCode::CONFLICT);
                let (head, body) = response.into_parts();
                let data = to_bytes(body, DEFAULT_MAX_RESPONSE_BYTES).await.unwrap();
                let error: Value = serde_json::from_slice(&data).unwrap();
                assert_eq!(error["error"]["code"], "lease_lost");
                let spend: (i64, i64) = sqlx::query_as(
                    "SELECT count(*), coalesce(sum(cost_micros),0)::bigint FROM spend_ledger",
                )
                .fetch_one(&self.pool)
                .await
                .unwrap();
                assert_eq!(spend, (1, 25));
                Response::from_parts(head, Body::from(data))
            };
            drop(deliver(next.clone()).await);
            let replay = deliver(next).await;
            self.delivered.notify_one();
            return replay;
        }
        let claim = path.ends_with("/commands/claim");
        if !claim && !path.ends_with("/register") && !path.ends_with("/worker/heartbeat") {
            return next.run(req).await;
        }
        if claim && self.results.load(Ordering::SeqCst) != 0 {
            return StatusCode::NO_CONTENT.into_response();
        }
        let response = next.run(req).await;
        if response.status() != StatusCode::OK {
            return response;
        }
        let mut body = body_json(response.into_body()).await;
        if claim {
            // Model a pre-cap writer. The migration trigger preserves the claim clock.
            let expiry: OffsetDateTime = sqlx::query_scalar(
                "UPDATE worker_commands SET lease_expires_at=claimed_at+interval '90 minutes'
                 WHERE id=$1 RETURNING lease_expires_at",
            )
            .bind(self.command)
            .fetch_one(&self.pool)
            .await
            .unwrap();
            let ms = i64::try_from(expiry.unix_timestamp_nanos() / 1_000_000).unwrap();
            body["command"]["expires_at"] = json!(Timestamp::from_unix_millis(ms).unwrap());
        } else {
            // A heartbeat racing the deadline can carry a remote cancellation.
            // Lose that response so only the local timer can stop the handler.
            if body["cancel_requested"]
                .as_array()
                .is_some_and(|ids| !ids.is_empty())
            {
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
            body["lease_ttl_ms"] = json!(TTL_MS);
            body["heartbeat_interval_ms"] = json!(500);
        }
        axum::Json(body).into_response()
    }
}

#[tokio::test]
async fn periodic_outage_from_claim() {
    outage(false).await;
}

#[tokio::test]
async fn periodic_outage_after_renewal() {
    outage(true).await;
}

async fn outage(allow_one: bool) {
    let db = crate::support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::with_hook(&db, None, Arc::new(OrchestratorCompletionHook::new()));
    let account = seed_account(&app.pool, "expiry@example.test", "owner").await;
    let project = seed_project(&app.pool, "expiry", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let ttl = Span::milliseconds(TTL_MS);
    let queue = QueueService::with_config(
        app.pool.clone(),
        QueueConfig {
            lease_ttl: ttl,
            ..Default::default()
        },
    );
    let (task, command) = create_queued_task(&queue, project, account, "Outage", "desc", 0).await;
    let proxy = Arc::new(Outage {
        pool: app.pool.clone(),
        command,
        allow_one,
        renewals: AtomicUsize::new(0),
        results: AtomicUsize::new(0),
        recovered: Notify::new(),
        delivered: Notify::new(),
    });
    let faults = proxy.clone();
    let router = app
        .router
        .layer(axum::middleware::from_fn(move |req, next| {
            let faults = faults.clone();
            async move { faults.forward(req, next).await }
        }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (runtime, root) = configure_worker(&url, &token.token, AwaitLoss(tx));
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    let cancellation = tokio::time::timeout(Duration::from_secs(15), rx.recv()).await;
    let attempts = proxy.renewals.load(Ordering::SeqCst);
    assert!(attempts > usize::from(allow_one), "no periodic 503");
    let (claimed, renewed, stored, heartbeat): (
        OffsetDateTime,
        OffsetDateTime,
        OffsetDateTime,
        OffsetDateTime,
    ) = sqlx::query_as(
        "SELECT c.claimed_at,c.lease_renewed_at,c.lease_expires_at,w.last_heartbeat_at
            FROM worker_commands c JOIN workers w ON w.id=c.worker_id
            WHERE c.id=$1 AND c.status='running' AND c.result IS NULL",
    )
    .bind(command)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(heartbeat > renewed);
    assert_eq!(renewed > claimed, allow_one);
    let (reason, stopped) = cancellation.unwrap_or_else(|_| {
        panic!("no local cancellation after {attempts} periodic attempts, first success={allow_one}")
    }).expect("handler stopped without reporting cancellation");
    assert_eq!(reason, Some(CommandCancelReason::LeaseLost));
    let deadline = renewed + ttl;
    assert_eq!(
        stored,
        if allow_one {
            deadline
        } else {
            claimed + Span::minutes(90)
        }
    );
    // Wire timestamps truncate to milliseconds.
    assert!(stopped + Span::MILLISECOND >= deadline);
    assert_eq!(
        queue
            .recover_expired(deadline - Span::MILLISECOND)
            .await
            .unwrap()
            .recovered_commands
            .len(),
        0
    );
    let report = queue.recover_expired(deadline).await.unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    assert_eq!(report.recovered_commands[0].command_id, command);
    let replacement = report.recovered_commands[0].new_command_id.unwrap();
    proxy.recovered.notify_one();
    tokio::time::timeout(Duration::from_secs(10), proxy.delivered.notified())
        .await
        .expect("late usage replay");
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    server.abort();
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(proxy.results.load(Ordering::SeqCst), 1);
    assert_eq!(
        queue
            .recover_expired(OffsetDateTime::now_utc())
            .await
            .unwrap()
            .recovered_commands
            .len(),
        0
    );
    let state: Value = sqlx::query_scalar(
        "SELECT jsonb_build_array(t.status,t.attempts_used,t.infra_attempts,r.failure_class,r.failure_reason,
            (SELECT count(*) FROM worker_commands WHERE task_id=t.id),
            (SELECT status FROM worker_commands WHERE id=$3),
            (SELECT count(*) FROM review_decisions WHERE task_id=t.id),
            (SELECT count(*) FROM audit_events WHERE action='queue.command_completed' AND target_id=c.id))
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN runs r ON r.id=c.run_id
         WHERE t.id=$1 AND c.id=$2"
    ).bind(task).bind(command).bind(replacement).fetch_one(&app.pool).await.unwrap();
    let failure = if allow_one {
        "lease_expired"
    } else {
        "lease_lost"
    };
    assert_eq!(
        state,
        json!(["ready", 0, 1, "infrastructure", failure, 2, "queued", 0, 0])
    );
    db.cleanup().await.unwrap();
}
