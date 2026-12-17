//! Shared helpers for P3-07 MCP real-Postgres/HTTP integration tests.

#![allow(
    dead_code,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names
)]

use atrium_contracts::common::CursorPage;
use atrium_contracts::scopes::Scope;
use atrium_contracts::time::Timestamp;
use atrium_core::knowledge::{
    CitationKind as CoreCitationKind, KnowledgeCitation as CoreCitation, KnowledgeDocumentDraft,
    KnowledgeScope as CoreScope,
};
use atrium_server::knowledge::{
    DecisionContext, KnowledgeRequestMeta, KnowledgeService, ProposalContext, WriteOutcome,
};
use atrium_server::tokens::{NewAgentToken, NewPat, TokenKind, TokenRepository, generate_token};
use axum::http::{HeaderMap, HeaderValue, Method, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::types::Json;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::p207::{
    TestApp, TestResponse, add_membership, bearer_headers, create_pat, seed_account, seed_project,
    send_json,
};
use crate::support::db::{TestDatabase, migrated_test_db_or_skip};

/// Mirrors the server's per-token `tools/call` requests/minute rate limit.
pub const MCP_TOOL_RATE_LIMIT_MAX: usize = 60;

pub const ALL_SCOPES: &[&str] = &[
    "project:read",
    "project:write",
    "task:read",
    "task:write",
    "run:read",
    "run:write",
    "run:cancel",
    "artifact:read",
    "artifact:write",
    "knowledge:read",
    "knowledge:propose",
    "capture:read",
    "capture:write",
    "ops:read",
    "ops:admin",
    "token:manage",
    "audit:read",
];

pub struct Fixture {
    pub db: TestDatabase,
    pub app: TestApp,
    pub owner: Uuid,
    pub admin: Uuid,
    pub manager: Uuid,
    pub member: Uuid,
    pub viewer: Uuid,
    pub tester: Uuid,
    pub outsider: Uuid,
    pub project: Uuid,
    pub other_project: Uuid,
    pub archived_project: Uuid,
}

pub async fn fixture(test_name: &str) -> Option<Fixture> {
    let db = migrated_test_db_or_skip(test_name).await?;
    let app = TestApp::new(&db, 1024 * 1024);
    let pool = db.pool();
    let owner = seed_account(pool, "owner-p307@example.test", "owner").await;
    let admin = seed_account(pool, "admin-p307@example.test", "admin").await;
    let manager = seed_account(pool, "manager-p307@example.test", "member").await;
    let member = seed_account(pool, "member-p307@example.test", "member").await;
    let viewer = seed_account(pool, "viewer-p307@example.test", "member").await;
    let tester = seed_account(pool, "tester-p307@example.test", "member").await;
    let outsider = seed_account(pool, "outsider-p307@example.test", "member").await;
    let other_manager = seed_account(pool, "other-manager-p307@example.test", "member").await;
    let project = seed_project(pool, "p307-mcp", manager).await;
    add_membership(pool, project, manager, "manager", manager).await;
    add_membership(pool, project, member, "member", manager).await;
    add_membership(pool, project, viewer, "viewer", manager).await;
    add_membership(pool, project, tester, "tester", manager).await;
    let other_project = seed_project(pool, "p307-mcp-other", other_manager).await;
    add_membership(pool, other_project, other_manager, "manager", other_manager).await;
    let archived_project = seed_project(pool, "p307-mcp-archived", owner).await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(pool)
        .await
        .expect("archive project");
    Some(Fixture {
        db,
        app,
        owner,
        admin,
        manager,
        member,
        viewer,
        tester,
        outsider,
        project,
        other_project,
        archived_project,
    })
}

pub async fn create_pat_ext(
    pool: &PgPool,
    account_id: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    read_only: bool,
    expires_at: Option<OffsetDateTime>,
    name: &str,
) -> (Uuid, String) {
    let generated = generate_token(TokenKind::Pat).expect("generate PAT");
    let id = Uuid::now_v7();
    let new_pat = NewPat {
        id,
        account_id,
        name: name.to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        read_only,
        expires_at,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_pat(&new_pat)
        .await
        .expect("create PAT");
    (id, generated.token)
}

pub async fn create_agent_token(pool: &PgPool, created_by: Uuid, project: Uuid) -> String {
    let generated = generate_token(TokenKind::Agent).expect("agent token");
    let record = NewAgentToken {
        id: Uuid::now_v7(),
        name: "P3-07 MCP agent token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: vec![Scope::parse("worker:claim").expect("scope")],
        expires_at: None,
        project_ids: vec![project],
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&record)
        .await
        .expect("create agent token");
    generated.token
}

pub fn mcp_headers(token: &str) -> HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    headers.insert(
        header::ACCEPT,
        HeaderValue::from_static("application/json, text/event-stream"),
    );
    headers
}

pub fn rpc(id: i64, method: &str, params: Value) -> Value {
    let mut body = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
    });
    if !params.is_null() {
        body["params"] = params;
    }
    body
}

pub async fn mcp_post(app: &TestApp, headers: HeaderMap, body: &Value) -> TestResponse {
    send_json(app, Method::POST, "/mcp", headers, Some(body)).await
}

pub async fn initialize(app: &TestApp, token: &str) -> TestResponse {
    mcp_post(
        app,
        mcp_headers(token),
        &rpc(
            1,
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "p307-test", "version": "1.0"}
            }),
        ),
    )
    .await
}

pub async fn call_tool(
    app: &TestApp,
    token: &str,
    id: i64,
    tool: &str,
    arguments: Value,
) -> TestResponse {
    mcp_post(
        app,
        mcp_headers(token),
        &rpc(
            id,
            "tools/call",
            json!({"name": tool, "arguments": arguments}),
        ),
    )
    .await
}

pub fn assert_tool_ok(response: &TestResponse) -> Value {
    assert_eq!(
        response.status,
        axum::http::StatusCode::OK,
        "tool call failed: {}",
        response.text
    );
    assert!(
        response.body["error"].is_null(),
        "unexpected JSON-RPC error: {}",
        response.text
    );
    assert_eq!(
        response.body["result"]["isError"],
        json!(false),
        "tool returned isError: {}",
        response.text
    );
    assert_eq!(
        response.body["result"]["structuredContent"]["content_trust"],
        json!("untrusted_data")
    );
    assert!(
        response.body["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|text| text.contains("untrusted_data"))
    );
    response.body["result"]["structuredContent"]["data"].clone()
}

pub fn assert_tool_error(response: &TestResponse, code: &str) -> Value {
    assert_eq!(
        response.status,
        axum::http::StatusCode::OK,
        "tool error should be MCP content: {}",
        response.text
    );
    assert_eq!(
        response.body["result"]["isError"],
        json!(true),
        "expected isError: {}",
        response.text
    );
    let error = response.body["result"]["structuredContent"]["error"].clone();
    assert_eq!(error["code"], json!(code), "{}", response.text);
    assert!(error["message"].as_str().is_some_and(|m| !m.is_empty()));
    assert!(error["request_id"].as_str().is_some());
    let header_request_id = response.header("x-request-id").expect("x-request-id");
    assert_eq!(error["request_id"], json!(header_request_id));
    assert!(error["retryable"].is_boolean());
    let text = response.body["result"]["content"][0]["text"]
        .as_str()
        .expect("error content text");
    let parsed: Value = serde_json::from_str(text).expect("error content JSON");
    assert_eq!(parsed["error"]["code"], json!(code));
    error
}

pub fn assert_http_error(response: &TestResponse, status: axum::http::StatusCode, code: &str) {
    response.assert_error(status, code);
    let header_request_id = response.header("x-request-id").expect("x-request-id");
    assert_eq!(response.body["error"]["request_id"], header_request_id);
}

pub async fn audit_count(pool: &PgPool, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = $1")
        .bind(action)
        .fetch_one(pool)
        .await
        .expect("audit count")
}

pub async fn audit_project_count(pool: &PgPool, project: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = $2")
        .bind(project)
        .bind(action)
        .fetch_one(pool)
        .await
        .expect("audit project count")
}

pub async fn event_count(pool: &PgPool, project: Uuid, event_type: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1 AND type = $2")
        .bind(project)
        .bind(event_type)
        .fetch_one(pool)
        .await
        .expect("event count")
}

pub async fn seed_task(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    status: &str,
    parent_id: Option<Uuid>,
    kind: &str,
    priority: i32,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, parent_id, title, description, kind, status, priority) \
         VALUES ($1, $2, $3, $4, 'Seeded task description', $5, $6, $7)",
    )
    .bind(id)
    .bind(project)
    .bind(parent_id)
    .bind(title)
    .bind(kind)
    .bind(status)
    .bind(priority)
    .execute(pool)
    .await
    .expect("seed task");
    id
}

pub async fn seed_run(
    pool: &PgPool,
    project: Uuid,
    task_id: Uuid,
    status: &str,
    verify_output: Option<&str>,
    failure: Option<(&str, &str)>,
    tokens_in: i64,
    tokens_out: i64,
    cost_usd: f64,
) -> Uuid {
    let id = Uuid::now_v7();
    let attempt: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(attempt_number), 0)::int + 1 FROM runs WHERE task_id = $1",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("next attempt");
    let (failure_class, failure_reason) = match failure {
        Some((class, reason)) => (Some(class), Some(reason)),
        None => (None, None),
    };
    sqlx::query(
        "INSERT INTO runs ( \
            id, task_id, attempt_number, status, failure_class, failure_reason, branch_name, \
            base_branch, verify_command, verify_exit_code, verify_output, tokens_in, tokens_out, \
            cost_usd, started_at, finished_at, created_at, updated_at \
         ) VALUES ( \
            $1, $2, $3, $4, $5, $6, 'task/p307', 'dev', 'cargo test', 0, $7, $8, $9, $10, \
            now(), now(), now(), now() \
         )",
    )
    .bind(id)
    .bind(task_id)
    .bind(attempt)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(verify_output)
    .bind(tokens_in)
    .bind(tokens_out)
    .bind(cost_usd)
    .execute(pool)
    .await
    .expect("seed run");
    let _ = project;
    id
}

pub async fn seed_worker_result(
    pool: &PgPool,
    project: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    result: Value,
) {
    let id = Uuid::now_v7();
    let key = format!("seed-result-{id}");
    sqlx::query(
        "INSERT INTO worker_commands ( \
            id, project_id, task_id, run_id, kind, status, idempotency_key, payload, result, \
            priority, attempt, started_at, finished_at, created_at, updated_at \
         ) VALUES ( \
            $1, $2, $3, $4, 'run_task', 'completed', $5, '{}'::jsonb, $6, 0, 1, now(), now(), \
            now(), now() \
         )",
    )
    .bind(id)
    .bind(project)
    .bind(task_id)
    .bind(run_id)
    .bind(key)
    .bind(Json(result))
    .execute(pool)
    .await
    .expect("seed worker result");
}

pub async fn seed_artifact(
    pool: &PgPool,
    project: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    filename: &str,
    mime: &str,
    kind: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    let sha = format!("sha256:{}", "a".repeat(64));
    let storage_key = format!("sha256/aa/aa/{}", "a".repeat(64));
    sqlx::query(
        "INSERT INTO artifacts ( \
            id, project_id, task_id, run_id, filename, mime, size_bytes, sha256, storage_key, kind \
         ) VALUES ($1, $2, $3, $4, $5, $6, 1234, $7, $8, $9)",
    )
    .bind(id)
    .bind(project)
    .bind(task_id)
    .bind(run_id)
    .bind(filename)
    .bind(mime)
    .bind(sha)
    .bind(storage_key)
    .bind(kind)
    .execute(pool)
    .await
    .expect("seed artifact");
    id
}

pub async fn seed_review_decision(
    pool: &PgPool,
    task_id: Uuid,
    run_id: Uuid,
    source: &str,
    verdict: &str,
    feedback: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO review_decisions ( \
            id, run_id, task_id, source, verdict, feedback, feedback_signature, findings, \
            policy_snapshot \
         ) VALUES ($1, $2, $3, $4, $5, $6, 'sig-p307', $7, '{}'::jsonb)",
    )
    .bind(id)
    .bind(run_id)
    .bind(task_id)
    .bind(source)
    .bind(verdict)
    .bind(feedback)
    .bind(Json(json!([{
        "file": "src/lib.rs",
        "line": 12,
        "severity": "major",
        "message": "Fix the failure"
    }])))
    .execute(pool)
    .await
    .expect("seed review decision");
    id
}

pub async fn seed_knowledge(
    pool: &PgPool,
    project: Uuid,
    account_id: Uuid,
    title: &str,
    body: &str,
    active: bool,
    stable_key: Option<&str>,
) -> Uuid {
    let service = KnowledgeService::new(pool.clone());
    let now = OffsetDateTime::now_utc();
    let draft = KnowledgeDocumentDraft {
        stable_key: stable_key.map(str::to_owned),
        scope: CoreScope::Project,
        role_key: None,
        title: title.to_owned(),
        summary: Some("Seeded summary".to_owned()),
        body: body.to_owned(),
        citations: vec![CoreCitation {
            kind: CoreCitationKind::Project,
            reference: project.to_string(),
            label: Some("Project".to_owned()),
        }],
    };
    let outcome = service
        .propose(
            &ProposalContext {
                project_id: project,
                account_id,
                token_id: None,
                now,
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            },
            &draft,
        )
        .await
        .expect("seed knowledge propose");
    let view = match outcome {
        WriteOutcome::Applied(view) => view,
        WriteOutcome::Replayed { body, .. } => {
            serde_json::from_value::<atrium_contracts::knowledge::KnowledgeDocumentView>(body)
                .expect("replayed knowledge view")
        }
    };
    let id = view.id.as_uuid();
    if active {
        service
            .approve(&DecisionContext {
                project_id: project,
                document_id: id,
                account_id,
                now: now + Duration::seconds(1),
                expected_revision: Some(view.revision),
                if_match: None,
                note: None,
                idempotency: None,
                request_meta: KnowledgeRequestMeta::default(),
            })
            .await
            .expect("seed knowledge approve");
    }
    id
}

pub fn capture_fixture_json() -> Value {
    serde_json::from_str(include_str!(
        "../../../atrium-contracts/tests/fixtures/capture_screenshot.json"
    ))
    .expect("capture fixture JSON")
}

pub fn capture_propose_args(project: Uuid, task_id: Option<Uuid>, idempotency_key: &str) -> Value {
    let fixture = capture_fixture_json();
    let mut value = json!({
        "project_id": project.to_string(),
        "capture_id": fixture["id"],
        "idempotency_key": idempotency_key,
        "schema_version": fixture["schema_version"],
        "kind": fixture["kind"],
        "source": fixture["source"],
        "url": fixture["url"],
        "page_title": fixture["page_title"],
        "viewport": fixture["viewport"],
        "media": fixture["media"],
        "annotations": fixture["annotations"],
        "trace_artifact_id": fixture["trace_artifact_id"],
        "summary": fixture["summary"],
    });
    if let Some(task_id) = task_id {
        value["task_id"] = json!(task_id.to_string());
    }
    value
}

pub fn task_create_args(project: Uuid, idempotency_key: &str) -> Value {
    json!({
        "project_id": project.to_string(),
        "idempotency_key": idempotency_key,
        "title": "MCP-created Backlog task",
        "description": "Created through the MCP tool",
        "kind": "implementation",
        "priority": 7,
        "acceptance_criteria": "Unit tests pass",
        "retry_guidance": "Check logs first"
    })
}

pub fn knowledge_propose_args(project: Uuid, idempotency_key: &str) -> Value {
    json!({
        "project_id": project.to_string(),
        "idempotency_key": idempotency_key,
        "title": "MCP knowledge proposal",
        "summary": "Proposed through MCP",
        "body": "Run the focused test suite before committing changes.",
        "scope": "project",
        "citations": [{
            "kind": "project",
            "reference": project.to_string(),
            "label": "Project"
        }]
    })
}

pub fn wire_ts(value: OffsetDateTime) -> Timestamp {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000).expect("millis");
    Timestamp::from_unix_millis(millis).expect("timestamp")
}

pub async fn set_archived(pool: &PgPool, project: Uuid) {
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive project");
}

pub async fn project_task_count(pool: &PgPool, project: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM tasks WHERE project_id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("task count")
}

pub async fn capture_proposal_count(pool: &PgPool, project: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM mcp_capture_proposals WHERE project_id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("capture count")
}

pub async fn row_exists(pool: &PgPool, table: &str, id: Uuid) -> bool {
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = $1)");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("row exists")
}

pub fn bearer_with_idempotency(token: &str, key: &str) -> HeaderMap {
    let mut headers = mcp_headers(token);
    headers.insert(
        atrium_contracts::HEADER_IDEMPOTENCY_KEY,
        HeaderValue::from_str(key).expect("idempotency header"),
    );
    headers
}

pub fn paged<T>(items: Vec<T>, next_cursor: Option<String>) -> CursorPage<T> {
    CursorPage::new(items, next_cursor)
}

pub async fn seed_membership(pool: &PgPool, project: Uuid, account: Uuid, role: &str, by: Uuid) {
    add_membership(pool, project, account, role, by).await;
}

pub async fn simple_pat(pool: &PgPool, account: Uuid, project: Uuid, name: &str) -> String {
    create_pat(pool, account, &[project], ALL_SCOPES, false, name).await
}

pub async fn select_capture_status(pool: &PgPool, id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT status FROM mcp_capture_proposals WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .expect("capture status")
}

pub async fn capture_payload_text(pool: &PgPool, project: Uuid) -> String {
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT capture::text FROM mcp_capture_proposals WHERE project_id = $1")
            .bind(project)
            .fetch_all(pool)
            .await
            .expect("capture payload text");
    rows.join(" ")
}

pub async fn seed_project_for_outsider(pool: &PgPool, slug: &str, created_by: Uuid) -> Uuid {
    seed_project(pool, slug, created_by).await
}

pub async fn read_agent_denied_audit(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'agent_token.route_denied'",
    )
    .fetch_one(pool)
    .await
    .expect("agent denied audit")
}

pub async fn session_last_seen(pool: &PgPool, account_id: Uuid) -> Option<OffsetDateTime> {
    sqlx::query_scalar(
        "SELECT last_seen_at FROM sessions WHERE account_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .expect("session last seen")
}

pub fn capture_annotation_args(project: Uuid, idempotency_key: &str) -> Value {
    let mut value = capture_propose_args(project, None, idempotency_key);
    value["annotations"] = json!([{
        "id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e32",
        "type": "rectangle",
        "x": 0.1,
        "y": 0.2,
        "width": 0.3,
        "height": 0.4,
        "style": {"color": "#14B8A6", "stroke_width": 0.003, "opacity": 1.0},
        "note": "Move the button up"
    }]);
    value
}

pub fn read_mcp_text(response: &TestResponse) -> Value {
    let text = response.body["result"]["structuredContent"]["data"]["content"]
        .as_str()
        .or_else(|| response.body["result"]["content"][0]["text"].as_str())
        .unwrap_or("{}");
    serde_json::from_str(text).unwrap_or(Value::Null)
}
