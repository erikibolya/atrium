//! P4-01 migration `0011_artifacts_blob.sql`: upgrade from P2-07 with existing artifact rows,
//! additive columns/indexes/quotas, constraints, backfill and idempotent re-apply.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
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

async fn apply_prior_migrations(pool: &PgPool) {
    for sql in [
        include_str!("../migrations/0001_baseline.sql"),
        include_str!("../migrations/0002_runtime.sql"),
        include_str!("../migrations/0003_artifacts.sql"),
        include_str!("../migrations/0004_worker_protocol.sql"),
        include_str!("../migrations/0005_budgets.sql"),
        include_str!("../migrations/0006_knowledge.sql"),
        include_str!("../migrations/0007_audit_tasks.sql"),
        include_str!("../migrations/0008_mcp.sql"),
        include_str!("../migrations/0009_supervisor.sql"),
        include_str!("../migrations/0010_updates.sql"),
    ] {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .expect("prior migration");
    }
}

async fn seed_base_rows(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, 'p401-migration@example.test', 'P401 Migration')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'P401 Migration', 'p401-migration', $2)")
        .bind(project)
        .bind(account)
        .execute(pool)
        .await
        .expect("project");
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Migration task')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let run = new_id();
    sqlx::query("INSERT INTO runs (id, task_id, attempt_number) VALUES ($1, $2, 1)")
        .bind(run)
        .bind(task)
        .execute(pool)
        .await
        .expect("run");
    let worker = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status) \
         VALUES ($1, 'p401-migration-worker', 'Worker', '0.1.0', 'linux', 'idle')",
    )
    .bind(worker)
    .execute(pool)
    .await
    .expect("worker");
    (account, project, task, run, worker)
}

#[allow(clippy::too_many_arguments)]
async fn insert_p2_artifact(
    pool: &PgPool,
    project: Uuid,
    task: Option<Uuid>,
    run: Option<Uuid>,
    account: Uuid,
    filename: &str,
    mime: &str,
    byte: char,
) -> Uuid {
    let id = new_id();
    let hex = byte.to_string().repeat(64);
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, task_id, run_id, uploaded_by, filename, mime, \
         size_bytes, sha256, storage_key, kind, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 3, $8, $9, 'log', now())",
    )
    .bind(id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(account)
    .bind(filename)
    .bind(mime)
    .bind(format!("sha256:{hex}"))
    .bind(format!("sha256/{}/{}/{hex}", &hex[0..2], &hex[2..4]))
    .execute(pool)
    .await
    .expect("insert p2 artifact");
    id
}

#[tokio::test]
async fn artifacts_blob_migration_upgrades_p2_rows_and_is_idempotent() {
    let Some(db) =
        empty_test_db_or_skip("artifacts_blob_migration_upgrades_p2_rows_and_is_idempotent").await
    else {
        return;
    };
    let pool = db.pool();
    apply_prior_migrations(pool).await;
    let (account, project, task, run, worker) = seed_base_rows(pool).await;
    let run_artifact = insert_p2_artifact(
        pool,
        project,
        Some(task),
        Some(run),
        account,
        "run-evidence.txt",
        "text/plain",
        'a',
    )
    .await;
    let svg_artifact = insert_p2_artifact(
        pool,
        project,
        None,
        None,
        account,
        "diagram.svg",
        "image/svg+xml",
        'b',
    )
    .await;

    sqlx::raw_sql(include_str!("../migrations/0011_artifacts_blob.sql"))
        .execute(pool)
        .await
        .expect("apply 0011");

    let columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'artifacts'",
    )
    .fetch_all(pool)
    .await
    .expect("columns")
    .into_iter()
    .collect();
    for column in [
        "id",
        "project_id",
        "task_id",
        "run_id",
        "uploaded_by",
        "filename",
        "mime",
        "size_bytes",
        "sha256",
        "storage_key",
        "kind",
        "created_at",
        "deleted_at",
        "source",
        "worker_id",
        "worker_command_id",
        "retention_until",
        "purged_at",
        "deleted_by",
        "active_content",
        "security_flags",
        "metadata",
        "revision",
        "updated_at",
        "gc_attempts",
        "last_gc_at",
    ] {
        assert!(
            columns.contains(column),
            "missing artifacts column {column}"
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
        "artifacts_project_created_idx",
        "artifacts_run_created_idx",
        "artifacts_task_created_idx",
        "artifacts_sha256_idx",
        "artifacts_project_active_created_idx",
        "artifacts_retention_idx",
        "artifacts_soft_deleted_idx",
        "artifacts_purged_idx",
        "artifacts_project_purged_idx",
        "artifacts_worker_command_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }
    let constraints: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT conname::text FROM pg_constraint WHERE conrelid = 'artifacts'::regclass",
    )
    .fetch_all(pool)
    .await
    .expect("constraints")
    .into_iter()
    .collect();
    for constraint in [
        "artifacts_source_check",
        "artifacts_revision_check",
        "artifacts_gc_attempts_check",
        "artifacts_security_flags_check",
        "artifacts_metadata_check",
    ] {
        assert!(
            constraints.contains(constraint),
            "missing constraint {constraint}"
        );
    }
    let quota_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.project_artifact_quotas')::text")
            .fetch_one(pool)
            .await
            .expect("quota table");
    assert!(quota_table.is_some());

    // Existing P2 rows and values survive; additive columns are backfilled deterministically.
    let (filename, mime, source, active, revision, gc_attempts, updated_at_null): (
        String,
        String,
        String,
        bool,
        i64,
        i32,
        bool,
    ) = sqlx::query_as(
        "SELECT filename, mime, source, active_content, revision, gc_attempts, \
                updated_at IS NULL FROM artifacts WHERE id = $1",
    )
    .bind(run_artifact)
    .fetch_one(pool)
    .await
    .expect("run artifact");
    assert_eq!(filename, "run-evidence.txt");
    assert_eq!(mime, "text/plain");
    assert_eq!(source, "run");
    assert!(!active);
    assert_eq!(revision, 1);
    assert_eq!(gc_attempts, 0);
    assert!(!updated_at_null);
    let (svg_source, svg_active): (String, bool) =
        sqlx::query_as("SELECT source, active_content FROM artifacts WHERE id = $1")
            .bind(svg_artifact)
            .fetch_one(pool)
            .await
            .expect("svg artifact");
    assert_eq!(svg_source, "upload");
    assert!(svg_active);

    // Old P2-shaped inserts keep working with safe defaults.
    let legacy_insert = insert_p2_artifact(
        pool,
        project,
        Some(task),
        Some(run),
        account,
        "legacy.txt",
        "text/plain",
        'c',
    )
    .await;
    let legacy_source: String = sqlx::query_scalar("SELECT source FROM artifacts WHERE id = $1")
        .bind(legacy_insert)
        .fetch_one(pool)
        .await
        .expect("legacy row");
    assert_eq!(legacy_source, "upload");

    // Constraint enforcement for new fields.
    let hex = "d".repeat(64);
    let invalid_cases = [
        (
            "bad source",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key, source) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4, 'Bad Source')",
        ),
        (
            "zero revision",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key, revision) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4, 0)",
        ),
        (
            "negative gc attempts",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key, gc_attempts) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4, -1)",
        ),
        (
            "non-object metadata",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key, metadata) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4, '[]'::jsonb)",
        ),
        (
            "non-object security_flags",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key, security_flags) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4, '[]'::jsonb)",
        ),
    ];
    for (label, sql) in invalid_cases {
        let error = sqlx::query(sql)
            .bind(new_id())
            .bind(project)
            .bind(format!("sha256:{hex}"))
            .bind(format!("sha256/dd/dd/{hex}"))
            .execute(pool)
            .await
            .expect_err(label);
        assert_eq!(
            sqlstate(&error).as_deref(),
            Some("23514"),
            "{label}: {error}"
        );
    }
    let fk_error = sqlx::query(
        "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key, worker_id) \
         VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4, $5)",
    )
    .bind(new_id())
    .bind(project)
    .bind(format!("sha256:{hex}"))
    .bind(format!("sha256/dd/dd/{hex}"))
    .bind(new_id())
    .execute(pool)
    .await
    .expect_err("bad worker FK");
    assert_eq!(sqlstate(&fk_error).as_deref(), Some("23503"));
    let bad_quota =
        sqlx::query("INSERT INTO project_artifact_quotas (project_id, max_bytes) VALUES ($1, -1)")
            .bind(project)
            .execute(pool)
            .await
            .expect_err("negative quota");
    assert_eq!(sqlstate(&bad_quota).as_deref(), Some("23514"));

    // Worker binding and quota override rows persist; raw re-apply is idempotent.
    sqlx::query(
        "INSERT INTO project_artifact_quotas (project_id, max_bytes, max_count) VALUES ($1, 1024, 2)",
    )
    .bind(project)
    .execute(pool)
    .await
    .expect("quota row");
    sqlx::query("UPDATE artifacts SET worker_id = $2 WHERE id = $1")
        .bind(run_artifact)
        .bind(worker)
        .execute(pool)
        .await
        .expect("link worker");
    sqlx::raw_sql(include_str!("../migrations/0011_artifacts_blob.sql"))
        .execute(pool)
        .await
        .expect("re-apply 0011");
    let artifact_count: i64 = sqlx::query_scalar("SELECT count(*) FROM artifacts")
        .fetch_one(pool)
        .await
        .expect("count");
    assert_eq!(artifact_count, 3);
    let quota: (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT max_bytes, max_count FROM project_artifact_quotas WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("quota kept");
    assert_eq!(quota, (Some(1024), Some(2)));
    let worker_still_linked: Option<Uuid> =
        sqlx::query_scalar("SELECT worker_id FROM artifacts WHERE id = $1")
            .bind(run_artifact)
            .fetch_one(pool)
            .await
            .expect("worker kept");
    assert_eq!(worker_still_linked, Some(worker));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifacts_blob_migration_is_embedded_and_rerunnable() {
    let Some(db) =
        migrated_test_db_or_skip("artifacts_blob_migration_is_embedded_and_rerunnable").await
    else {
        return;
    };
    let pool = db.pool();
    let embedded = migrations::embedded_versions();
    assert!(embedded.contains(&11));
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations");
    assert_eq!(applied.len(), embedded.len());
    let row = applied
        .iter()
        .find(|row| row.0 == 11)
        .expect("0011 applied");
    assert!(row.1);
    assert_eq!(row.2, "artifacts blob");
    db.run_migrations().await.expect("idempotent rerun");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations again");
    assert_eq!(applied_again, applied);
    let quota_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.project_artifact_quotas')::text")
            .fetch_one(pool)
            .await
            .expect("quota table");
    assert!(quota_table.is_some());
    db.cleanup().await.expect("cleanup");
}
