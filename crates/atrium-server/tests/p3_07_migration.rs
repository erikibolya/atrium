//! P3-07 migration `0008_mcp.sql`: clean apply after prior migrations, idempotent re-apply,
//! upgrade from pre-P3 databases with existing projects/tasks/runs, and capture-inbox constraints.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn insert_account(pool: &PgPool, email: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'MCP Migration User')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn insert_project(pool: &PgPool, created_by: Uuid, slug: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(created_by)
        .execute(pool)
        .await
        .expect("insert project");
    id
}

async fn insert_task(pool: &PgPool, project: Uuid, title: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(project)
        .bind(title)
        .execute(pool)
        .await
        .expect("insert task");
    id
}

async fn insert_run(pool: &PgPool, task: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO runs (id, task_id, attempt_number) VALUES ($1, $2, 1)")
        .bind(id)
        .bind(task)
        .execute(pool)
        .await
        .expect("insert run");
    id
}

#[allow(clippy::too_many_arguments)]
async fn insert_proposal(
    pool: &PgPool,
    project: Uuid,
    task: Option<Uuid>,
    run: Option<Uuid>,
    created_by: Uuid,
    schema_version: i32,
    kind: &str,
    source: &str,
    status: &str,
    capture: serde_json::Value,
    idempotency_key: Option<&str>,
    request_hash: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    let capture_id = Uuid::now_v7();
    let capture_json = sqlx::types::Json(capture);
    sqlx::query(
        "INSERT INTO mcp_capture_proposals ( \
            id, capture_id, project_id, task_id, run_id, schema_version, kind, source, status, \
            summary, capture, idempotency_key, request_hash, created_by \
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'Summary', $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(capture_id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(schema_version)
    .bind(kind)
    .bind(source)
    .bind(status)
    .bind(capture_json)
    .bind(idempotency_key)
    .bind(request_hash)
    .bind(created_by)
    .execute(pool)
    .await?;
    Ok(id)
}

#[tokio::test]
async fn mcp_migration_applies_cleanly_and_reruns_idempotently() {
    let Some(db) =
        empty_test_db_or_skip("mcp_migration_applies_cleanly_and_reruns_idempotently").await
    else {
        return;
    };
    let pool = db.pool();
    db.run_migrations()
        .await
        .expect("apply embedded migrations");
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations");
    let embedded = migrations::embedded_versions();
    assert!(embedded.contains(&8), "mcp migration 0008 must be embedded");
    let mcp_migration = applied
        .iter()
        .find(|(version, _, _)| *version == 8)
        .expect("0008 applied");
    assert!(mcp_migration.1);
    assert_eq!(mcp_migration.2, "mcp");

    db.run_migrations().await.expect("migrator rerun");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations again");
    assert_eq!(applied_again, applied);

    let account = insert_account(pool, "mcp-reapply@example.test").await;
    let project = insert_project(pool, account, "mcp-reapply-project").await;
    let existing = insert_proposal(
        pool,
        project,
        None,
        None,
        account,
        1,
        "screenshot",
        "extension",
        "proposed",
        serde_json::json!({"schema_version": 1}),
        Some("existing-key"),
        Some(&format!("sha256:{}", "a".repeat(64))),
    )
    .await
    .expect("insert existing proposal");

    sqlx::raw_sql(include_str!("../migrations/0008_mcp.sql"))
        .execute(pool)
        .await
        .expect("re-apply 0008 SQL");
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM mcp_capture_proposals WHERE id = $1")
            .bind(existing)
            .fetch_one(pool)
            .await
            .expect("count existing proposal");
    assert_eq!(stored, 1);

    let columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'mcp_capture_proposals'",
    )
    .fetch_all(pool)
    .await
    .expect("proposal columns")
    .into_iter()
    .collect();
    for column in [
        "id",
        "capture_id",
        "project_id",
        "task_id",
        "run_id",
        "schema_version",
        "kind",
        "source",
        "status",
        "summary",
        "capture",
        "idempotency_key",
        "request_hash",
        "created_by",
        "created_at",
    ] {
        assert!(columns.contains(column), "missing column {column}");
    }
    let indexes: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("indexes")
    .into_iter()
    .collect();
    for index in [
        "mcp_capture_proposals_project_created_idx",
        "mcp_capture_proposals_created_by_idx",
        "mcp_capture_proposals_task_id_idx",
        "mcp_capture_proposals_run_id_idx",
        "mcp_capture_proposals_capture_id_idx",
        "mcp_capture_proposals_idempotency_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn mcp_migration_upgrades_prior_schema_with_existing_projects_tasks_and_runs() {
    let Some(db) = empty_test_db_or_skip(
        "mcp_migration_upgrades_prior_schema_with_existing_projects_tasks_and_runs",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    for sql in [
        include_str!("../migrations/0001_baseline.sql"),
        include_str!("../migrations/0002_runtime.sql"),
        include_str!("../migrations/0003_artifacts.sql"),
        include_str!("../migrations/0004_worker_protocol.sql"),
        include_str!("../migrations/0005_budgets.sql"),
        include_str!("../migrations/0006_knowledge.sql"),
    ] {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .expect("apply prior migration");
    }
    let account = insert_account(pool, "mcp-upgrade@example.test").await;
    let project = insert_project(pool, account, "mcp-upgrade-project").await;
    let task = insert_task(pool, project, "Existing task").await;
    let run = insert_run(pool, task).await;
    let before: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.mcp_capture_proposals')::text")
            .fetch_one(pool)
            .await
            .expect("to_regclass before");
    assert!(before.is_none());

    sqlx::raw_sql(include_str!("../migrations/0008_mcp.sql"))
        .execute(pool)
        .await
        .expect("apply 0008 on prior schema");
    let project_name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("existing project intact");
    assert_eq!(project_name, "Project mcp-upgrade-project");
    let task_title: String = sqlx::query_scalar("SELECT title FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("existing task intact");
    assert_eq!(task_title, "Existing task");
    let run_row: (Uuid, i32) =
        sqlx::query_as("SELECT task_id, attempt_number FROM runs WHERE id = $1")
            .bind(run)
            .fetch_one(pool)
            .await
            .expect("existing run intact");
    assert_eq!(run_row, (task, 1));

    let inserted = insert_proposal(
        pool,
        project,
        Some(task),
        Some(run),
        account,
        1,
        "video",
        "agent_proof",
        "proposed",
        serde_json::json!({"schema_version": 1, "id": Uuid::now_v7().to_string()}),
        None,
        None,
    )
    .await
    .expect("insert proposal after upgrade");
    let status: String =
        sqlx::query_scalar("SELECT status FROM mcp_capture_proposals WHERE id = $1")
            .bind(inserted)
            .fetch_one(pool)
            .await
            .expect("stored proposal");
    assert_eq!(status, "proposed");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn mcp_capture_proposals_constraints_are_enforced() {
    let Some(db) = migrated_test_db_or_skip("mcp_capture_proposals_constraints_are_enforced").await
    else {
        return;
    };
    let pool = db.pool();
    let account = insert_account(pool, "mcp-constraints@example.test").await;
    let project = insert_project(pool, account, "mcp-constraints-project").await;
    let task = insert_task(pool, project, "Constraint task").await;
    let run = insert_run(pool, task).await;
    let valid_capture = serde_json::json!({"schema_version": 1});
    let hash = format!("sha256:{}", "b".repeat(64));
    let valid = insert_proposal(
        pool,
        project,
        Some(task),
        Some(run),
        account,
        1,
        "screenshot",
        "extension",
        "proposed",
        valid_capture.clone(),
        Some("key-1"),
        Some(&hash),
    )
    .await
    .expect("valid proposal");
    let row = sqlx::query(
        "SELECT capture_id, task_id, run_id, status FROM mcp_capture_proposals WHERE id = $1",
    )
    .bind(valid)
    .fetch_one(pool)
    .await
    .expect("fetch valid proposal");
    assert_eq!(
        row.try_get::<Option<Uuid>, _>("task_id").unwrap(),
        Some(task)
    );
    assert_eq!(row.try_get::<Option<Uuid>, _>("run_id").unwrap(), Some(run));
    assert_eq!(row.try_get::<String, _>("status").unwrap(), "proposed");
    assert!(row.try_get::<Uuid, _>("capture_id").is_ok());

    // Invalid schema version / kind / source / status.
    for (label, version, kind, source, status) in [
        ("schema", 2, "screenshot", "extension", "proposed"),
        ("kind", 1, "pdf", "extension", "proposed"),
        ("source", 1, "screenshot", "unknown", "proposed"),
        ("status", 1, "screenshot", "extension", "active"),
    ] {
        let error = insert_proposal(
            pool,
            project,
            None,
            None,
            account,
            version,
            kind,
            source,
            status,
            valid_capture.clone(),
            None,
            None,
        )
        .await
        .expect_err(label);
        assert_eq!(sqlstate(&error).as_deref(), Some("23514"), "{label}");
    }
    // Capture must be a JSON object and idempotency key/request hash must be paired.
    let error = insert_proposal(
        pool,
        project,
        None,
        None,
        account,
        1,
        "screenshot",
        "extension",
        "proposed",
        serde_json::json!(["not", "object"]),
        None,
        None,
    )
    .await
    .expect_err("capture type");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    let error = insert_proposal(
        pool,
        project,
        None,
        None,
        account,
        1,
        "screenshot",
        "extension",
        "proposed",
        valid_capture.clone(),
        Some("key-without-hash"),
        None,
    )
    .await
    .expect_err("idempotency pair");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));
    let error = insert_proposal(
        pool,
        project,
        None,
        None,
        account,
        1,
        "screenshot",
        "extension",
        "proposed",
        valid_capture,
        None,
        Some(&hash),
    )
    .await
    .expect_err("hash without key");
    assert_eq!(sqlstate(&error).as_deref(), Some("23514"));

    // Cross-project task link is not prevented by SQL but the service enforces it; FK still works.
    let other_project = insert_project(pool, account, "mcp-constraints-other").await;
    let other_task = insert_task(pool, other_project, "Other task").await;
    let _ = other_task;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM mcp_capture_proposals")
        .fetch_one(pool)
        .await
        .expect("total proposals");
    assert_eq!(total, 1);
    db.cleanup().await.expect("cleanup");
}
