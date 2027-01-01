//! P9-13 remediation chat coverage against real Postgres + HTTP + a fake native provider:
//! seeded redacted context, persisted human/agent messages, reuse/new/close lifecycle, read-only
//! task guarantee, authz/scope gates, honest unavailable state and migration re-apply.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use atrium_server::AppState;
use atrium_server::ai::{
    AI_API_KEY_ENV, AI_BASE_URL_ENV, AI_MODEL_ENV, AI_PROVIDER_ENV, AI_TIMEOUT_MS_ENV,
};
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, ManualClock, PasswordHasher};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::routing::post;
use axum::{Router, serve};
use p7_03_support::{
    TestApp, add_membership, create_pat, login, seed_account, seed_project, send_json,
};
use serde_json::{Value, json};
use sqlx::Row;
use support::db::migrated_test_db_or_skip;
use time::OffsetDateTime;
use tokio::net::TcpListener;
use uuid::Uuid;

fn fixed_time() -> OffsetDateTime {
    atrium_contracts::time::Timestamp::parse("2026-07-15T10:00:00.000Z")
        .map(|ts| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
                .expect("convert timestamp")
        })
        .expect("timestamp")
}

type ProviderRequests = Arc<Mutex<Vec<(Option<String>, Value)>>>;

#[derive(Clone)]
struct FakeProviderState {
    requests: ProviderRequests,
    fail_next: Arc<AtomicBool>,
}

async fn fake_chat(
    State(state): State<FakeProviderState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    state
        .requests
        .lock()
        .expect("requests lock")
        .push((auth, body.clone()));
    let user = body["messages"][1]["content"].as_str().unwrap_or("");
    if user.contains("PROVIDER_FAIL") && state.fail_next.swap(false, Ordering::SeqCst) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "TEST_ProviderBodySecret_999"})),
        );
    }
    (
        StatusCode::OK,
        Json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "Check the pagination test, fix the failing branch and rerun verification."
                }
            }]
        })),
    )
}

async fn spawn_provider() -> (String, ProviderRequests) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let router = Router::new()
        .route("/v1/chat/completions", post(fake_chat))
        .with_state(FakeProviderState {
            requests: Arc::clone(&requests),
            fail_next: Arc::new(AtomicBool::new(true)),
        });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind provider");
    let address = listener.local_addr().expect("provider address");
    tokio::spawn(async move {
        let _ = serve(listener, router).await;
    });
    (format!("http://{address}/v1"), requests)
}

fn app_with_env(db: &support::db::TestDatabase, pairs: &[(&str, &str)]) -> TestApp {
    let pool = db.pool().clone();
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let config =
        ServerConfig::from_lookup(|name| map.get(name).cloned()).expect("valid test server config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    let artifact_root: PathBuf =
        std::env::temp_dir().join(format!("atrium-p913-chat-{}", Uuid::now_v7()));
    let clock = Arc::new(ManualClock::new(fixed_time()));
    let dyn_clock: Arc<dyn Clock> = clock.clone();
    let state =
        AppState::with_auth(pool.clone(), config, auth_config, dyn_clock).with_artifact_store(
            ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
        );
    let router = build_router(state.clone());
    TestApp {
        router,
        state,
        pool,
        artifact_root,
        clock,
    }
}

async fn seed_chat_task(app: &TestApp, project: Uuid) -> (Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, description, kind, status, priority, role_key, \
         acceptance_criteria, retry_guidance, attempts_used, max_attempts, created_at, updated_at) \
         VALUES ($1, $2, 'Fix checkout pagination', 'Repair the broken checkout page token=TEST_TaskSecret_999', \
         'implementation', 'blocked', 3, 'programmer', 'Pagination returns every item once.', \
         'Inspect the failing pagination test.', 2, 3, \
         '2026-07-15T09:00:00Z'::timestamptz, '2026-07-15T09:00:00Z'::timestamptz)",
    )
    .bind(task_id)
    .bind(project)
    .execute(&app.pool)
    .await
    .expect("insert task");
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, verify_command, verify_exit_code, \
         verify_output, branch_name, created_at, updated_at) \
         VALUES ($1, $2, 2, 'failed', 'cargo test', 101, \
         'pagination test failed token=TEST_RunSecret_999', 'fix/checkout-pagination', \
         '2026-07-15T09:10:00Z'::timestamptz, '2026-07-15T09:11:00Z'::timestamptz)",
    )
    .bind(run_id)
    .bind(task_id)
    .execute(&app.pool)
    .await
    .expect("insert run");
    let event_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO events (event_id, type, project_id, task_id, run_id, actor_type, actor_id, payload) \
         VALUES ($1, 'run.failed', $2, $3, $4, 'system', 'test', \
         '{\"note\":\"verify failed token=TEST_EventSecret_999\"}'::jsonb)",
    )
    .bind(event_id)
    .bind(project)
    .bind(task_id)
    .bind(run_id)
    .execute(&app.pool)
    .await
    .expect("insert event");
    (task_id, run_id)
}

#[tokio::test]
async fn fresh_context_projects_verification_and_preserves_saved_evidence() {
    let Some(db) = migrated_test_db_or_skip("p913_chat_verify").await else {
        return;
    };
    let app = app_with_env(&db, &[(DATABASE_URL_ENV, db.url())]);
    let email = "p913-verify@example.test";
    let owner = seed_account(&app.pool, email, "owner").await;
    let project = seed_project(&app.pool, "p913-verify", "Verify", owner).await;
    let session = login(&app, email).await;
    let (task, run) = seed_chat_task(&app, project).await;
    let base = format!("/api/v1/projects/{project}/tasks/{task}/remediation-chat");
    let open = async |new: bool| {
        let response = send_json(
            &app,
            Method::POST,
            &base,
            session.mutation_headers(),
            Some(&json!({"new": new})),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body
    };
    let legacy = open(false).await;
    let original = legacy["messages"][0]["content"].as_str().unwrap();
    assert!(original.contains("Verify output: pagination test failed"));
    assert!(!original.contains("Verify duration"));
    assert!(!original.contains("Verify timed out"));
    assert!(!original.contains("Verify output truncated"));

    sqlx::query(
        "UPDATE runs SET verify_exit_code=0, verify_output='reviewer diagnostic',
        failure_class='review_rejection', failure_reason='review_rejected' WHERE id=$1",
    )
    .bind(run)
    .execute(&app.pool)
    .await
    .unwrap();
    let receipt = json!({"result":{"summary":"private agent notes","verify":{
        "output":format!("verified token=TEST_ReceiptSecret_999 {}end-marker", "ě".repeat(950)),
        "timed_out":true, "duration_ms":1234, "output_truncated":false
    }}});
    sqlx::query(
        "INSERT INTO worker_commands
        (id,project_id,task_id,run_id,kind,status,idempotency_key,result)
        VALUES ($1,$2,$3,$4,'run_task','completed','chat-verify',$5)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(&receipt)
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(open(false).await, legacy);
    let fresh = open(true).await;
    let context = fresh["messages"][0]["content"].as_str().unwrap();
    assert!(!context.contains("reviewer diagnostic"));
    assert!(!context.contains("private agent notes"));
    assert!(!context.contains("TEST_ReceiptSecret"));
    assert!(!context.contains("end-marker"));
    assert!(context.contains("Verify exit code: 0 (timed out; did not pass)"));
    assert!(context.contains("Verify duration: 1234 ms"));
    assert!(context.contains("Verify output truncated: true"));
    let output = context
        .lines()
        .find_map(|s| s.strip_prefix("Verify output: "))
        .unwrap();
    assert!(output.starts_with("verified "));
    assert!(output.contains("[REDACTED]"));
    assert_eq!(output.chars().count(), 900);
    let saved: (String, String, Value) = sqlx::query_as(
        "SELECT m.content,r.verify_output,w.result FROM remediation_chat_messages m
         JOIN remediation_chats c ON c.id=m.chat_id JOIN runs r ON r.id=c.run_id
         JOIN worker_commands w ON w.run_id=r.id WHERE c.id=$1 AND m.kind='context'",
    )
    .bind(Uuid::parse_str(fresh["id"].as_str().unwrap()).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        saved,
        (
            context.to_owned(),
            "reviewer diagnostic".to_owned(),
            receipt
        )
    );

    sqlx::query("UPDATE worker_commands SET result=$2 WHERE run_id=$1")
        .bind(run)
        .bind(json!({"duration_ms":44,"timed_out":false,"output_truncated":false}))
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE runs SET verify_output='legacy output' WHERE id=$1")
        .bind(run)
        .execute(&app.pool)
        .await
        .unwrap();
    let flat = open(true).await;
    let text = flat["messages"][0]["content"].as_str().unwrap();
    assert!(text.contains("Verify duration: 44 ms"));
    assert!(text.contains("Verify timed out: false"));
    assert!(text.contains("Verify output truncated: false"));
    assert!(text.contains("Verify output: legacy output"));
    sqlx::query(
        "UPDATE runs SET verify_command=NULL, verify_exit_code=NULL,
        verify_output='checkout diagnostic', failure_class='infrastructure',
        failure_reason='worktree_failed' WHERE id=$1",
    )
    .bind(run)
    .execute(&app.pool)
    .await
    .unwrap();
    let failed = open(true).await;
    let text = failed["messages"][0]["content"].as_str().unwrap();
    assert!(!text.contains("checkout diagnostic"));
    assert!(!text.lines().any(|line| line.starts_with("Verify ")));
    let old = send_json(
        &app,
        Method::GET,
        &format!("{base}/{}", fresh["id"].as_str().unwrap()),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(old.body["messages"][0]["content"], context);
}

#[tokio::test]
async fn remediation_chat_seed_send_close_new_authz_and_read_only_task() {
    let Some(db) = migrated_test_db_or_skip("p913_remediation_chat").await else {
        return;
    };
    // Re-applying the guarded migration preserves rows and succeeds.
    sqlx::raw_sql(include_str!("../migrations/0039_remediation_chat.sql"))
        .execute(db.pool())
        .await
        .expect("re-apply migration 0039");

    let (base_url, requests) = spawn_provider().await;
    let app = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (AI_PROVIDER_ENV, "openai_compatible"),
            (AI_BASE_URL_ENV, &base_url),
            (AI_MODEL_ENV, "test-model"),
            (AI_API_KEY_ENV, "TEST_ChatProviderKey_123"),
            (AI_TIMEOUT_MS_ENV, "2000"),
        ],
    );
    let owner = seed_account(&app.pool, "p913-chat-owner@example.test", "owner").await;
    let manager = seed_account(&app.pool, "p913-chat-manager@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p913-chat-viewer@example.test", "member").await;
    let outsider = seed_account(&app.pool, "p913-chat-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "p913-chat", "P913 Chat Project", owner).await;
    let other_project = seed_project(&app.pool, "p913-chat-other", "P913 Other", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, other_project, outsider, "manager", owner).await;
    let manager_session = login(&app, "p913-chat-manager@example.test").await;
    let viewer_session = login(&app, "p913-chat-viewer@example.test").await;
    let outsider_session = login(&app, "p913-chat-outsider@example.test").await;
    let (task_id, run_id) = seed_chat_task(&app, project).await;
    let task_before = sqlx::query(
        "SELECT status, attempts_used, retry_guidance, revision FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .expect("task before");
    let base = format!("/api/v1/projects/{project}/tasks/{task_id}/remediation-chat");
    let (read_token, _) = create_pat(
        &app.pool,
        manager,
        &[project],
        &["task:read"],
        true,
        "p913-chat-read",
    )
    .await;
    let read_headers = {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::AUTHORIZATION,
            format!("Bearer {read_token}").parse().expect("bearer"),
        );
        headers
    };

    // Open: seeds one context message; second open reuses the same active conversation.
    let opened = send_json(
        &app,
        Method::POST,
        &base,
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
    let chat_id = opened.body["id"].as_str().expect("chat id").to_owned();
    assert_eq!(opened.body["status"], "active");
    assert_eq!(opened.body["task_id"], task_id.to_string());
    assert_eq!(opened.body["run_id"], run_id.to_string());
    let messages = opened.body["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["author"], "system");
    assert_eq!(messages[0]["kind"], "context");
    let context = messages[0]["content"].as_str().expect("context");
    assert!(context.contains("Fix checkout pagination"));
    assert!(context.contains("Acceptance criteria: Pagination returns every item once."));
    assert!(context.contains("Retry guidance: Inspect the failing pagination test."));
    assert!(context.contains("Latest run: attempt 2 status failed"));
    assert!(context.contains("Verify exit code: 101"));
    assert!(context.contains("run.failed"));
    assert!(context.contains("Read-only notice"));
    assert!(context.contains("[REDACTED]"));
    assert!(!context.contains("TEST_TaskSecret_999"));
    assert!(!context.contains("TEST_RunSecret_999"));
    assert!(!context.contains("TEST_EventSecret_999"));
    let reopened = send_json(
        &app,
        Method::POST,
        &base,
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(reopened.status, StatusCode::OK, "{}", reopened.text);
    assert_eq!(reopened.body["id"], chat_id);
    assert_eq!(reopened.body["messages"].as_array().unwrap().len(), 1);

    // Send: human message is redacted/persisted, provider answer persisted, task untouched.
    let sent = send_json(
        &app,
        Method::POST,
        &format!("{base}/{chat_id}/messages"),
        manager_session.mutation_headers(),
        Some(&json!({"message": "Why does pagination fail? token=TEST_ChatSecret_123"})),
    )
    .await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.text);
    assert_eq!(sent.body["status"], "active");
    let messages = sent.body["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["author"], "human");
    assert_eq!(messages[1]["kind"], "message");
    let human_content = messages[1]["content"].as_str().unwrap();
    assert!(human_content.contains("[REDACTED]"));
    assert!(!human_content.contains("TEST_ChatSecret_123"));
    assert_eq!(messages[2]["author"], "agent");
    assert_eq!(messages[2]["kind"], "message");
    assert_eq!(
        messages[2]["content"],
        "Check the pagination test, fix the failing branch and rerun verification."
    );
    {
        let requests = requests.lock().expect("requests lock");
        let (auth, body) = requests.last().expect("provider request");
        assert_eq!(auth.as_deref(), Some("Bearer TEST_ChatProviderKey_123"));
        assert_eq!(body["model"], "test-model");
        let system = body["messages"][0]["content"].as_str().unwrap();
        let user = body["messages"][1]["content"].as_str().unwrap();
        assert!(system.contains("read-only remediation assistant"));
        assert!(user.contains("Fix checkout pagination"));
        assert!(user.contains("[REDACTED]"));
        assert!(!user.contains("TEST_ChatSecret_123"));
        assert!(!user.contains("TEST_TaskSecret_999"));
        assert!(!user.contains("TEST_ProviderBodySecret_999"));
    }
    let task_after = sqlx::query(
        "SELECT status, attempts_used, retry_guidance, revision FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_one(&app.pool)
    .await
    .expect("task after");
    assert_eq!(
        task_before.get::<String, _>("status"),
        task_after.get::<String, _>("status")
    );
    assert_eq!(
        task_before.get::<i32, _>("attempts_used"),
        task_after.get::<i32, _>("attempts_used")
    );
    assert_eq!(
        task_before.get::<Option<String>, _>("retry_guidance"),
        task_after.get::<Option<String>, _>("retry_guidance")
    );
    assert_eq!(
        task_before.get::<i64, _>("revision"),
        task_after.get::<i64, _>("revision")
    );

    // PAT read scope can read; viewer can read the conversation but cannot mutate it.
    let pat_get = send_json(
        &app,
        Method::GET,
        &format!("{base}/{chat_id}"),
        read_headers.clone(),
        None,
    )
    .await;
    assert_eq!(pat_get.status, StatusCode::OK, "{}", pat_get.text);
    assert_eq!(pat_get.body["id"], chat_id);
    let pat_send = send_json(
        &app,
        Method::POST,
        &format!("{base}/{chat_id}/messages"),
        read_headers,
        Some(&json!({"message": "not allowed"})),
    )
    .await;
    pat_send.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let viewer_get = send_json(
        &app,
        Method::GET,
        &format!("{base}/{chat_id}"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(viewer_get.status, StatusCode::OK, "{}", viewer_get.text);
    let viewer_open = send_json(
        &app,
        Method::POST,
        &base,
        viewer_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    viewer_open.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let outsider_open = send_json(
        &app,
        Method::POST,
        &base,
        outsider_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    outsider_open.assert_error(StatusCode::NOT_FOUND, "not_found");
    let hidden_get = send_json(
        &app,
        Method::GET,
        &format!("{base}/{chat_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    hidden_get.assert_error(StatusCode::NOT_FOUND, "not_found");
    let wrong_task = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{other_project}/tasks/{task_id}/remediation-chat/{chat_id}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    wrong_task.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Close preserves history and blocks sends; new closes old and creates a fresh context chat.
    let closed = send_json(
        &app,
        Method::POST,
        &format!("{base}/{chat_id}/close"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(closed.status, StatusCode::OK, "{}", closed.text);
    assert_eq!(closed.body["status"], "closed");
    assert!(closed.body["closed_at"].is_string());
    assert_eq!(closed.body["messages"].as_array().unwrap().len(), 4);
    let closed_send = send_json(
        &app,
        Method::POST,
        &format!("{base}/{chat_id}/messages"),
        manager_session.mutation_headers(),
        Some(&json!({"message": "after close"})),
    )
    .await;
    closed_send.assert_error(StatusCode::CONFLICT, "conflict");
    let fresh = send_json(
        &app,
        Method::POST,
        &base,
        manager_session.mutation_headers(),
        Some(&json!({"new": true})),
    )
    .await;
    assert_eq!(fresh.status, StatusCode::OK, "{}", fresh.text);
    assert_ne!(fresh.body["id"], chat_id);
    assert_eq!(fresh.body["status"], "active");
    assert_eq!(fresh.body["messages"].as_array().unwrap().len(), 1);
    assert_eq!(fresh.body["messages"][0]["kind"], "context");

    // Chat accepts project-wide task scopes. The route policy excludes team
    // PATs even when the task itself is on the allowlist.
    let (token, token_id) = create_pat(
        &app.pool,
        manager,
        &[project],
        &["task:read", "task:write"],
        false,
        "chat-team",
    )
    .await;
    let mut scoped = HeaderMap::new();
    scoped.insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    let visible = send_json(
        &app,
        Method::POST,
        &base,
        scoped.clone(),
        Some(&json!({"new":true})),
    )
    .await;
    assert_eq!(visible.status, StatusCode::OK, "{}", visible.text);
    let path = format!("{base}/{}", visible.body["id"].as_str().unwrap());
    sqlx::query(
        "INSERT INTO personal_access_token_teams(token_id,team_id)
        SELECT $1,team_id FROM tasks WHERE id=$2",
    )
    .bind(token_id)
    .bind(task_id)
    .execute(&app.pool)
    .await
    .unwrap();
    for (method, url, body) in [
        (Method::GET, path.clone(), None),
        (Method::POST, base.clone(), Some(json!({}))),
        (Method::POST, base.clone(), Some(json!({"new":true}))),
        (
            Method::POST,
            format!("{path}/messages"),
            Some(json!({"message":"hidden"})),
        ),
        (Method::POST, format!("{path}/close"), None),
    ] {
        send_json(&app, method, &url, scoped.clone(), body.as_ref())
            .await
            .assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    let unchanged = send_json(
        &app,
        Method::GET,
        &path,
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(unchanged.body, visible.body);
}

#[tokio::test]
async fn remediation_chat_provider_failure_and_disabled_state_are_honest() {
    let Some(db) = migrated_test_db_or_skip("p913_remediation_chat_unavailable").await else {
        return;
    };
    let (base_url, _requests) = spawn_provider().await;
    let app = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (AI_PROVIDER_ENV, "openai_compatible"),
            (AI_BASE_URL_ENV, &base_url),
            (AI_MODEL_ENV, "test-model"),
            (AI_API_KEY_ENV, "TEST_ChatProviderKey_456"),
            (AI_TIMEOUT_MS_ENV, "2000"),
        ],
    );
    let owner = seed_account(&app.pool, "p913-chat2-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p913-chat2", "P913 Chat Two", owner).await;
    let session = login(&app, "p913-chat2-owner@example.test").await;
    let (task_id, _) = seed_chat_task(&app, project).await;
    let base = format!("/api/v1/projects/{project}/tasks/{task_id}/remediation-chat");
    let opened = send_json(
        &app,
        Method::POST,
        &base,
        session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
    let chat_id = opened.body["id"].as_str().unwrap().to_owned();

    let failed = send_json(
        &app,
        Method::POST,
        &format!("{base}/{chat_id}/messages"),
        session.mutation_headers(),
        Some(&json!({"message": "PROVIDER_FAIL please answer"})),
    )
    .await;
    failed.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    assert!(!failed.text.contains("TEST_ProviderBodySecret_999"));
    assert!(!failed.text.contains("TEST_ChatProviderKey_456"));
    let view = send_json(
        &app,
        Method::GET,
        &format!("{base}/{chat_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(view.status, StatusCode::OK, "{}", view.text);
    assert_eq!(view.body["status"], "unavailable");
    let messages = view.body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["author"], "human");
    assert_eq!(messages[2]["author"], "system");
    assert_eq!(messages[2]["kind"], "notice");
    assert!(
        messages[2]["content"]
            .as_str()
            .unwrap()
            .contains("AI provider returned an error.")
    );
    assert!(!view.text.contains("TEST_ProviderBodySecret_999"));

    // Retry with a working prompt transitions unavailable -> active and appends the answer.
    let retried = send_json(
        &app,
        Method::POST,
        &format!("{base}/{chat_id}/messages"),
        session.mutation_headers(),
        Some(&json!({"message": "Try again without the keyword"})),
    )
    .await;
    assert_eq!(retried.status, StatusCode::OK, "{}", retried.text);
    assert_eq!(retried.body["status"], "active");
    assert_eq!(retried.body["messages"].as_array().unwrap().len(), 5);

    // Disabled provider (default config) keeps history and records an honest unavailable state.
    let disabled_app = app_with_env(&db, &[(DATABASE_URL_ENV, db.url())]);
    let disabled_session = login(&disabled_app, "p913-chat2-owner@example.test").await;
    let disabled_base = format!("/api/v1/projects/{project}/tasks/{task_id}/remediation-chat");
    let disabled_open = send_json(
        &disabled_app,
        Method::POST,
        &disabled_base,
        disabled_session.mutation_headers(),
        Some(&json!({"new": true})),
    )
    .await;
    assert_eq!(
        disabled_open.status,
        StatusCode::OK,
        "{}",
        disabled_open.text
    );
    let disabled_chat_id = disabled_open.body["id"].as_str().unwrap().to_owned();
    let disabled_send = send_json(
        &disabled_app,
        Method::POST,
        &format!("{disabled_base}/{disabled_chat_id}/messages"),
        disabled_session.mutation_headers(),
        Some(&json!({"message": "Can you help?"})),
    )
    .await;
    disabled_send.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
    let disabled_view = send_json(
        &disabled_app,
        Method::GET,
        &format!("{disabled_base}/{disabled_chat_id}"),
        disabled_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        disabled_view.status,
        StatusCode::OK,
        "{}",
        disabled_view.text
    );
    assert_eq!(disabled_view.body["status"], "unavailable");
    let disabled_messages = disabled_view.body["messages"].as_array().unwrap();
    assert_eq!(disabled_messages.len(), 3);
    assert!(
        disabled_messages[2]["content"]
            .as_str()
            .unwrap()
            .contains("AI provider is not configured.")
    );
    // The old closed conversation was closed by `new: true` and keeps its history.
    let old_chat = send_json(
        &disabled_app,
        Method::GET,
        &format!("{base}/{chat_id}"),
        disabled_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(old_chat.body["status"], "closed");
}
