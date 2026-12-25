//! P3-06 migration `0007_audit_tasks.sql`: clean apply after prior migrations, upgrade from 0006
//! with existing projects/tasks/runs, idempotent re-apply, table/index/trigger checks, project
//! consistency constraints, caps checks, immutability/append-only triggers and idempotency table.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn new_id() -> Uuid {
    Uuid::now_v7()
}

fn sqlstate(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => {
            database_error.code().map(std::borrow::Cow::into_owned)
        }
        _ => None,
    }
}

async fn insert_account(pool: &PgPool, email: &str) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role) \
         VALUES ($1, $2, 'Audit Migration User', 'member')",
    )
    .bind(id)
    .bind(email)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn insert_project(pool: &PgPool, created_by: Uuid, slug: &str) -> Uuid {
    let id = new_id();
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

async fn insert_task(pool: &PgPool, project: Uuid, kind: &str, title: &str) -> Uuid {
    let id = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title, kind) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(project)
        .bind(title)
        .bind(kind)
        .execute(pool)
        .await
        .expect("insert task");
    id
}

async fn insert_run(pool: &PgPool, task: Uuid, attempt: i32) -> Uuid {
    let id = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, $3, 'succeeded')",
    )
    .bind(id)
    .bind(task)
    .bind(attempt)
    .execute(pool)
    .await
    .expect("insert run");
    id
}

fn report_findings() -> serde_json::Value {
    json!([
        {
            "finding_key": "missing-auth-check",
            "severity": "high",
            "title": "Missing auth check",
            "description": "Handler skips authorization.",
            "evidence_refs": ["src/auth.rs:10"],
            "recommended_remediation": "Add authorization check."
        }
    ])
}

async fn insert_report(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    summary: &str,
) -> Result<Uuid, sqlx::Error> {
    let id = new_id();
    let scope = json!({"description": "Repository audit", "paths": ["src/"]});
    sqlx::query(
        "INSERT INTO audit_reports \
            (id, project_id, task_id, run_id, schema_version, summary, scope, findings, \
             content_bytes, redaction, artifact_refs, created_at) \
         VALUES ($1, $2, $3, $4, 1, $5, $6, $7, 512, '{\"redacted\":false,\"redacted_fields\":0}'::jsonb, \
                 '[]'::jsonb, now())",
    )
    .bind(id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(summary)
    .bind(scope)
    .bind(report_findings())
    .execute(pool)
    .await?;
    Ok(id)
}

#[tokio::test]
async fn audit_migration_applies_cleanly_and_reruns_idempotently() {
    let Some(db) =
        migrated_test_db_or_skip("audit_migration_applies_cleanly_and_reruns_idempotently").await
    else {
        return;
    };
    let pool = db.pool();
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations");
    let embedded = migrations::embedded_versions();
    assert_eq!(applied.len(), embedded.len());
    assert!(embedded.starts_with(&[1, 2, 3, 4, 5, 6, 7]));
    let audit_migration = applied.iter().find(|row| row.0 == 7).expect("0007 applied");
    assert!(audit_migration.1);
    assert_eq!(audit_migration.2, "audit tasks");

    db.run_migrations().await.expect("migrator rerun no-op");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations again");
    assert_eq!(applied_again, applied);

    let tables: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'",
    )
    .fetch_all(pool)
    .await
    .expect("tables")
    .into_iter()
    .collect();
    for table in [
        "audit_reports",
        "audit_remediation_links",
        "audit_idempotency_keys",
    ] {
        assert!(tables.contains(table), "missing table {table}");
    }

    let report_columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'audit_reports'",
    )
    .fetch_all(pool)
    .await
    .expect("audit_reports columns")
    .into_iter()
    .collect();
    for column in [
        "id",
        "project_id",
        "task_id",
        "run_id",
        "schema_version",
        "summary",
        "scope",
        "findings",
        "content_bytes",
        "redaction",
        "artifact_refs",
        "created_at",
    ] {
        assert!(
            report_columns.contains(column),
            "missing audit_reports.{column}"
        );
    }
    let link_columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'audit_remediation_links'",
    )
    .fetch_all(pool)
    .await
    .expect("links columns")
    .into_iter()
    .collect();
    for column in [
        "report_id",
        "finding_key",
        "remediation_task_id",
        "created_at",
    ] {
        assert!(
            link_columns.contains(column),
            "missing audit_remediation_links.{column}"
        );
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
        "audit_reports_run_id_key",
        "audit_reports_project_created_idx",
        "audit_reports_project_task_created_idx",
        "audit_reports_task_created_idx",
        "audit_reports_created_at_idx",
        "audit_remediation_links_report_task_key",
        "audit_remediation_links_task_idx",
        "audit_remediation_links_report_created_idx",
        "audit_idempotency_created_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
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
        "audit_reports_validate_consistency",
        "audit_reports_forbid_mutation",
        "audit_reports_forbid_truncate",
        "audit_remediation_links_validate_consistency",
        "audit_remediation_links_forbid_mutation",
        "audit_remediation_links_forbid_truncate",
    ] {
        assert!(triggers.contains(trigger), "missing trigger {trigger}");
    }

    // Raw re-application of 0007 over existing schema is idempotent and preserves rows.
    let account = insert_account(pool, "rerun-audit@example.test").await;
    let project = insert_project(pool, account, "audit-rerun").await;
    let task = insert_task(pool, project, "audit", "Audit task").await;
    let run = insert_run(pool, task, 1).await;
    let report = insert_report(pool, project, task, run, "Clean audit summary")
        .await
        .expect("insert report");
    sqlx::raw_sql(include_str!("../migrations/0007_audit_tasks.sql"))
        .execute(pool)
        .await
        .expect("reapply 0007");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_reports WHERE id = $1")
        .bind(report)
        .fetch_one(pool)
        .await
        .expect("report preserved");
    assert_eq!(count, 1);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn audit_migration_upgrades_0006_database_with_existing_rows_and_constraints() {
    let Some(db) = empty_test_db_or_skip(
        "audit_migration_upgrades_0006_database_with_existing_rows_and_constraints",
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
    let account = insert_account(pool, "upgrade-audit@example.test").await;
    let project = insert_project(pool, account, "audit-upgrade").await;
    let other_project = insert_project(pool, account, "audit-upgrade-other").await;
    let audit_task = insert_task(pool, project, "audit", "Existing audit task").await;
    let implementation_task = insert_task(
        pool,
        project,
        "implementation",
        "Existing implementation task",
    )
    .await;
    let implementation_run = insert_run(pool, implementation_task, 1).await;
    let audit_run = insert_run(pool, audit_task, 1).await;

    let before: Option<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_name = 'audit_reports'",
    )
    .fetch_optional(pool)
    .await
    .expect("table before");
    assert!(before.is_none());

    sqlx::raw_sql(include_str!("../migrations/0007_audit_tasks.sql"))
        .execute(pool)
        .await
        .expect("apply 0007");

    // Valid report insertion works for an existing audit task/run.
    let report = insert_report(
        pool,
        project,
        audit_task,
        audit_run,
        "Existing audit summary",
    )
    .await
    .expect("insert valid report");

    // Report consistency: non-audit task, wrong project, wrong run are rejected by the trigger.
    let wrong_kind = insert_report(
        pool,
        project,
        implementation_task,
        implementation_run,
        "Wrong kind",
    )
    .await
    .expect_err("non-audit task rejected");
    assert_eq!(sqlstate(&wrong_kind).as_deref(), Some("23514"));
    let other_run = insert_run(pool, audit_task, 2).await;
    let wrong_project = insert_report(pool, other_project, audit_task, other_run, "Wrong project")
        .await
        .expect_err("wrong project rejected");
    assert_eq!(sqlstate(&wrong_project).as_deref(), Some("23514"));
    let wrong_run_task = insert_report(
        pool,
        project,
        implementation_task,
        audit_run,
        "Mismatched run",
    )
    .await
    .expect_err("mismatched task/run rejected");
    assert_eq!(sqlstate(&wrong_run_task).as_deref(), Some("23514"));
    let missing_run = insert_report(pool, project, audit_task, new_id(), "Missing run")
        .await
        .expect_err("missing run rejected");
    assert_eq!(sqlstate(&missing_run).as_deref(), Some("23514"));

    // Unique one report per run.
    let duplicate = insert_report(pool, project, audit_task, audit_run, "Duplicate run")
        .await
        .expect_err("duplicate report per run");
    assert_eq!(sqlstate(&duplicate).as_deref(), Some("23505"));

    // Caps constraints: empty summary, findings array/size, content bytes, invalid json shapes.
    let empty_summary = insert_report(pool, project, audit_task, audit_run, "   ")
        .await
        .expect_err("empty summary");
    assert_eq!(sqlstate(&empty_summary).as_deref(), Some("23514"));
    for (column, sql) in [
        (
            "findings_type",
            "UPDATE audit_reports SET findings = '{}'::jsonb WHERE id = $1",
        ),
        (
            "content_bytes",
            "UPDATE audit_reports SET content_bytes = 70000 WHERE id = $1",
        ),
        (
            "scope_type",
            "UPDATE audit_reports SET scope = '[]'::jsonb WHERE id = $1",
        ),
    ] {
        let error = sqlx::query(sql)
            .bind(report)
            .execute(pool)
            .await
            .expect_err(column);
        assert_eq!(sqlstate(&error).as_deref(), Some("42501"), "{column}");
    }
    // Direct insert violating content_bytes cap is a check constraint (23514).
    let too_big = sqlx::query(
        "INSERT INTO audit_reports \
            (id, project_id, task_id, run_id, summary, scope, findings, content_bytes) \
         VALUES ($1, $2, $3, $4, 'Too big', '{}'::jsonb, '[]'::jsonb, 70000)",
    )
    .bind(new_id())
    .bind(project)
    .bind(audit_task)
    .bind(audit_run)
    .execute(pool)
    .await
    .expect_err("content bytes cap");
    assert_eq!(sqlstate(&too_big).as_deref(), Some("23514"));

    // Report rows are immutable (UPDATE/DELETE/TRUNCATE rejected).
    let update = sqlx::query("UPDATE audit_reports SET summary = 'tampered' WHERE id = $1")
        .bind(report)
        .execute(pool)
        .await
        .expect_err("update report");
    assert_eq!(sqlstate(&update).as_deref(), Some("42501"));
    let delete = sqlx::query("DELETE FROM audit_reports WHERE id = $1")
        .bind(report)
        .execute(pool)
        .await
        .expect_err("delete report");
    assert_eq!(sqlstate(&delete).as_deref(), Some("42501"));
    let truncate = sqlx::query("TRUNCATE TABLE audit_reports CASCADE")
        .execute(pool)
        .await
        .expect_err("truncate report");
    assert!(matches!(
        sqlstate(&truncate).as_deref(),
        Some("42501" | "0A000")
    ));

    // Remediation links: valid insert, unique (report_id, finding_key), project/kind/finding
    // consistency and append-only triggers.
    let link_insert = |task_id: Uuid, finding_key: &str, report_id: Uuid| {
        let pool = pool.clone();
        let finding_key = finding_key.to_owned();
        async move {
            sqlx::query(
                "INSERT INTO audit_remediation_links \
                    (report_id, finding_key, remediation_task_id, created_at) \
                 VALUES ($1, $2, $3, now())",
            )
            .bind(report_id)
            .bind(finding_key)
            .bind(task_id)
            .execute(&pool)
            .await
        }
    };
    link_insert(implementation_task, "missing-auth-check", report)
        .await
        .expect("valid link");
    let duplicate_link = link_insert(implementation_task, "missing-auth-check", report)
        .await
        .expect_err("duplicate finding link");
    assert_eq!(sqlstate(&duplicate_link).as_deref(), Some("23505"));
    let other_task_other_project =
        insert_task(pool, other_project, "implementation", "Cross task").await;
    let cross_project_link = link_insert(other_task_other_project, "missing-auth-check", report)
        .await
        .expect_err("cross-project link");
    assert_eq!(sqlstate(&cross_project_link).as_deref(), Some("23514"));
    let cross_project_task =
        insert_task(pool, project, "implementation", "Same project task").await;
    let wrong_kind_link = link_insert(audit_task, "missing-auth-check", report)
        .await
        .expect_err("audit task as remediation");
    assert_eq!(sqlstate(&wrong_kind_link).as_deref(), Some("23514"));
    let unknown_key_link = link_insert(cross_project_task, "unknown-finding", report)
        .await
        .expect_err("unknown finding key link");
    assert_eq!(sqlstate(&unknown_key_link).as_deref(), Some("23514"));
    let missing_report_link = link_insert(cross_project_task, "missing-auth-check", new_id())
        .await
        .expect_err("missing report link");
    assert_eq!(sqlstate(&missing_report_link).as_deref(), Some("23503"));

    let link_update = sqlx::query(
        "UPDATE audit_remediation_links SET finding_key = 'other' WHERE report_id = $1",
    )
    .bind(report)
    .execute(pool)
    .await
    .expect_err("update link");
    assert_eq!(sqlstate(&link_update).as_deref(), Some("42501"));
    let link_delete = sqlx::query("DELETE FROM audit_remediation_links WHERE report_id = $1")
        .bind(report)
        .execute(pool)
        .await
        .expect_err("delete link");
    assert_eq!(sqlstate(&link_delete).as_deref(), Some("42501"));
    let link_truncate = sqlx::query("TRUNCATE TABLE audit_remediation_links")
        .execute(pool)
        .await
        .expect_err("truncate links");
    assert!(matches!(
        sqlstate(&link_truncate).as_deref(),
        Some("42501" | "0A000")
    ));

    // Idempotency table check constraint.
    let bad_idem = sqlx::query(
        "INSERT INTO audit_idempotency_keys \
            (actor_key, route, idempotency_key, request_hash, response_status, response_body) \
         VALUES ('user:1', 'route', 'key', $1, 200, NULL)",
    )
    .bind(format!("sha256:{}", "a".repeat(64)))
    .execute(pool)
    .await
    .expect_err("idempotency completion pair check");
    assert_eq!(sqlstate(&bad_idem).as_deref(), Some("23514"));
    sqlx::query(
        "INSERT INTO audit_idempotency_keys \
            (actor_key, route, idempotency_key, request_hash, response_status, response_body) \
         VALUES ('user:1', 'route', 'key', $1, 200, '{\"ok\":true}'::jsonb)",
    )
    .bind(format!("sha256:{}", "b".repeat(64)))
    .execute(pool)
    .await
    .expect("valid idempotency row");

    // Verify report row survived rejected mutations.
    let summary: String = sqlx::query_scalar("SELECT summary FROM audit_reports WHERE id = $1")
        .bind(report)
        .fetch_one(pool)
        .await
        .expect("report summary");
    assert_eq!(summary, "Existing audit summary");
    db.cleanup().await.expect("cleanup");
}
