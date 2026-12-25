//! P9-07 audit request creation controls: migration idempotency, scoped audit request/task
//! creation, idempotency/auth/validation, list/MCP parity and automatic remediation creation
//! on audit report completion (real Postgres + HTTP).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::needless_pass_by_value
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use atrium_contracts::audit_tasks::{
    AuditFinding, AuditFindingSeverity, AuditReportPayload, AuditScope,
};
use atrium_contracts::common::TokenUsage;
use atrium_contracts::worker::{AgentRunStats, RunTaskResult};
use atrium_server::audit_tasks::AuditReportCompletionHook;
use atrium_server::queue::{
    ClaimContext, CommandCompletionStatus, CommandKind, CompleteCommandRequest, QueueService,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_pat, dt, login, seed_account, seed_project,
    seed_worker, send, send_json,
};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const SECRET_NOTE: &str = "token atr_pat_TEST_p907_request_focus_secret_0123456789";

fn with_idempotency(mut headers: HeaderMap, key: &str) -> HeaderMap {
    headers.insert(
        HeaderName::from_static("idempotency-key"),
        HeaderValue::from_str(key).expect("idempotency header"),
    );
    headers
}

fn mcp_call(name: &str, arguments: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": name, "arguments": arguments}
    })
}

async fn call_mcp(app: &TestApp, token: &str, name: &str, arguments: Value) -> Value {
    let response = send_json(
        app,
        Method::POST,
        "/mcp",
        bearer_headers(token),
        Some(&mcp_call(name, arguments)),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["result"].clone()
}

fn sample_finding(key: &str, severity: AuditFindingSeverity) -> AuditFinding {
    AuditFinding {
        finding_key: key.to_owned(),
        severity,
        title: Some(format!("Finding {key}")),
        description: format!("Description for {key}."),
        evidence_refs: vec!["src/lib.rs:10".to_owned()],
        recommended_remediation: format!("Remediate {key}."),
    }
}

fn audit_result(task_id: Uuid, report: AuditReportPayload) -> RunTaskResult {
    RunTaskResult {
        branch_name: Some(format!("atrium/task-{task_id}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("base111".to_owned()),
        commits: Vec::new(),
        changed_files: Vec::new(),
        diff_stat: None,
        diff_summary: None,
        verify: None,
        agent: Some(AgentRunStats {
            session_id: Some("audit-request-session".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(120),
            usage: TokenUsage {
                input_tokens: 100,
                output_tokens: 50,
                cost_micros: 100_000,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: None,
        failure: None,
        dirty_tree: false,
        summary: Some("Audit completed.".to_owned()),
        audit_report: Some(report),
        artifacts: Vec::new(),
        orchestrator_plan: None,
    }
}

async fn create_audit_request_http(
    app: &TestApp,
    session: &p7_03_support::Session,
    project: Uuid,
    body: &Value,
) -> p7_03_support::TestResponse {
    send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        session.mutation_headers(),
        Some(body),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn create_and_complete_audit(
    app: &TestApp,
    pool: &PgPool,
    service: &QueueService,
    session: &p7_03_support::Session,
    project: Uuid,
    worker: Uuid,
    now: OffsetDateTime,
    request_body: Value,
    report: AuditReportPayload,
    step: i64,
) -> (Uuid, Uuid, Uuid) {
    let created = create_audit_request_http(app, session, project, &request_body).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let request_id = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let task_id = Uuid::parse_str(created.body["task_id"].as_str().unwrap()).unwrap();
    let claim_time = now + time::Duration::seconds(step * 10 + 1);
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project],
            supported_kinds: vec![CommandKind::RunTask],
            available_slots: 1,
            now: claim_time,
        })
        .await
        .expect("claim audit task")
        .expect("audit task claimable");
    assert_eq!(claimed.command.task_id, Some(task_id));
    let result_value = serde_json::to_value(audit_result(task_id, report)).expect("result json");
    service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: worker,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(result_value),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: Some(claim_time),
                finished_at: Some(claim_time + time::Duration::seconds(1)),
                now: claim_time + time::Duration::seconds(1),
            },
            &AuditReportCompletionHook::new(),
        )
        .await
        .expect("complete audit run");
    let task_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_one(pool)
        .await
        .expect("audit task status");
    assert_eq!(task_status, "done");
    let report_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM audit_reports WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_one(pool)
    .await
    .expect("audit report id");
    (request_id, task_id, report_id)
}

#[tokio::test]
async fn audit_request_creation_controls_auth_idempotency_list_and_mcp_parity() {
    let Some(db) = migrated_test_db_or_skip("p907_audit_request_controls").await else {
        return;
    };
    let now = dt("2026-12-18T12:00:00.000Z");
    let app = TestApp::new(&db, now);
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0038_audit_requests.sql"))
        .execute(pool)
        .await
        .expect("reapply 0038 migration idempotently");

    let owner = seed_account(pool, "p907-req-owner@example.test", "owner").await;
    let member = seed_account(pool, "p907-req-member@example.test", "member").await;
    let viewer = seed_account(pool, "p907-req-viewer@example.test", "member").await;
    let project = seed_project(pool, "p907-requests", "P907 Audit Requests", owner).await;
    add_membership(pool, project, member, "manager", owner).await;
    add_membership(pool, project, viewer, "viewer", owner).await;
    let owner_session = login(&app, "p907-req-owner@example.test").await;
    let viewer_session = login(&app, "p907-req-viewer@example.test").await;

    // Creation stores controls, creates one queued orchestrator audit task, budget cap and audit.
    let body = json!({
        "scope": "docs",
        "mode": "auto_create",
        "auto_threshold": "medium",
        "auto_max_tasks": 3,
        "budget_micros": 5_000_000,
        "focus_note": "Focus on authentication and runbook accuracy."
    });
    let created = create_audit_request_http(&app, &owner_session, project, &body).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let request_id = created.body["id"].as_str().expect("request id").to_owned();
    let task_id = created.body["task_id"]
        .as_str()
        .expect("task id")
        .to_owned();
    assert_eq!(created.body["project_id"], project.to_string());
    assert_eq!(created.body["scope"], "docs");
    assert_eq!(created.body["mode"], "auto_create");
    assert_eq!(created.body["auto_threshold"], "medium");
    assert_eq!(created.body["auto_max_tasks"], 3);
    assert_eq!(created.body["budget_micros"], 5_000_000);
    assert_eq!(
        created.body["focus_note"],
        "Focus on authentication and runbook accuracy."
    );
    assert_eq!(created.body["task_status"], "ready");
    assert_eq!(created.body["auto_created_count"], 0);
    assert_eq!(created.body["created_by"], owner.to_string());
    let task_uuid = Uuid::parse_str(&task_id).unwrap();
    let task_row = sqlx::query(
        "SELECT kind, status, role_key, title, description, acceptance_criteria \
         FROM tasks WHERE id = $1",
    )
    .bind(task_uuid)
    .fetch_one(pool)
    .await
    .expect("audit task row");
    assert_eq!(task_row.get::<String, _>("kind"), "audit");
    assert_eq!(task_row.get::<String, _>("status"), "ready");
    assert_eq!(
        task_row.get::<Option<String>, _>("role_key").as_deref(),
        Some("orchestrator")
    );
    assert_eq!(
        task_row.get::<String, _>("title"),
        "Audit: Docs — P907 Audit Requests"
    );
    let description: String = task_row.get("description");
    assert!(description.contains("Audit scope: Docs"));
    assert!(description.contains("documentation, runbooks"));
    assert!(description.contains("Focus on authentication and runbook accuracy."));
    assert!(!description.contains("token atr_pat"));

    let command_row =
        sqlx::query("SELECT kind, status, payload FROM worker_commands WHERE task_id = $1")
            .bind(task_uuid)
            .fetch_one(pool)
            .await
            .expect("queued audit command");
    assert_eq!(command_row.get::<String, _>("kind"), "run_task");
    assert_eq!(command_row.get::<String, _>("status"), "queued");
    let payload: Value = command_row.get("payload");
    assert_eq!(payload["audit_request_id"], request_id);

    let budget_row = sqlx::query(
        "SELECT scope, limit_micros, limit_tokens FROM budget_limits WHERE task_id = $1",
    )
    .bind(task_uuid)
    .fetch_one(pool)
    .await
    .expect("task budget limit");
    assert_eq!(budget_row.get::<String, _>("scope"), "task");
    assert_eq!(
        budget_row.get::<Option<i64>, _>("limit_micros"),
        Some(5_000_000)
    );
    assert_eq!(budget_row.get::<Option<i64>, _>("limit_tokens"), None);

    let event_payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'audit.request_created' AND project_id = $1 \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit request event");
    assert_eq!(event_payload["request_id"], request_id);
    assert_eq!(event_payload["task_id"], task_id);
    assert_eq!(event_payload["scope"], "docs");
    assert_eq!(event_payload["mode"], "auto_create");
    assert_eq!(event_payload["auto_threshold"], "medium");
    assert_eq!(event_payload["auto_max_tasks"], 3);
    assert_eq!(event_payload["budget_micros"], 5_000_000);
    assert_eq!(event_payload["focus_note_present"], true);
    let audit_metadata: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE action = 'audit.request_created' \
         AND target_id = $1",
    )
    .bind(Uuid::parse_str(&request_id).unwrap())
    .fetch_one(pool)
    .await
    .expect("audit request audit row");
    assert_eq!(audit_metadata["scope"], "docs");
    assert_eq!(audit_metadata["auto_max_tasks"], 3);

    // List exposes the request with live task status and null report linkage.
    let listed = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/audit-requests"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    assert_eq!(listed.body["items"][0]["id"], request_id);
    assert_eq!(listed.body["items"][0]["task_status"], "ready");
    assert!(listed.body["items"][0].get("report_id").is_none());
    assert_eq!(listed.body["has_more"], false);

    // Idempotent replay returns the same request without creating a second task.
    let replay = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        with_idempotency(owner_session.mutation_headers(), "p907-req-create-1"),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::CREATED, "{}", replay.text);
    let replay_id = replay.body["id"].as_str().unwrap().to_owned();
    let replay_again = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        with_idempotency(owner_session.mutation_headers(), "p907-req-create-2"),
        Some(&body),
    )
    .await;
    assert_eq!(replay_again.status, StatusCode::CREATED);
    let replay_same = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        with_idempotency(owner_session.mutation_headers(), "p907-req-create-2"),
        Some(&body),
    )
    .await;
    assert_eq!(replay_same.status, StatusCode::OK, "{}", replay_same.text);
    assert_eq!(
        replay_same.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(replay_same.body["id"], replay_again.body["id"]);
    let conflict = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        with_idempotency(owner_session.mutation_headers(), "p907-req-create-2"),
        Some(&json!({"scope": "all"})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let request_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_requests WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("request count");
    assert_eq!(
        request_count, 3,
        "each fresh idempotency key created one request"
    );
    assert_ne!(replay_id, request_id);

    // Validation: max-auto bounds, budget bounds and focus note secret/control rejection.
    let bad_max = create_audit_request_http(
        &app,
        &owner_session,
        project,
        &json!({"auto_max_tasks": 21}),
    )
    .await;
    bad_max.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_max.body["error"]["details"]["issues"][0]["path"],
        "/auto_max_tasks"
    );
    let bad_budget = create_audit_request_http(
        &app,
        &owner_session,
        project,
        &json!({"budget_micros": 1_000_000_000_001u64}),
    )
    .await;
    bad_budget.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let secret_note = create_audit_request_http(
        &app,
        &owner_session,
        project,
        &json!({"focus_note": format!("Please check {SECRET_NOTE}")}),
    )
    .await;
    secret_note.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        secret_note.body["error"]["details"]["issues"][0]["path"],
        "/focus_note"
    );
    assert_eq!(
        secret_note.body["error"]["details"]["issues"][0]["code"],
        "secret_detected"
    );
    let control_note = create_audit_request_http(
        &app,
        &owner_session,
        project,
        &json!({"focus_note": "bad\u{0007}note"}),
    )
    .await;
    control_note.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Auth matrix: viewer/read-only/read PAT denied; project-scoped write PAT allowed; other
    // project PAT is hidden as 404.
    let viewer_denied = create_audit_request_http(&app, &viewer_session, project, &json!({})).await;
    viewer_denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let (read_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["task:read"],
        false,
        "p907-req-read",
    )
    .await;
    let (write_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["task:read", "task:write"],
        false,
        "p907-req-write",
    )
    .await;
    let (readonly_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["task:write"],
        true,
        "p907-req-readonly",
    )
    .await;
    let other_project = seed_project(pool, "p907-req-other", "P907 Other Request", owner).await;
    let (other_pat, _) = create_pat(
        pool,
        member,
        &[other_project],
        &["task:write"],
        false,
        "p907-req-other-pat",
    )
    .await;
    let read_scope_denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        bearer_headers(&read_pat),
        Some(&json!({})),
    )
    .await;
    read_scope_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let read_only_denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        bearer_headers(&readonly_pat),
        Some(&json!({})),
    )
    .await;
    read_only_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let other_denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        bearer_headers(&other_pat),
        Some(&json!({})),
    )
    .await;
    other_denied.assert_error(StatusCode::NOT_FOUND, "not_found");
    let write_allowed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        bearer_headers(&write_pat),
        Some(&json!({"scope": "code", "focus_note": "PAT created audit"})),
    )
    .await;
    assert_eq!(
        write_allowed.status,
        StatusCode::CREATED,
        "{}",
        write_allowed.text
    );
    let unauth = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/audit-requests"),
        HeaderMap::new(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(unauth.status, StatusCode::UNAUTHORIZED);

    // Orchestrator shortage blocks audit request creation with a conflict.
    let no_orch = seed_project(pool, "p907-req-no-orch", "No Orchestrator", owner).await;
    let protected = sqlx::query(
        "UPDATE agent_instances SET status = 'disabled' \
         WHERE project_id = $1 AND role_key = 'orchestrator'",
    )
    .bind(no_orch)
    .execute(pool)
    .await
    .expect_err("the system-managed orchestrator cannot be disabled");
    assert_eq!(
        protected
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .as_deref(),
        Some("23514")
    );
    // A legacy project without a bootstrap roster exercises the missing-agent guard.
    support::db::clear_bootstrap_roster(pool, no_orch).await;
    let missing_orch = create_audit_request_http(&app, &owner_session, no_orch, &json!({})).await;
    missing_orch.assert_error(StatusCode::CONFLICT, "conflict");
    assert!(
        missing_orch.body["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("Orchestrator")
    );

    // Archived project rejects creation; archive after checking list isolation.
    let archive = seed_project(pool, "p907-req-archive", "Archived Request", owner).await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = $2 WHERE id = $1")
        .bind(archive)
        .bind(now)
        .execute(pool)
        .await
        .expect("archive");
    let archived = create_audit_request_http(&app, &owner_session, archive, &json!({})).await;
    archived.assert_error(StatusCode::CONFLICT, "conflict");

    // MCP parity: create with controls + idempotency, list reads, validation rejects secrets.
    let created_mcp = call_mcp(
        &app,
        &write_pat,
        "atrium_audit_request_create",
        json!({
            "project_id": project,
            "scope": "all",
            "mode": "auto_create",
            "auto_threshold": "critical",
            "auto_max_tasks": 5,
            "budget_micros": 2_500_000,
            "focus_note": "MCP focused audit",
            "idempotency_key": "p907-mcp-request-1"
        }),
    )
    .await;
    assert_eq!(created_mcp["isError"], false, "{created_mcp}");
    let mcp_view = &created_mcp["structuredContent"]["data"];
    assert_eq!(mcp_view["scope"], "all");
    assert_eq!(mcp_view["mode"], "auto_create");
    assert_eq!(mcp_view["auto_threshold"], "critical");
    assert_eq!(mcp_view["auto_max_tasks"], 5);
    assert_eq!(mcp_view["budget_micros"], 2_500_000);
    assert_eq!(mcp_view["focus_note"], "MCP focused audit");
    let mcp_replay = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&write_pat),
        Some(&mcp_call(
            "atrium_audit_request_create",
            json!({
                "project_id": project,
                "scope": "all",
                "mode": "auto_create",
                "auto_threshold": "critical",
                "auto_max_tasks": 5,
                "budget_micros": 2_500_000,
                "focus_note": "MCP focused audit",
                "idempotency_key": "p907-mcp-request-1"
            }),
        )),
    )
    .await;
    assert_eq!(mcp_replay.status, StatusCode::OK);
    assert_eq!(
        mcp_replay.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        mcp_replay.body["result"]["structuredContent"]["data"]["id"],
        mcp_view["id"]
    );
    let mcp_list = call_mcp(
        &app,
        &read_pat,
        "atrium_audit_request_list",
        json!({"project_id": project, "limit": 2}),
    )
    .await;
    assert_eq!(mcp_list["isError"], false, "{mcp_list}");
    assert_eq!(
        mcp_list["structuredContent"]["data"]["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        mcp_list["structuredContent"]["data"]["items"][0]["id"],
        mcp_view["id"]
    );
    let mcp_secret = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&write_pat),
        Some(&mcp_call(
            "atrium_audit_request_create",
            json!({"project_id": project, "focus_note": format!("note {SECRET_NOTE}")}),
        )),
    )
    .await;
    assert_eq!(mcp_secret.status, StatusCode::OK);
    assert_eq!(mcp_secret.body["result"]["isError"], json!(true));
    assert_eq!(
        mcp_secret.body["result"]["structuredContent"]["error"]["code"],
        json!("validation_failed")
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn audit_report_completion_auto_creates_remediation_with_threshold_max_and_mode_controls() {
    let Some(db) = migrated_test_db_or_skip("p907_audit_request_auto_create").await else {
        return;
    };
    let now = dt("2026-12-18T12:10:00.000Z");
    let app = TestApp::new(&db, now);
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "p907-auto-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p907-auto", "P907 Auto Create", owner).await;
    let session = login(&app, "p907-auto-owner@example.test").await;
    let worker = seed_worker(&pool, "p907-auto-worker").await;
    let service = QueueService::new(pool.clone());

    // 1) threshold high, max 2: critical + first high are created in severity/report order.
    let report_one = AuditReportPayload {
        schema_version: 1,
        summary: "Six findings across severities.".to_owned(),
        scope: AuditScope {
            description: "Repository read-only audit".to_owned(),
            paths: vec!["src/".to_owned()],
        },
        findings: vec![
            sample_finding("medium-first", AuditFindingSeverity::Medium),
            sample_finding("high-first", AuditFindingSeverity::High),
            sample_finding("critical-top", AuditFindingSeverity::Critical),
            sample_finding("low-one", AuditFindingSeverity::Low),
            sample_finding("high-second", AuditFindingSeverity::High),
            sample_finding("info-one", AuditFindingSeverity::Info),
        ],
    };
    let (request_one, _task_one, report_one_id) = create_and_complete_audit(
        &app,
        &pool,
        &service,
        &session,
        project,
        worker,
        now,
        json!({
            "scope": "code",
            "mode": "auto_create",
            "auto_threshold": "high",
            "auto_max_tasks": 2,
            "focus_note": "Prioritize auth"
        }),
        report_one.clone(),
        1,
    )
    .await;

    let links: Vec<(String, Uuid, i32, String)> = sqlx::query_as(
        "SELECT l.finding_key, l.remediation_task_id, t.priority, t.title \
         FROM audit_remediation_links l JOIN tasks t ON t.id = l.remediation_task_id \
         WHERE l.report_id = $1 ORDER BY t.created_at ASC, t.id ASC",
    )
    .bind(report_one_id)
    .fetch_all(&pool)
    .await
    .expect("auto links");
    assert_eq!(links.len(), 2, "max auto tasks cap enforced");
    assert_eq!(links[0].0, "critical-top");
    assert_eq!(links[0].2, 5);
    assert!(links[0].3.contains("critical-top"));
    assert_eq!(links[1].0, "high-first");
    assert_eq!(links[1].2, 4);
    let states: Vec<(String, String)> = sqlx::query_as(
        "SELECT finding_key, status FROM audit_finding_states WHERE report_id = $1 \
         ORDER BY finding_key",
    )
    .bind(report_one_id)
    .fetch_all(&pool)
    .await
    .expect("finding states");
    assert_eq!(
        states,
        vec![
            ("critical-top".to_owned(), "created".to_owned()),
            ("high-first".to_owned(), "created".to_owned())
        ]
    );
    let request_row = sqlx::query(
        "SELECT auto_created_count, auto_completed_at FROM audit_requests WHERE id = $1",
    )
    .bind(request_one)
    .fetch_one(&pool)
    .await
    .expect("request auto bookkeeping");
    assert_eq!(request_row.get::<i32, _>("auto_created_count"), 2);
    assert!(
        request_row
            .get::<Option<time::OffsetDateTime>, _>("auto_completed_at")
            .is_some()
    );
    let auto_event: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'audit.remediation_created' \
         AND payload->>'report_id' = $1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(report_one_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("auto remediation event");
    assert_eq!(auto_event["created_count"], 2);
    assert_eq!(
        auto_event["finding_keys"],
        json!(["critical-top", "high-first"])
    );
    let auto_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'audit.remediation_created' \
         AND metadata->>'report_id' = $1 AND metadata->>'auto' = 'true'",
    )
    .bind(report_one_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("auto remediation audit");
    assert_eq!(auto_audit, 1);
    assert_eq!(report_one.schema_version, 1);

    // 2) threshold medium, max 1: only the single most urgent finding gets a task.
    let report_two = AuditReportPayload {
        schema_version: 1,
        summary: "Threshold/max cap check.".to_owned(),
        scope: AuditScope {
            description: "Repository read-only audit".to_owned(),
            paths: vec!["src/".to_owned()],
        },
        findings: vec![
            sample_finding("medium-only", AuditFindingSeverity::Medium),
            sample_finding("critical-only", AuditFindingSeverity::Critical),
            sample_finding("high-only", AuditFindingSeverity::High),
            sample_finding("low-only", AuditFindingSeverity::Low),
        ],
    };
    let (request_two, _task_two, report_two_id) = create_and_complete_audit(
        &app,
        &pool,
        &service,
        &session,
        project,
        worker,
        now,
        json!({
            "scope": "docs",
            "mode": "auto_create",
            "auto_threshold": "medium",
            "auto_max_tasks": 1
        }),
        report_two.clone(),
        2,
    )
    .await;
    let links_two: Vec<(String, i32)> = sqlx::query_as(
        "SELECT l.finding_key, t.priority FROM audit_remediation_links l \
         JOIN tasks t ON t.id = l.remediation_task_id WHERE l.report_id = $1",
    )
    .bind(report_two_id)
    .fetch_all(&pool)
    .await
    .expect("second links");
    assert_eq!(links_two, vec![("critical-only".to_owned(), 5)]);
    let count_two: i32 =
        sqlx::query_scalar("SELECT auto_created_count FROM audit_requests WHERE id = $1")
            .bind(request_two)
            .fetch_one(&pool)
            .await
            .expect("count two");
    assert_eq!(count_two, 1);

    // 3) report_only never auto-creates tasks even with low threshold and high cap.
    let report_three = AuditReportPayload {
        schema_version: 1,
        summary: "Report only check.".to_owned(),
        scope: AuditScope {
            description: "Repository read-only audit".to_owned(),
            paths: vec!["src/".to_owned()],
        },
        findings: vec![
            sample_finding("report-only-critical", AuditFindingSeverity::Critical),
            sample_finding("report-only-info", AuditFindingSeverity::Info),
        ],
    };
    let (request_three, _task_three, report_three_id) = create_and_complete_audit(
        &app,
        &pool,
        &service,
        &session,
        project,
        worker,
        now,
        json!({
            "scope": "all",
            "mode": "report_only",
            "auto_threshold": "info",
            "auto_max_tasks": 20
        }),
        report_three.clone(),
        3,
    )
    .await;
    let links_three: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_remediation_links WHERE report_id = $1")
            .bind(report_three_id)
            .fetch_one(&pool)
            .await
            .expect("report-only links");
    assert_eq!(links_three, 0);
    let request_three_row = sqlx::query(
        "SELECT auto_created_count, auto_completed_at FROM audit_requests WHERE id = $1",
    )
    .bind(request_three)
    .fetch_one(&pool)
    .await
    .expect("report only request");
    assert_eq!(request_three_row.get::<i32, _>("auto_created_count"), 0);
    assert!(
        request_three_row
            .get::<Option<time::OffsetDateTime>, _>("auto_completed_at")
            .is_none()
    );
    let event_three: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'audit.remediation_created' \
         AND payload->>'report_id' = $1",
    )
    .bind(report_three_id.to_string())
    .fetch_one(&pool)
    .await
    .expect("report only event count");
    assert_eq!(event_three, 0);

    db.cleanup().await.expect("cleanup");
}
