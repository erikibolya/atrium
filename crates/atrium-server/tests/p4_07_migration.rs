//! P4-07 migration test: clean apply, idempotent 0015 replay and preview rebuild job schema.

#![allow(clippy::too_many_lines)]

mod support;

use atrium_server::db::migrations;
use sqlx::Row;

use support::db::migrated_test_db_or_skip;

const PREVIEW_MIGRATION_SQL: &str = include_str!("../migrations/0015_preview.sql");

#[tokio::test]
async fn preview_migration_clean_rerun_and_indexes() {
    let Some(db) = migrated_test_db_or_skip("preview_migration_clean_rerun_and_indexes").await
    else {
        return;
    };
    let versions = migrations::embedded_versions();
    assert!(
        versions.contains(&15),
        "0015_preview must be embedded in the migrator"
    );
    sqlx::raw_sql(PREVIEW_MIGRATION_SQL)
        .execute(db.pool())
        .await
        .expect("rerun 0015_preview must be idempotent");
    migrations::run(db.pool()).await.expect("migrator rerun");

    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_name = 'preview_rebuild_jobs' ORDER BY ordinal_position",
    )
    .fetch_all(db.pool())
    .await
    .expect("columns");
    for required in [
        "id",
        "project_id",
        "study_id",
        "variant_id",
        "design_render_job_id",
        "command_id",
        "state",
        "trigger",
        "attempt",
        "max_attempts",
        "idempotency_key",
        "original_artifacts",
        "rebuilt_artifacts",
        "provenance",
        "attempt_history",
        "failure_class",
        "failure_code",
        "next_attempt_at",
        "created_by",
    ] {
        assert!(
            columns.iter().any(|column| column == required),
            "missing preview_rebuild_jobs.{required}"
        );
    }
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexname::text FROM pg_indexes WHERE tablename = 'preview_rebuild_jobs' \
         ORDER BY indexname",
    )
    .fetch_all(db.pool())
    .await
    .expect("indexes");
    for required in [
        "preview_rebuild_jobs_active_variant_idx",
        "preview_rebuild_jobs_idempotency_key_key",
        "preview_rebuild_jobs_design_job_idx",
    ] {
        assert!(
            indexes.iter().any(|index| index == required),
            "missing index {required}"
        );
    }
    // Check the state/trigger constraints exist.
    let row = sqlx::query(
        "SELECT count(*) AS count FROM pg_constraint \
         WHERE conrelid = 'preview_rebuild_jobs'::regclass AND contype = 'c'",
    )
    .fetch_one(db.pool())
    .await
    .expect("constraints");
    let count: i64 = row.get("count");
    assert!(count >= 4, "expected preview rebuild check constraints");

    db.cleanup().await.expect("cleanup");
}
