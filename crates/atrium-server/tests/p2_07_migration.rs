//! P2-07 migration `0003_artifacts.sql`: clean apply, upgrade from the P2-01 runtime schema with
//! existing data, constraints/indexes and idempotent rerun.

#![allow(clippy::too_many_lines, clippy::type_complexity)]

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

async fn insert_base_rows(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, 'migration207@example.test', 'Migration User')",
    )
    .bind(account)
    .execute(pool)
    .await
    .expect("account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Migration Project', 'migration-project', $2)")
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
    (account, project, task, run)
}

async fn insert_valid_artifact(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    account: Uuid,
) -> Uuid {
    let id = new_id();
    let hex = "a".repeat(64);
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, task_id, run_id, uploaded_by, filename, mime, \
         size_bytes, sha256, storage_key, kind, created_at) \
         VALUES ($1, $2, $3, $4, $5, 'evidence.txt', 'text/plain', 3, $6, $7, 'log', now())",
    )
    .bind(id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(account)
    .bind(format!("sha256:{hex}"))
    .bind(format!("sha256/aa/aa/{hex}"))
    .execute(pool)
    .await
    .expect("insert artifact");
    id
}

#[tokio::test]
async fn artifacts_migration_applies_cleanly_with_constraints_and_indexes() {
    let Some(db) = migrated_test_db_or_skip(
        "artifacts_migration_applies_cleanly_with_constraints_and_indexes",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations");
    let embedded = migrations::embedded_versions();
    assert_eq!(applied.len(), embedded.len());
    assert!(embedded.starts_with(&[1, 2, 3]));
    assert_eq!(applied[2].0, 3);
    assert!(applied[2].1);
    assert_eq!(applied[2].2, "artifacts");

    db.run_migrations().await.expect("idempotent rerun");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations again");
    assert_eq!(applied_again, applied);

    let columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'artifacts'",
    )
    .fetch_all(pool)
    .await
    .expect("artifact columns")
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
    ] {
        assert!(
            columns.contains(column),
            "missing artifacts column {column}"
        );
    }
    let indexes: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public' AND tablename = 'artifacts'",
    )
    .fetch_all(pool)
    .await
    .expect("artifact indexes")
    .into_iter()
    .collect();
    for index in [
        "artifacts_pkey",
        "artifacts_project_created_idx",
        "artifacts_run_created_idx",
        "artifacts_task_created_idx",
        "artifacts_sha256_idx",
        "artifacts_uploaded_by_idx",
        "artifacts_deleted_at_idx",
    ] {
        assert!(indexes.contains(index), "missing artifacts index {index}");
    }

    let (account, project, task, run) = insert_base_rows(pool).await;
    let artifact = insert_valid_artifact(pool, project, task, run, account).await;
    let stored: (String, String, String) =
        sqlx::query_as("SELECT filename, mime, storage_key FROM artifacts WHERE id = $1")
            .bind(artifact)
            .fetch_one(pool)
            .await
            .expect("stored artifact");
    assert_eq!(stored.0, "evidence.txt");
    assert_eq!(stored.1, "text/plain");

    // CHECK constraints reject unsafe/oversized metadata.
    let hex = "b".repeat(64);
    let invalid_cases: Vec<(&str, &'static str, Vec<(&'static str, String)>)> = vec![
        (
            "empty filename",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
             VALUES ($1, $2, '  ', 'text/plain', 0, $3, $4)",
            vec![
                ("sha", format!("sha256:{hex}")),
                ("key", format!("sha256/bb/bb/{hex}")),
            ],
        ),
        (
            "bad mime",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
             VALUES ($1, $2, 'ok.txt', 'not a mime', 0, $3, $4)",
            vec![
                ("sha", format!("sha256:{hex}")),
                ("key", format!("sha256/bb/bb/{hex}")),
            ],
        ),
        (
            "bad sha",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, 'sha256:short', $3)",
            vec![("key", format!("sha256/bb/bb/{hex}"))],
        ),
        (
            "path traversal storage key",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, '../escape')",
            vec![("sha", format!("sha256:{hex}"))],
        ),
        (
            "negative size",
            "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
             VALUES ($1, $2, 'ok.txt', 'text/plain', -1, $3, $4)",
            vec![
                ("sha", format!("sha256:{hex}")),
                ("key", format!("sha256/bb/bb/{hex}")),
            ],
        ),
    ];
    for (label, sql, binds) in invalid_cases {
        let mut query = sqlx::query(sql).bind(new_id()).bind(project);
        for (_, value) in &binds {
            query = query.bind(value);
        }
        let error = query.execute(pool).await.expect_err(label);
        assert_eq!(
            sqlstate(&error).as_deref(),
            Some("23514"),
            "{label}: {error}"
        );
    }
    let fk_error = sqlx::query(
        "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, storage_key) \
         VALUES ($1, $2, 'ok.txt', 'text/plain', 0, $3, $4)",
    )
    .bind(new_id())
    .bind(new_id())
    .bind(format!("sha256:{hex}"))
    .bind(format!("sha256/bb/bb/{hex}"))
    .execute(pool)
    .await
    .expect_err("missing project FK");
    assert_eq!(sqlstate(&fk_error).as_deref(), Some("23503"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn artifacts_migration_upgrades_runtime_schema_with_existing_data() {
    let Some(db) =
        empty_test_db_or_skip("artifacts_migration_upgrades_runtime_schema_with_existing_data")
            .await
    else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("apply baseline SQL");
    sqlx::raw_sql(include_str!("../migrations/0002_runtime.sql"))
        .execute(pool)
        .await
        .expect("apply runtime SQL");
    let before: Option<String> = sqlx::query_scalar("SELECT to_regclass('public.artifacts')::text")
        .fetch_one(pool)
        .await
        .expect("to_regclass");
    assert!(before.is_none());
    let (account, project, task, run) = insert_base_rows(pool).await;

    sqlx::raw_sql(include_str!("../migrations/0003_artifacts.sql"))
        .execute(pool)
        .await
        .expect("apply artifacts SQL");
    let after: Option<String> = sqlx::query_scalar("SELECT to_regclass('public.artifacts')::text")
        .fetch_one(pool)
        .await
        .expect("to_regclass after");
    assert!(after.is_some());

    // Existing runtime rows remain intact and artifacts can link to them.
    let task_title: String = sqlx::query_scalar("SELECT title FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(task_title, "Migration task");
    let run_attempt: i32 = sqlx::query_scalar("SELECT attempt_number FROM runs WHERE id = $1")
        .bind(run)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(run_attempt, 1);
    let artifact = insert_valid_artifact(pool, project, task, run, account).await;
    let linked: Option<Uuid> = sqlx::query_scalar("SELECT run_id FROM artifacts WHERE id = $1")
        .bind(artifact)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(linked, Some(run));

    db.cleanup().await.expect("cleanup");
}
