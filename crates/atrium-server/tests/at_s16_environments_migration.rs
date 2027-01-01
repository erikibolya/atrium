//! PostgreSQL upgrade coverage for the environment tables following the deployed 0045
//! schema and the subsequent design, routing and supervisor additions through 0056.

mod support;

use atrium_server::db::migrations;
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};
use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

const DEV_MIGRATION_COUNT: usize = 55;
const ENVIRONMENT_MIGRATION_VERSIONS: std::ops::RangeInclusive<i64> = 57..=66;
const TOTAL_MIGRATION_COUNT: usize = 101;

async fn applied_migrations(pool: &PgPool) -> Vec<(i64, Vec<u8>, bool)> {
    sqlx::query("SELECT version, checksum, success FROM _sqlx_migrations ORDER BY version ASC")
        .fetch_all(pool)
        .await
        .expect("read applied migrations")
        .into_iter()
        .map(|row| {
            (
                row.get::<i64, _>("version"),
                row.get::<Vec<u8>, _>("checksum"),
                row.get::<bool, _>("success"),
            )
        })
        .collect()
}

async fn assert_acceptance_and_design_schema(pool: &PgPool) {
    let acceptance: bool = sqlx::query_scalar(
        "SELECT to_regclass('goal_acceptance_plans') IS NOT NULL
            AND to_regclass('goal_acceptance_reports') IS NOT NULL
            AND to_regclass('goal_check_state') IS NOT NULL
            AND to_regclass('goal_rule_sources') IS NOT NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(acceptance);
    let action_receipts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns WHERE table_schema='public' AND (
            (table_name='design_render_jobs' AND column_name='request_hash') OR
            (table_name='design_generation_idempotency_keys' AND column_name='response_revision') OR
            (table_name='preview_rebuild_idempotency_keys' AND column_name IN
                ('key_hash','request_hash','response_hash','job_id')))",
    )
    .fetch_one(pool)
    .await
    .expect("design request receipt columns");
    assert_eq!(action_receipts, 6);
    let evidence: bool = sqlx::query_scalar(
        "SELECT to_regclass('public.design_implementation_holds') IS NOT NULL
            AND (SELECT count(*) FROM information_schema.columns WHERE table_schema='public'
                AND table_name='runs' AND is_nullable='YES'
                AND column_name IN ('design_review_sha256','design_agent_released_at'))=2
            AND (SELECT count(*) FROM pg_indexes WHERE schemaname='public' AND tablename='runs'
                AND indexname IN ('runs_agent_active_unique_idx','runs_temporary_agent_active_unique_idx')
                AND indexdef LIKE 'CREATE UNIQUE INDEX%design_agent_released_at IS NULL%')=2",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        evidence,
        "missing Design evidence or active assignment guards"
    );
    let dispatch: bool = sqlx::query_scalar(
        "SELECT to_regclass('public.design_dispatch_cursors') IS NOT NULL
            AND to_regclass('public.design_generation_jobs_dispatch_idx') IS NOT NULL",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        dispatch,
        "missing Design dispatch position or ordering index"
    );
    let dependencies: bool = sqlx::query_scalar(
        "SELECT to_regclass('public.open_task_dependencies') IS NOT NULL AND EXISTS(
            SELECT FROM information_schema.columns WHERE table_schema='public'
            AND table_name='worker_commands' AND column_name='dependency_deferred_at'
            AND is_nullable='YES')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(dependencies, "missing dependency admission state");
    let command_availability: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM information_schema.columns WHERE table_schema='public' \
            AND table_name='worker_commands' AND column_name='available_at' \
            AND data_type='timestamp with time zone' AND is_nullable='YES') \
         AND EXISTS(SELECT FROM pg_constraint WHERE conname='runs_failure_reason_check' \
            AND pg_get_constraintdef(oid) LIKE '%verification_unavailable%')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        command_availability,
        "missing command availability or verification reason schema"
    );
}

async fn assert_environment_schema(pool: &PgPool) {
    assert_acceptance_and_design_schema(pool).await;
    for table in [
        "environments",
        "environment_candidates",
        "environment_candidate_tasks",
        "environment_deployments",
        "environment_deployment_events",
        "environment_production_approvals",
        "environment_pending_alpha_deployments",
        "environment_dispatch_claims",
        "environment_secret_bindings",
        "environment_push_observations",
        "confirmed_push_deployments",
        "verified_push_checkouts",
    ] {
        let exists: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
            .bind(format!("public.{table}"))
            .fetch_one(pool)
            .await
            .expect("check table existence");
        assert_eq!(exists.as_deref(), Some(table), "missing table {table}");
    }
    let approval_constraint: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_constraint \
         WHERE conname = 'environments_approval_only_production_check'",
    )
    .fetch_one(pool)
    .await
    .expect("approval policy constraint");
    assert_eq!(approval_constraint, 1);
    let reclassification_trigger: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_trigger \
         WHERE tgname = 'environments_forbid_production_reclassification' \
           AND NOT tgisinternal",
    )
    .fetch_one(pool)
    .await
    .expect("production reclassification trigger");
    assert_eq!(reclassification_trigger, 1);
    let composition_columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_name = 'environment_candidates' \
           AND column_name IN ('request_digest', 'composed_commit_sha', \
                               'composition_tree_sha', 'artifact_digest', 'composition_provider')",
    )
    .fetch_one(pool)
    .await
    .expect("candidate composition columns");
    assert_eq!(composition_columns, 5);
    let composition_index: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_indexes \
         WHERE indexname = 'environment_candidates_request_digest_key'",
    )
    .fetch_one(pool)
    .await
    .expect("candidate request digest index");
    assert_eq!(composition_index, 1);
    let approval_replay_columns: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns \
         WHERE table_name = 'environment_production_approvals' \
           AND column_name = 'idempotency_key'",
    )
    .fetch_one(pool)
    .await
    .expect("production approval replay key column");
    assert_eq!(approval_replay_columns, 1);
    let approval_replay_index: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_indexes \
         WHERE indexname = 'environment_production_approvals_replay_key'",
    )
    .fetch_one(pool)
    .await
    .expect("production approval replay key index");
    assert_eq!(approval_replay_index, 1);
    let checkout_receipts: bool = sqlx::query_scalar(
        "SELECT to_regprocedure('checkout_receipts_match(checkout_sync_jobs)') IS NOT NULL
            AND to_regprocedure('live_worker_leases(timestamptz,interval)') IS NOT NULL
            AND to_regclass('active_worker_updates') IS NOT NULL
            AND to_regclass('audit_checkout_receipts_idx') IS NOT NULL
            AND to_regclass('audit_checkout_origins_idx') IS NOT NULL
            AND pg_get_viewdef('verified_push_checkouts'::regclass) LIKE '%checkout_receipts_match%'",
    )
    .fetch_one(pool)
    .await
    .expect("checkout receipts");
    assert!(checkout_receipts);
    for table in [
        "legacy_import_batches",
        "legacy_id_map",
        "legacy_import_history",
    ] {
        let actual: Option<String> = sqlx::query_scalar("SELECT to_regclass($1)::text")
            .bind(table)
            .fetch_one(pool)
            .await
            .expect("legacy import schema");
        assert_eq!(actual.as_deref(), Some(table));
    }
}

#[tokio::test]
async fn fresh_install_applies_environment_migrations_after_dev_migrations() {
    let Some(db) = migrated_test_db_or_skip("at_s16_fresh_install_environment_migrations").await
    else {
        return;
    };
    let pool = db.pool();
    let applied = applied_migrations(pool).await;
    let versions: Vec<i64> = applied.iter().map(|(version, _, _)| *version).collect();
    assert_eq!(versions, migrations::embedded_versions());
    assert_eq!(versions.len(), TOTAL_MIGRATION_COUNT);
    assert!(
        applied.iter().all(|(_, _, success)| *success),
        "every embedded migration must succeed"
    );
    for version in ENVIRONMENT_MIGRATION_VERSIONS {
        assert!(
            versions.contains(&version),
            "missing environment migration version {version}"
        );
    }
    assert_environment_schema(pool).await;

    // Re-running the embedded migrator on an up-to-date fresh database is a no-op.
    migrations::run(pool)
        .await
        .expect("fresh migrated database must be idempotent");
    assert_eq!(applied_migrations(pool).await, applied);
}

#[tokio::test]
async fn upgrade_from_dev_0056_preserves_checksums_and_applies_environment_migrations() {
    let Some(db) = empty_test_db_or_skip("at_s16_upgrade_from_dev_0056").await else {
        return;
    };
    let pool = db.pool();
    let dev = Migrator::with_migrations(
        migrations::MIGRATOR
            .iter()
            .filter(|m| m.version <= 56)
            .cloned()
            .collect::<Vec<_>>(),
    );
    dev.run(pool).await.expect("apply dev migration set");

    let before = applied_migrations(pool).await;
    let expected_dev: Vec<(i64, Vec<u8>, bool)> = dev
        .iter()
        .map(|migration| (migration.version, migration.checksum.to_vec(), true))
        .collect();
    assert_eq!(before.len(), DEV_MIGRATION_COUNT);
    assert_eq!(before, expected_dev);
    assert_eq!(before.last().map(|(version, _, _)| *version), Some(56));

    // Upgrading must validate existing dev checksums and apply only the additive environment set.
    migrations::run(pool)
        .await
        .expect("upgrade from dev 0056 applies environment migrations");
    let after = applied_migrations(pool).await;
    assert_eq!(after.len(), TOTAL_MIGRATION_COUNT);
    assert_eq!(
        after.iter().map(|(v, _, _)| *v).collect::<Vec<_>>(),
        migrations::embedded_versions()
    );
    assert!(
        after.iter().all(|(_, _, success)| *success),
        "all migrations must succeed after upgrade"
    );
    assert_eq!(
        &after[..DEV_MIGRATION_COUNT],
        before.as_slice(),
        "upgrade must not change dev migration versions or checksums"
    );
    for version in ENVIRONMENT_MIGRATION_VERSIONS {
        assert!(
            after.iter().any(|(applied, _, _)| *applied == version),
            "missing environment migration version {version} after upgrade"
        );
    }
    assert_environment_schema(pool).await;

    // Re-running after upgrade is a no-op and never rewrites checksums.
    migrations::run(pool)
        .await
        .expect("upgraded database must be idempotent");
    assert_eq!(applied_migrations(pool).await, after);
}
