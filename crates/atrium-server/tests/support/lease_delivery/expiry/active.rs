//! The server committed a renewal, but the worker never saw its acknowledgement.
use super::*;
use atrium_contracts::{domain::ProtocolFailureClass, worker::CommandError};
use axum::http::{HeaderValue, Method};

#[path = "../../../p2_07_support/mod.rs"]
mod api;

struct FailedVerify;

impl CommandHandler for FailedVerify {
    fn handle(&self, _: CommandContext) -> HandlerFuture<'_> {
        Box::pin(async {
            let mut result = CommandExecutionResult::failed(CommandError::new(
                "verify_failed",
                ProtocolFailureClass::Task,
                false,
                "Assertion failed.",
            ));
            result.result = Some(CommandResultPayload::RunTask(serde_json::from_value(json!({
                "verify":{"command":"verify.sh","exit_code":1,"timed_out":false,
                          "duration_ms":42,"output":"Assertion failed.","output_truncated":false},
                "failure":{"reason":"verify_failed","classification":"task","message":"Assertion failed."}
            })).unwrap()));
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

struct LostAck {
    pool: sqlx::PgPool,
    command: Uuid,
    legacy: bool,
    renewals: AtomicUsize,
    results: AtomicUsize,
    original: std::sync::Mutex<Option<Value>>,
    replayed: Notify,
}

impl LostAck {
    async fn forward(&self, req: Request<Body>, next: Next) -> Response {
        let path = req.uri().path();
        if path.ends_with("/register") {
            let response = next.run(req).await;
            assert_eq!(response.status(), StatusCode::OK);
            let mut body = body_json(response.into_body()).await;
            body["lease_ttl_ms"] = json!(TTL_MS);
            return axum::Json(body).into_response();
        }
        if path.contains("/leases/") {
            if self.renewals.fetch_add(1, Ordering::SeqCst) == 0 {
                let response = next.run(req).await;
                assert_eq!(response.status(), StatusCode::OK);
            }
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        if path.ends_with("/commands/claim") && self.results.load(Ordering::SeqCst) > 0 {
            return StatusCode::NO_CONTENT.into_response();
        }
        if !path.ends_with("/result") {
            return next.run(req).await;
        }
        let (mut parts, body) = req.into_parts();
        let mut payload = body_json(body).await;
        if self.results.fetch_add(1, Ordering::SeqCst) == 0 {
            assert_eq!(payload["status"], "failed");
            assert_eq!(payload["result"]["failure"]["reason"], "verify_failed");
            *self.original.lock().unwrap() = Some(payload["result"].take());
            // Retry after the original TTL but inside the unacknowledged extension.
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(json!({
                    "error":{"code":"dependency_unavailable","retryable":true,
                             "details":{"retry_after_ms":TTL_MS + 250}}
                })),
            )
                .into_response();
        }
        assert_eq!(payload["status"], "cancelled");
        assert_eq!(payload["error"]["code"], "lease_lost");
        if self.legacy {
            // Older clients changed only status and error on the second POST.
            payload["result"] = self.original.lock().unwrap().take().unwrap();
        }
        let live: bool = sqlx::query_scalar(
            "SELECT status='running' AND result IS NULL AND lease_renewed_at > claimed_at
                AND claimed_at + interval '1 millisecond' * $2::bigint <= clock_timestamp()
                AND lease_expires_at > clock_timestamp()
             FROM worker_commands WHERE id=$1",
        )
        .bind(self.command)
        .bind(TTL_MS)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        assert!(live, "retry must reach an active, renewed server lease");
        parts.headers.remove(header::CONTENT_LENGTH);
        let bytes = serde_json::to_vec(&payload).unwrap();
        let request = || Request::from_parts(parts.clone(), Body::from(bytes.clone()));
        let first = next.clone().run(request()).await;
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(body_json(first.into_body()).await["status"], "cancelled");
        let replay = next.run(request()).await;
        assert_eq!(replay.status(), StatusCode::OK);
        assert_eq!(replay.headers()["x-atrium-idempotent-replay"], "true");
        self.replayed.notify_one();
        replay
    }
}

#[tokio::test]
async fn lost_renewal_ack_downgrades_verify_failure_on_result_retry() {
    active_retry(false).await;
}

#[tokio::test]
async fn cancelled_legacy_retry_overrides_stale_verify_failure_on_active_lease() {
    active_retry(true).await;
}

async fn active_retry(legacy: bool) {
    let db = crate::support::db::TestDatabase::create_migrated()
        .await
        .expect("PostgreSQL");
    let app = TestApp::with_hook(&db, None, Arc::new(OrchestratorCompletionHook::new()));
    let account = seed_account(&app.pool, "renewed@example.test", "owner").await;
    let project = seed_project(&app.pool, "renewed", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (task, command) = create_queued_task(
        &QueueService::new(app.pool.clone()),
        project,
        account,
        "Renewed",
        "desc",
        0,
    )
    .await;
    let proxy = Arc::new(LostAck {
        pool: app.pool.clone(),
        command,
        legacy,
        renewals: AtomicUsize::new(0),
        results: AtomicUsize::new(0),
        original: std::sync::Mutex::new(None),
        replayed: Notify::new(),
    });
    let faults = proxy.clone();
    let router = app
        .router
        .clone()
        .layer(axum::middleware::from_fn(move |req, next| {
            let faults = faults.clone();
            async move { faults.forward(req, next).await }
        }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    let (runtime, root) = configure_worker(&url, &token.token, FailedVerify);
    let shutdown = Cancellation::new();
    let worker = tokio::spawn(runtime.run_with_shutdown(shutdown.clone()));
    let replayed = tokio::time::timeout(Duration::from_secs(12), proxy.replayed.notified()).await;
    shutdown.cancel(CommandCancelReason::Shutdown);
    worker.await.unwrap().unwrap();
    server.abort();
    std::fs::remove_dir_all(root).unwrap();
    replayed.expect("cancelled retry and replay");
    assert_eq!(proxy.results.load(Ordering::SeqCst), 2);
    let state: Value = sqlx::query_scalar(
        "SELECT jsonb_build_array(c.status,c.result #>> '{error,code}',r.status,
            (SELECT jsonb_build_array(payload->>'failure_class',payload->>'failure_reason')
             FROM events WHERE run_id=r.id AND type='run.event'
               AND payload->>'event_type'='run.infrastructure_failure'),
            r.failure_class,r.failure_reason,r.verify_output,
            (SELECT jsonb_build_array(payload->>'status',payload #>> '{error,code}',
                payload ? 'failure',payload ? 'failure_reason',payload #>> '{verify,output}')
             FROM events WHERE run_id=r.id AND type='run.event'
               AND payload->>'event_type'='run.evidence_recorded'),
            COALESCE(c.result #>> '{result,failure,reason}' = 'verify_failed',false),
            t.status,t.attempts_used,t.infra_attempts,
            (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued'),
            (SELECT count(*) FROM review_decisions WHERE task_id=t.id),
            (SELECT count(*) FROM audit_events WHERE action='queue.command_completed' AND target_id=c.id),
            (SELECT jsonb_agg(jsonb_build_array(source,cost_micros,tokens_in,tokens_out,cost_known,tokens_known))
             FROM spend_ledger))
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN runs r ON r.id=c.run_id
         WHERE t.id=$1 AND c.id=$2"
    ).bind(task).bind(command).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        state,
        json!([
            "cancelled",
            "lease_lost",
            "cancelled",
            ["infrastructure", "lease_lost"],
            null,
            null,
            "Assertion failed.",
            ["cancelled", "lease_lost", false, false, "Assertion failed."],
            legacy,
            "ready",
            0,
            1,
            1,
            0,
            1,
            [["run_usage", 25, 40, 10, true, true]]
        ])
    );
    let run: Uuid = sqlx::query_scalar("SELECT run_id FROM worker_commands WHERE id=$1")
        .bind(command)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_lease_loss_detail(&app, account, project, run).await;
    db.cleanup().await.unwrap();
}

async fn assert_lease_loss_detail(app: &TestApp, account: Uuid, project: Uuid, run: Uuid) {
    let token = api::create_pat(
        &app.pool,
        account,
        &[project],
        &["project:read", "run:read"],
        true,
        "lease-detail",
    )
    .await;
    let mut headers = api::bearer_headers(&token);
    let http = crate::send_json(
        app,
        Method::GET,
        &format!("/api/v1/runs/{run}"),
        headers.clone(),
        None,
    )
    .await;
    assert_eq!(http.status, StatusCode::OK, "{}", http.text);
    assert_eq!(http.body["run"]["status"], "cancelled");
    headers.insert(
        header::ACCEPT,
        HeaderValue::from_static("application/json, text/event-stream"),
    );
    let mcp = crate::send_json(
        app,
        Method::POST,
        "/mcp",
        headers,
        Some(&json!({
            "jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"atrium_run_evidence_get","arguments":{"run_id":run}}
        })),
    )
    .await;
    assert_eq!(mcp.status, StatusCode::OK, "{}", mcp.text);
    assert_eq!(mcp.body["result"]["isError"], false, "{}", mcp.text);
    for evidence in [
        &http.body["evidence"],
        &mcp.body["result"]["structuredContent"]["data"],
    ] {
        assert_eq!(evidence["verify"]["output"], "Assertion failed.");
        assert_eq!(evidence["verify"]["exit_code"], 1);
        assert_eq!(
            evidence["failure"],
            json!({
                "class":"infrastructure","reason":"lease_lost",
                "message":"Command was cancelled because the lease was lost.",
                "provider_auth_required":false,"merge_reconciliation_required":false
            })
        );
    }
}
