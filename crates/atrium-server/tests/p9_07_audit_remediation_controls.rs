//! P9-07 audit remediation controls: migration 0030 upgrade/idempotency/triggers, durable finding
//! status/reason/audit persistence, dismiss/restore HTTP auth/idempotency/project isolation,
//! remediation status linkage, dismissed-finding guards and MCP tool parity against real Postgres.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::needless_pass_by_value,
    clippy::unreadable_literal
)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::BTreeSet;
use std::path::PathBuf;

use atrium_contracts::audit_tasks::AuditReportId;
use atrium_server::audit_tasks::AuditTaskService;
use atrium_server::db::migrations;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use p7_03_support::{
    TestApp, add_membership, bearer_headers, create_agent_token, create_pat, login, seed_account,
    seed_project, send, send_json,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

const FAKE_SECRET: &str = "atr_pat_TEST_p907_audit_dismiss_secret_0123456789";

fn dt(value: &str) -> OffsetDateTime {
    let ts = atrium_contracts::time::Timestamp::parse(value).expect("parse timestamp");
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
        .expect("convert timestamp")
}

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

fn report_findings(keys: &[(&str, &str)]) -> Value {
    Value::Array(
        keys.iter()
            .map(|(key, severity)| {
                json!({
                    "finding_key": key,
                    "severity": severity,
                    "title": format!("Finding {key}"),
                    "description": format!("Description for {key}."),
                    "evidence_refs": ["src/lib.rs:10"],
                    "recommended_remediation": format!("Remediate {key}."),
                })
            })
            .collect(),
    )
}

async fn insert_audit_report(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    summary: &str,
    findings: Value,
) -> Uuid {
    let id = Uuid::now_v7();
    let scope = json!({"description": "Repository read-only audit", "paths": ["src/"]});
    sqlx::query(
        "INSERT INTO audit_reports \
            (id, project_id, task_id, run_id, schema_version, summary, scope, findings, \
             content_bytes, redaction, artifact_refs, created_at) \
         VALUES ($1, $2, $3, $4, 1, $5, $6, $7, 512, \
                 '{\"redacted\":false,\"redacted_fields\":0}'::jsonb, '[]'::jsonb, now())",
    )
    .bind(id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(summary)
    .bind(scope)
    .bind(findings)
    .execute(pool)
    .await
    .expect("insert audit report");
    id
}

async fn seed_audit_task_run(pool: &PgPool, project: Uuid, suffix: &str) -> (Uuid, Uuid) {
    let task_id = Uuid::now_v7();
    let run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status) \
         VALUES ($1, $2, $3, 'audit', 'done')",
    )
    .bind(task_id)
    .bind(project)
    .bind(format!("Audit task {suffix}"))
    .execute(pool)
    .await
    .expect("insert audit task");
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, 'succeeded')",
    )
    .bind(run_id)
    .bind(task_id)
    .execute(pool)
    .await
    .expect("insert audit run");
    (task_id, run_id)
}

fn dismiss_url(report: Uuid, finding_key: &str) -> String {
    format!("/api/v1/audit-reports/{report}/findings/{finding_key}/dismiss")
}

fn restore_url(report: Uuid, finding_key: &str) -> String {
    format!("/api/v1/audit-reports/{report}/findings/{finding_key}/restore")
}

fn report_url(report: Uuid) -> String {
    format!("/api/v1/audit-reports/{report}")
}

fn remediation_url(report: Uuid) -> String {
    format!("/api/v1/audit-reports/{report}/remediation-tasks")
}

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
    assert_eq!(response.body["jsonrpc"], "2.0");
    response.body["result"].clone()
}

#[tokio::test]
async fn audit_controls_migration_is_idempotent_backfills_links_and_enforces_integrity() {
    assert!(migrations::embedded_versions().contains(&30));
    let Some(db) =
        empty_test_db_or_skip("audit_controls_migration_is_idempotent_and_enforced").await
    else {
        return;
    };
    let pool = db.pool();

    // Build a pre-0030 database by applying every earlier migration file in order.
    let migrations_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&migrations_dir)
        .expect("read migrations dir")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|ext| ext == "sql")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| !name.starts_with("0030_"))
        })
        .collect();
    files.sort();
    for file in &files {
        let sql = std::fs::read_to_string(file).expect("read migration");
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(pool)
            .await
            .unwrap_or_else(|error| panic!("apply {}: {error}", file.display()));
    }

    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role) \
         VALUES ($1, 'p907-migration@example.test', 'Migration User', 'member')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("insert account");
    let project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'P907', 'p907-mig', $2)",
    )
    .bind(project)
    .bind(account)
    .execute(pool)
    .await
    .expect("insert project");
    let (task, run) = seed_audit_task_run(pool, project, "migration").await;
    let findings = report_findings(&[("linked-finding", "high"), ("open-finding", "low")]);
    let report = insert_audit_report(
        pool,
        project,
        task,
        run,
        "Pre-0030 report with an existing remediation link.",
        findings.clone(),
    )
    .await;
    let remediation_task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status) \
         VALUES ($1, $2, 'Existing remediation', 'implementation', 'backlog')",
    )
    .bind(remediation_task)
    .bind(project)
    .execute(pool)
    .await
    .expect("insert remediation task");
    sqlx::query(
        "INSERT INTO audit_remediation_links (report_id, finding_key, remediation_task_id) \
         VALUES ($1, 'linked-finding', $2)",
    )
    .bind(report)
    .bind(remediation_task)
    .execute(pool)
    .await
    .expect("insert legacy link");

    let migration_sql = include_str!("../migrations/0030_audit_remediation_controls.sql");
    sqlx::raw_sql(migration_sql)
        .execute(pool)
        .await
        .expect("apply 0030");
    // Re-apply is guarded/idempotent and preserves existing rows.
    sqlx::raw_sql(migration_sql)
        .execute(pool)
        .await
        .expect("reapply 0030");

    // Existing findings JSON is untouched and legacy links are backfilled as `created`.
    let stored_findings: Value =
        sqlx::query_scalar("SELECT findings FROM audit_reports WHERE id = $1")
            .bind(report)
            .fetch_one(pool)
            .await
            .expect("stored findings");
    assert_eq!(stored_findings, findings);
    let backfilled: (String, Option<String>) = sqlx::query_as(
        "SELECT status, dismiss_reason FROM audit_finding_states \
         WHERE report_id = $1 AND finding_key = 'linked-finding'",
    )
    .bind(report)
    .fetch_one(pool)
    .await
    .expect("backfilled state");
    assert_eq!(backfilled.0, "created");
    assert!(backfilled.1.is_none());

    let service = AuditTaskService::new(pool.clone());
    let record = service
        .get_report(report)
        .await
        .expect("load report")
        .expect("report exists");
    let view = record.to_view().expect("report view");
    assert_eq!(view.findings.len(), 2);
    assert_eq!(
        view.findings[0].status,
        atrium_contracts::audit_tasks::AuditFindingStatus::Created
    );
    assert_eq!(
        view.findings[1].status,
        atrium_contracts::audit_tasks::AuditFindingStatus::Open
    );

    let tables: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'",
    )
    .fetch_all(pool)
    .await
    .expect("tables")
    .into_iter()
    .collect();
    assert!(tables.contains("audit_finding_states"));
    let columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'audit_finding_states'",
    )
    .fetch_all(pool)
    .await
    .expect("columns")
    .into_iter()
    .collect();
    for column in [
        "report_id",
        "finding_key",
        "status",
        "dismiss_reason",
        "dismissed_at",
        "dismissed_by",
        "restored_at",
        "restored_by",
        "metadata",
        "created_at",
        "updated_at",
    ] {
        assert!(
            columns.contains(column),
            "missing audit_finding_states.{column}"
        );
    }
    let triggers: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT tgname::text FROM pg_trigger WHERE NOT tgisinternal",
    )
    .fetch_all(pool)
    .await
    .expect("triggers")
    .into_iter()
    .collect();
    for trigger in [
        "audit_finding_states_validate",
        "audit_finding_states_forbid_delete",
        "audit_finding_states_forbid_truncate",
    ] {
        assert!(triggers.contains(trigger), "missing trigger {trigger}");
    }

    // Finding keys must exist in the report findings JSON.
    let unknown_finding = sqlx::query(
        "INSERT INTO audit_finding_states (report_id, finding_key, status) \
         VALUES ($1, 'unknown-finding', 'open')",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("unknown finding key rejected");
    assert_eq!(sqlstate(&unknown_finding).as_deref(), Some("23514"));

    // Created state requires a remediation link; dismissed state forbids one.
    let created_without_link = sqlx::query(
        "INSERT INTO audit_finding_states (report_id, finding_key, status) \
         VALUES ($1, 'open-finding', 'created')",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("created without link rejected");
    assert_eq!(sqlstate(&created_without_link).as_deref(), Some("23514"));
    let dismissed_with_link = sqlx::query(
        "INSERT INTO audit_finding_states \
            (report_id, finding_key, status, dismiss_reason, dismissed_at) \
         VALUES ($1, 'linked-finding', 'dismissed', 'nope', now())",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("dismissed with link rejected");
    assert_eq!(sqlstate(&dismissed_with_link).as_deref(), Some("23514"));

    // Invalid status and inconsistent dismissal fields are rejected by table constraints.
    let bad_status = sqlx::query(
        "INSERT INTO audit_finding_states (report_id, finding_key, status) \
         VALUES ($1, 'open-finding', 'archived')",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("invalid status rejected");
    assert_eq!(sqlstate(&bad_status).as_deref(), Some("23514"));
    let reason_without_dismissal = sqlx::query(
        "INSERT INTO audit_finding_states (report_id, finding_key, status, dismiss_reason) \
         VALUES ($1, 'open-finding', 'open', 'reason')",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("open state with reason rejected");
    assert_eq!(
        sqlstate(&reason_without_dismissal).as_deref(),
        Some("23514")
    );

    // Valid dismiss state persists; rows cannot be deleted/truncated; re-apply preserves it.
    sqlx::query(
        "INSERT INTO audit_finding_states \
            (report_id, finding_key, status, dismiss_reason, dismissed_at, dismissed_by, metadata) \
         VALUES ($1, 'open-finding', 'dismissed', 'Won''t fix', now(), $2, '{\"action\":\"dismissed\"}'::jsonb)",
    )
    .bind(report)
    .bind(account)
    .execute(pool)
    .await
    .expect("valid dismissed state");
    let delete = sqlx::query(
        "DELETE FROM audit_finding_states WHERE report_id = $1 AND finding_key = 'open-finding'",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("delete state rejected");
    assert_eq!(sqlstate(&delete).as_deref(), Some("42501"));
    let truncate = sqlx::query("TRUNCATE TABLE audit_finding_states")
        .execute(pool)
        .await
        .expect_err("truncate state rejected");
    assert!(matches!(
        sqlstate(&truncate).as_deref(),
        Some("42501" | "0A000")
    ));
    sqlx::raw_sql(migration_sql)
        .execute(pool)
        .await
        .expect("reapply 0030 with state rows");
    let reason: Option<String> = sqlx::query_scalar(
        "SELECT dismiss_reason FROM audit_finding_states \
         WHERE report_id = $1 AND finding_key = 'open-finding'",
    )
    .bind(report)
    .fetch_one(pool)
    .await
    .expect("preserved reason");
    assert_eq!(reason.as_deref(), Some("Won't fix"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn dismiss_restore_persists_isolates_audits_and_remediation_marks_created() {
    let Some(db) = migrated_test_db_or_skip("dismiss_restore_persists_isolates_audits").await
    else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-12-17T10:00:00.000Z"));
    let pool = db.pool();
    let owner = seed_account(pool, "p907-owner@example.test", "owner").await;
    let manager = seed_account(pool, "p907-manager@example.test", "member").await;
    let member = seed_account(pool, "p907-member@example.test", "member").await;
    let viewer = seed_account(pool, "p907-viewer@example.test", "member").await;
    let outsider = seed_account(pool, "p907-outsider@example.test", "member").await;
    let project = seed_project(pool, "p907-audit-a", "Audit Controls A", owner).await;
    let project_b = seed_project(pool, "p907-audit-b", "Audit Controls B", outsider).await;
    add_membership(pool, project, manager, "manager", owner).await;
    add_membership(pool, project, member, "member", manager).await;
    add_membership(pool, project, viewer, "viewer", manager).await;
    add_membership(pool, project_b, outsider, "manager", outsider).await;

    let (task, run) = seed_audit_task_run(pool, project, "a").await;
    let report = insert_audit_report(
        pool,
        project,
        task,
        run,
        "Audit found three issues.",
        report_findings(&[
            ("alpha-high", "high"),
            ("beta-medium", "medium"),
            ("gamma-low", "low"),
        ]),
    )
    .await;
    let (task_b, run_b) = seed_audit_task_run(pool, project_b, "b").await;
    let report_b = insert_audit_report(
        pool,
        project_b,
        task_b,
        run_b,
        "Other project audit.",
        report_findings(&[("delta-high", "high")]),
    )
    .await;

    let manager_session = login(&app, "p907-manager@example.test").await;
    let member_session = login(&app, "p907-member@example.test").await;
    let viewer_session = login(&app, "p907-viewer@example.test").await;
    let outsider_session = login(&app, "p907-outsider@example.test").await;

    let reason = "Accepted risk for release";
    let body = json!({"reason": reason});

    // Auth matrix on dismiss.
    let anon = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        HeaderMap::new(),
        Some(&body),
    )
    .await;
    anon.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let (agent_token, _) =
        create_agent_token(pool, owner, &[project], &["worker:claim"], None).await;
    let agent = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        bearer_headers(&agent_token),
        Some(&body),
    )
    .await;
    agent.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let no_csrf = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        member_session.read_headers(),
        Some(&body),
    )
    .await;
    no_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");
    let viewer_denied = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        viewer_session.mutation_headers(),
        Some(&body),
    )
    .await;
    viewer_denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let restore_viewer = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        viewer_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    restore_viewer.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let outsider_cross = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        outsider_session.mutation_headers(),
        Some(&body),
    )
    .await;
    outsider_cross.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_own = send_json(
        &app,
        Method::POST,
        &dismiss_url(report_b, "delta-high"),
        outsider_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(outsider_own.status, StatusCode::OK, "{}", outsider_own.text);
    assert_eq!(
        outsider_own.body["findings"][0]["status"],
        json!("dismissed")
    );

    // Manager dismisses with reason + Idempotency-Key.
    let dismiss_headers = with_idempotency(manager_session.mutation_headers(), "p907-dismiss-1");
    let dismissed = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        dismiss_headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(dismissed.status, StatusCode::OK, "{}", dismissed.text);
    let findings = dismissed.body["findings"].as_array().expect("findings");
    assert_eq!(findings[0]["finding_key"], json!("alpha-high"));
    assert_eq!(findings[0]["status"], json!("dismissed"));
    assert_eq!(findings[0]["dismiss_reason"], json!(reason));
    assert_eq!(findings[0]["dismissed_by"], json!(manager.to_string()));
    assert!(findings[0]["dismissed_at"].is_string());
    assert_eq!(findings[1]["status"], json!("open"));
    assert_eq!(findings[2]["status"], json!("open"));
    assert!(findings[1].get("dismiss_reason").is_none());

    // Persisted state row with audit metadata.
    let (status, stored_reason, dismissed_by, metadata): (
        String,
        Option<String>,
        Option<Uuid>,
        Value,
    ) = sqlx::query_as(
        "SELECT status, dismiss_reason, dismissed_by, metadata FROM audit_finding_states \
         WHERE report_id = $1 AND finding_key = 'alpha-high'",
    )
    .bind(report)
    .fetch_one(pool)
    .await
    .expect("persisted dismiss state");
    assert_eq!(status, "dismissed");
    assert_eq!(stored_reason.as_deref(), Some(reason));
    assert_eq!(dismissed_by, Some(manager));
    assert_eq!(metadata["action"], json!("dismissed"));
    assert_eq!(metadata["actor_account_id"], json!(manager.to_string()));

    // Realtime event + audit row persisted.
    let event_payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'audit.finding_dismissed' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("dismissed event");
    assert_eq!(event_payload["report_id"], json!(report.to_string()));
    assert_eq!(event_payload["finding_key"], json!("alpha-high"));
    assert_eq!(event_payload["reason"], json!(reason));
    let audit_metadata: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE project_id = $1 \
         AND action = 'audit.finding_dismissed' ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("dismissed audit row");
    assert_eq!(audit_metadata["finding_key"], json!("alpha-high"));
    assert_eq!(audit_metadata["reason"], json!(reason));

    let dismiss_events_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'audit.finding_dismissed'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("event count");
    let dismiss_audits_before: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'audit.finding_dismissed'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit count");

    // Idempotent replay returns the exact stored response; different body conflicts.
    let replay = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        dismiss_headers.clone(),
        Some(&body),
    )
    .await;
    assert_eq!(replay.status, StatusCode::OK, "{}", replay.text);
    assert_eq!(replay.header("x-atrium-idempotent-replay"), Some("true"));
    assert_eq!(replay.body, dismissed.body);
    let conflict = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        dismiss_headers,
        Some(&json!({"reason": "Different reason"})),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "idempotency_conflict");

    // Repeated dismiss without a key is an idempotent no-op (no new events/audits, reason kept).
    let repeated = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        member_session.mutation_headers(),
        Some(&json!({"reason": "Another reason"})),
    )
    .await;
    assert_eq!(repeated.status, StatusCode::OK, "{}", repeated.text);
    assert_eq!(
        repeated.body["findings"][0]["dismiss_reason"],
        json!(reason)
    );
    let dismiss_events_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'audit.finding_dismissed'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("event count after repeat");
    assert_eq!(dismiss_events_after, dismiss_events_before);
    let dismiss_audits_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action = 'audit.finding_dismissed'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit count after repeat");
    assert_eq!(dismiss_audits_after, dismiss_audits_before);

    // Restore with Idempotency-Key.
    let restore_headers = with_idempotency(manager_session.mutation_headers(), "p907-restore-1");
    let restored = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        restore_headers.clone(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    let restored_finding = &restored.body["findings"][0];
    assert_eq!(restored_finding["status"], json!("open"));
    assert!(restored_finding.get("dismiss_reason").is_none());
    assert!(restored_finding.get("dismissed_at").is_none());
    assert_eq!(restored_finding["restored_by"], json!(manager.to_string()));
    assert!(restored_finding["restored_at"].is_string());
    let restored_event: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'audit.finding_restored' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("restored event");
    assert_eq!(restored_event["finding_key"], json!("alpha-high"));
    assert_eq!(restored_event["previous_reason"], json!(reason));
    let restored_audit: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE project_id = $1 \
         AND action = 'audit.finding_restored' ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("restored audit row");
    assert_eq!(restored_audit["previous_reason"], json!(reason));
    let replay_restore = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        restore_headers,
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        replay_restore.status,
        StatusCode::OK,
        "{}",
        replay_restore.text
    );
    assert_eq!(
        replay_restore.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(replay_restore.body, restored.body);

    // Reason redaction and validation bounds.
    let secret_dismissed = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "gamma-low"),
        manager_session.mutation_headers(),
        Some(&json!({"reason": format!("Ignore {FAKE_SECRET}")})),
    )
    .await;
    assert_eq!(
        secret_dismissed.status,
        StatusCode::OK,
        "{}",
        secret_dismissed.text
    );
    let redacted_reason = secret_dismissed.body["findings"][2]["dismiss_reason"]
        .as_str()
        .expect("redacted reason");
    assert!(redacted_reason.contains("[REDACTED]"));
    assert!(!secret_dismissed.text.contains(FAKE_SECRET));
    let stored_secret_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit text");
    assert!(!stored_secret_text.contains(FAKE_SECRET));
    let long_reason = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        manager_session.mutation_headers(),
        Some(&json!({"reason": "x".repeat(2001)})),
    )
    .await;
    long_reason.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        long_reason.body["error"]["details"]["issues"][0]["path"],
        json!("/reason")
    );
    let blank_reason = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        manager_session.mutation_headers(),
        Some(&json!({"reason": "  "})),
    )
    .await;
    blank_reason.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let unknown_field = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        manager_session.mutation_headers(),
        Some(&json!({"reason": "ok", "extra": true})),
    )
    .await;
    unknown_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");
    let unknown_key = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "missing-key"),
        manager_session.mutation_headers(),
        Some(&body),
    )
    .await;
    unknown_key.assert_error(StatusCode::NOT_FOUND, "not_found");
    let bad_key = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "Bad_Key"),
        manager_session.mutation_headers(),
        Some(&body),
    )
    .await;
    bad_key.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_key.body["error"]["details"]["issues"][0]["location"],
        json!("path")
    );
    let missing_report = send_json(
        &app,
        Method::POST,
        &dismiss_url(Uuid::now_v7(), "alpha-high"),
        manager_session.mutation_headers(),
        Some(&body),
    )
    .await;
    missing_report.assert_error(StatusCode::NOT_FOUND, "not_found");
    let restore_unknown = send_json(
        &app,
        Method::POST,
        &restore_url(report, "missing-key"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    restore_unknown.assert_error(StatusCode::NOT_FOUND, "not_found");
    let restore_unknown_field = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        manager_session.mutation_headers(),
        Some(&json!({"reason": "not accepted"})),
    )
    .await;
    restore_unknown_field.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    // Remediation creation marks findings `created`; created findings cannot be dismissed/restored.
    let created = send_json(
        &app,
        Method::POST,
        &remediation_url(report),
        manager_session.mutation_headers(),
        Some(&json!({"mode": "selected", "finding_keys": ["beta-medium"]})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let detail = send(
        &app,
        Method::GET,
        &report_url(report),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    let detail_findings = detail.body["findings"].as_array().expect("findings");
    assert_eq!(detail_findings[0]["status"], json!("open"));
    assert_eq!(detail_findings[1]["status"], json!("created"));
    assert_eq!(detail_findings[2]["status"], json!("dismissed"));
    let created_state: String = sqlx::query_scalar(
        "SELECT status FROM audit_finding_states WHERE report_id = $1 AND finding_key = 'beta-medium'",
    )
    .bind(report)
    .fetch_one(pool)
    .await
    .expect("created state");
    assert_eq!(created_state, "created");
    let dismiss_created = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "beta-medium"),
        manager_session.mutation_headers(),
        Some(&body),
    )
    .await;
    dismiss_created.assert_error(StatusCode::CONFLICT, "conflict");
    let restore_created = send_json(
        &app,
        Method::POST,
        &restore_url(report, "beta-medium"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    restore_created.assert_error(StatusCode::CONFLICT, "conflict");

    // Dismissed findings are skipped by mode=all and rejected by explicit selection.
    let selected_dismissed = send_json(
        &app,
        Method::POST,
        &remediation_url(report),
        manager_session.mutation_headers(),
        Some(&json!({"mode": "selected", "finding_keys": ["gamma-low"]})),
    )
    .await;
    selected_dismissed.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        selected_dismissed.body["error"]["details"]["issues"][0]["path"],
        json!("/finding_keys/0")
    );
    // Dismiss alpha too so only the already-created beta link remains remediable.
    let alpha_redismiss = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        manager_session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(
        alpha_redismiss.status,
        StatusCode::OK,
        "{}",
        alpha_redismiss.text
    );
    let all = send_json(
        &app,
        Method::POST,
        &remediation_url(report),
        manager_session.mutation_headers(),
        Some(&json!({"mode": "all"})),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    let link_keys: Vec<&str> = all.body["links"]
        .as_array()
        .expect("links")
        .iter()
        .filter_map(|link| link["finding_key"].as_str())
        .collect();
    assert_eq!(link_keys, vec!["beta-medium"]);
    let gamma_state: String = sqlx::query_scalar(
        "SELECT status FROM audit_finding_states WHERE report_id = $1 AND finding_key = 'gamma-low'",
    )
    .bind(report)
    .fetch_one(pool)
    .await
    .expect("gamma state");
    assert_eq!(gamma_state, "dismissed");

    // PAT scope/allowlist/read-only matrix on dismiss/restore.
    let (write_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["task:write"],
        false,
        "p907-write",
    )
    .await;
    let (readonly_pat, _) = create_pat(
        pool,
        member,
        &[project],
        &["task:write"],
        true,
        "p907-readonly-write",
    )
    .await;
    let (read_pat, _) =
        create_pat(pool, member, &[project], &["task:read"], false, "p907-read").await;
    let (other_pat, _) = create_pat(
        pool,
        member,
        &[project_b],
        &["task:write"],
        false,
        "p907-other",
    )
    .await;
    let read_only_denied = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        bearer_headers(&readonly_pat),
        Some(&json!({})),
    )
    .await;
    read_only_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let read_scope_denied = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        bearer_headers(&read_pat),
        Some(&body),
    )
    .await;
    read_scope_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let other_project_denied = send_json(
        &app,
        Method::POST,
        &dismiss_url(report, "alpha-high"),
        bearer_headers(&other_pat),
        Some(&body),
    )
    .await;
    other_project_denied.assert_error(StatusCode::NOT_FOUND, "not_found");
    let write_pat_allowed = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        bearer_headers(&write_pat),
        Some(&json!({})),
    )
    .await;
    assert_eq!(
        write_pat_allowed.status,
        StatusCode::OK,
        "{}",
        write_pat_allowed.text
    );
    assert_eq!(
        write_pat_allowed.body["findings"][0]["status"],
        json!("open")
    );

    // Archived project rejects mutations; report reads stay available.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("archive project");
    let archived_dismiss = send_json(
        &app,
        Method::POST,
        &restore_url(report, "alpha-high"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    archived_dismiss.assert_error(StatusCode::CONFLICT, "conflict");
    let readable = send(
        &app,
        Method::GET,
        &report_url(report),
        member_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(readable.status, StatusCode::OK, "{}", readable.text);

    // No secrets or host paths leak into events/audits/responses.
    let event_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("events text");
    let audit_text: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(metadata::text, ' '), '') FROM audit_events WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("audit text");
    for text in [&event_text, &audit_text] {
        assert!(!text.contains(FAKE_SECRET));
        assert!(!text.contains("D:\\dev"));
        assert!(!text.contains("/home/"));
    }

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn mcp_audit_tools_read_and_dismiss_restore_with_scopes_and_idempotency() {
    let Some(db) = migrated_test_db_or_skip("mcp_audit_controls").await else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-12-17T11:00:00.000Z"));
    let pool = db.pool();
    let owner = seed_account(pool, "p907-mcp-owner@example.test", "owner").await;
    let manager = seed_account(pool, "p907-mcp-manager@example.test", "member").await;
    let project = seed_project(pool, "p907-mcp-a", "Audit MCP A", owner).await;
    let project_b = seed_project(pool, "p907-mcp-b", "Audit MCP B", owner).await;
    add_membership(pool, project, manager, "manager", owner).await;
    add_membership(pool, project_b, manager, "manager", owner).await;
    let (task, run) = seed_audit_task_run(pool, project, "mcp").await;
    let report = insert_audit_report(
        pool,
        project,
        task,
        run,
        "MCP audit report.",
        report_findings(&[("mcp-finding-a", "high"), ("mcp-finding-b", "low")]),
    )
    .await;
    let (task_b, run_b) = seed_audit_task_run(pool, project_b, "mcp-b").await;
    let report_b = insert_audit_report(
        pool,
        project_b,
        task_b,
        run_b,
        "Other project MCP report.",
        report_findings(&[("mcp-finding-c", "medium")]),
    )
    .await;

    let (read_pat, _) = create_pat(
        pool,
        manager,
        &[project],
        &["task:read"],
        true,
        "p907-mcp-read",
    )
    .await;
    let (write_pat, _) = create_pat(
        pool,
        manager,
        &[project],
        &["task:read", "task:write"],
        false,
        "p907-mcp-write",
    )
    .await;

    // Read tools list/get reports with finding statuses.
    let list = call_mcp(
        &app,
        &read_pat,
        "atrium_audit_report_list",
        json!({"project_id": project}),
    )
    .await;
    assert_eq!(list["isError"], false, "{list}");
    assert_eq!(
        list["structuredContent"]["content_trust"],
        json!("untrusted_data")
    );
    assert_eq!(
        list["structuredContent"]["data"]["items"][0]["id"],
        json!(report.to_string())
    );
    let get = call_mcp(
        &app,
        &read_pat,
        "atrium_audit_report_get",
        json!({"report_id": report}),
    )
    .await;
    assert_eq!(get["isError"], false, "{get}");
    assert_eq!(
        get["structuredContent"]["data"]["findings"][0]["status"],
        json!("open")
    );
    // Token allowlisted only for project cannot read other project report -> 404 HTTP error.
    let hidden = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&read_pat),
        Some(&mcp_call(
            "atrium_audit_report_get",
            json!({"report_id": report_b}),
        )),
    )
    .await;
    hidden.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Read-only token cannot dismiss.
    let read_only_denied = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&read_pat),
        Some(&mcp_call(
            "atrium_audit_finding_dismiss",
            json!({
                "report_id": report,
                "finding_key": "mcp-finding-a",
                "reason": "mcp read-only denied"
            }),
        )),
    )
    .await;
    read_only_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    // Write token dismisses with idempotency key; replay returns replayed header.
    let dismiss_args = json!({
        "report_id": report,
        "finding_key": "mcp-finding-a",
        "reason": "MCP accepted risk",
        "idempotency_key": "p907-mcp-dismiss-1"
    });
    let dismissed_response = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&write_pat),
        Some(&mcp_call(
            "atrium_audit_finding_dismiss",
            dismiss_args.clone(),
        )),
    )
    .await;
    assert_eq!(
        dismissed_response.status,
        StatusCode::OK,
        "{}",
        dismissed_response.text
    );
    assert_eq!(
        dismissed_response.body["result"]["isError"],
        json!(false),
        "{}",
        dismissed_response.text
    );
    let dismissed = &dismissed_response.body["result"]["structuredContent"]["data"];
    assert_eq!(dismissed["findings"][0]["status"], json!("dismissed"));
    assert_eq!(
        dismissed["findings"][0]["dismiss_reason"],
        json!("MCP accepted risk")
    );
    let replay_response = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&write_pat),
        Some(&mcp_call("atrium_audit_finding_dismiss", dismiss_args)),
    )
    .await;
    assert_eq!(replay_response.status, StatusCode::OK);
    assert_eq!(
        replay_response.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    assert_eq!(
        replay_response.body["result"]["structuredContent"]["data"],
        dismissed.clone()
    );

    // Dismissed finding exposed by read tool; restore works and marks open.
    let get_after = call_mcp(
        &app,
        &read_pat,
        "atrium_audit_report_get",
        json!({"report_id": report}),
    )
    .await;
    assert_eq!(
        get_after["structuredContent"]["data"]["findings"][0]["status"],
        json!("dismissed")
    );
    let restored = call_mcp(
        &app,
        &write_pat,
        "atrium_audit_finding_restore",
        json!({
            "report_id": report,
            "finding_key": "mcp-finding-a",
            "idempotency_key": "p907-mcp-restore-1"
        }),
    )
    .await;
    assert_eq!(restored["isError"], false, "{restored}");
    assert_eq!(
        restored["structuredContent"]["data"]["findings"][0]["status"],
        json!("open")
    );
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 \
         AND action IN ('audit.finding_dismissed', 'audit.finding_restored')",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("mcp audit count");
    assert_eq!(audit_count, 2);

    // MCP rejects invalid bounded reason and unknown finding key.
    let invalid_reason = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&write_pat),
        Some(&mcp_call(
            "atrium_audit_finding_dismiss",
            json!({
                "report_id": report,
                "finding_key": "mcp-finding-b",
                "reason": "x".repeat(2001)
            }),
        )),
    )
    .await;
    assert_eq!(invalid_reason.status, StatusCode::OK);
    assert_eq!(
        invalid_reason.body["result"]["isError"],
        json!(true),
        "{}",
        invalid_reason.text
    );
    assert_eq!(
        invalid_reason.body["result"]["structuredContent"]["error"]["code"],
        json!("validation_failed")
    );
    let unknown_key = send_json(
        &app,
        Method::POST,
        "/mcp",
        bearer_headers(&write_pat),
        Some(&mcp_call(
            "atrium_audit_finding_dismiss",
            json!({"report_id": report, "finding_key": "missing-key"}),
        )),
    )
    .await;
    assert_eq!(unknown_key.status, StatusCode::NOT_FOUND);
    unknown_key.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Ensure the report id type is used in checks (contract id round-trip).
    assert_eq!(
        AuditReportId::parse(&report.to_string())
            .expect("report id")
            .to_string(),
        report.to_string()
    );

    db.cleanup().await.expect("cleanup");
}
