//! P3-09 stale-build persistence/event/audit/read snapshot, expected-platform config validation
//! and migration 0010 clean apply/upgrade/rerun tests against real PostgreSQL.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::unreadable_literal
)]

mod p3_09_support;
mod support;

use std::collections::BTreeSet;

use atrium_contracts::renderer::RendererAdapter;
use atrium_contracts::updates::{
    Freshness, PlatformExpectation, StaleReasonCode, WorkerBuildReport,
};
use atrium_server::db::migrations;
use atrium_server::updates::stale::{
    EXPECTED_COMMIT_ENV, EXPECTED_RENDERERS_ENV, EXPECTED_VERSION_ENV, ExpectedConfigError,
    StaleBuildService, platform_expectation_from_lookup, validate_expected_platform,
};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p3_09_support::{
    EXPECTED_COMMIT, TARGET_VERSION, fixture_renderers, fixture_renderers_json, seed_account,
    seed_project, seed_worker,
};
use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("timestamp")
}

fn expectation() -> PlatformExpectation {
    PlatformExpectation {
        expected_version: Some(TARGET_VERSION.to_owned()),
        expected_commit: Some(EXPECTED_COMMIT.to_owned()),
        expected_renderers: fixture_renderers(),
    }
}

async fn event_count(pool: &PgPool, worker_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'worker.stale_build' AND worker_id = $1",
    )
    .bind(worker_id)
    .fetch_one(pool)
    .await
    .expect("event count")
}

async fn audit_count(pool: &PgPool, worker_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'worker.stale_build' AND target_id = $1",
    )
    .bind(worker_id)
    .fetch_one(pool)
    .await
    .expect("audit count")
}

#[test]
fn server_rejects_invalid_expected_platform_at_startup_without_echoing_values() {
    use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
    for field in [
        EXPECTED_COMMIT_ENV,
        EXPECTED_RENDERERS_ENV,
        EXPECTED_VERSION_ENV,
    ] {
        let value = "not-a-valid-setting";
        let config = ServerConfig::from_lookup(|name| {
            if name == DATABASE_URL_ENV {
                Some("postgres://localhost/test".to_owned())
            } else if name == field {
                Some(value.to_owned())
            } else {
                None
            }
        });
        let msg = config.expect_err(field).to_string();
        assert!(msg.contains(field));
        assert!(!msg.contains(value));
    }
}

#[test]
fn renderer_expectations_need_bounded_unambiguous_versions_and_protocols() {
    for (version, protocols) in [
        ("bad-version", vec![1]),
        ("0.1.0", vec![1, 1]),
        ("0.1.0", (1..=200).collect()),
    ] {
        let raw = serde_json::json!([{"name":"static-html","adapter_version":version,"protocol_versions":protocols}]);
        assert_eq!(
            platform_expectation_from_lookup(None, |name| (name == EXPECTED_RENDERERS_ENV)
                .then(|| raw.to_string())),
            Err(ExpectedConfigError::InvalidRenderers)
        );
    }
}

#[test]
fn expected_platform_config_validation_and_stale_policy() {
    let lookup = |name: &str| match name {
        EXPECTED_COMMIT_ENV => Some("abc1234def".to_owned()),
        EXPECTED_VERSION_ENV => Some("0.2.0".to_owned()),
        EXPECTED_RENDERERS_ENV => {
            Some(serde_json::to_string(&fixture_renderers()).expect("renderers json"))
        }
        _ => None,
    };
    let parsed = platform_expectation_from_lookup(None, lookup).expect("valid expectation");
    assert_eq!(parsed.expected_commit.as_deref(), Some("abc1234def"));
    assert_eq!(parsed.expected_version.as_deref(), Some("0.2.0"));
    assert_eq!(parsed.expected_renderers.len(), 3);
    assert!(parsed.is_configured());

    assert_eq!(
        platform_expectation_from_lookup(None, |name| {
            (name == EXPECTED_COMMIT_ENV).then(|| "not-hex!".to_owned())
        })
        .expect_err("bad commit"),
        ExpectedConfigError::InvalidCommit
    );
    assert_eq!(
        platform_expectation_from_lookup(None, |name| {
            (name == EXPECTED_VERSION_ENV).then(|| "not-semver".to_owned())
        })
        .expect_err("bad version"),
        ExpectedConfigError::InvalidVersion
    );
    assert_eq!(
        platform_expectation_from_lookup(None, |name| {
            (name == EXPECTED_RENDERERS_ENV).then(|| "{}".to_owned())
        })
        .expect_err("bad renderers"),
        ExpectedConfigError::InvalidRenderers
    );
    assert!(
        validate_expected_platform(None, |_| None)
            .expect("empty")
            .expected_commit
            .is_none()
    );

    // Pure unknown/renderer evaluation.
    let report = WorkerBuildReport {
        version: "unknown".to_owned(),
        build_commit: "unknown".to_owned(),
        renderers: fixture_renderers(),
    };
    let evaluation = atrium_contracts::updates::evaluate_stale_build(&report, &expectation());
    assert_eq!(evaluation.build_status, Freshness::Unknown);
    assert!(evaluation.stale_build);
    assert!(evaluation.degraded);
    assert!(!evaluation.design_render_allowed);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.code == StaleReasonCode::BuildCommitUnknown)
    );
}

#[tokio::test]
async fn invalid_legacy_renderer_lists_do_not_break_refresh_or_authorize_previews() {
    let Some(db) = migrated_test_db_or_skip("p309_legacy_renderers").await else {
        return;
    };
    let worker = seed_worker(db.pool(), "legacy-renderers").await;
    let service = StaleBuildService::new(db.pool().clone(), expectation());
    let mut invalid = fixture_renderers();
    invalid.push(invalid[0].clone());
    invalid[3].adapter_version = "token=synthetic-legacy-adapter".to_owned();
    invalid[3].protocol_versions = (1..=15_000).collect();
    sqlx::query(
        "UPDATE workers SET capabilities=jsonb_set(capabilities,'{renderers}', $2) WHERE id=$1",
    )
    .bind(worker)
    .bind(serde_json::json!(invalid))
    .execute(db.pool())
    .await
    .unwrap();
    let preview = service.preview_worker(worker, at(1)).await.unwrap();
    assert!(preview.stale_renderer && !preview.stale_build && !preview.design_render_allowed);
    assert_eq!(service.evaluate_all(at(1)).await.unwrap(), vec![preview]);
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT renderers FROM worker_build_status WHERE worker_id=$1")
            .bind(worker)
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(stored, serde_json::json!([]));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn stale_build_evaluation_persists_events_audit_once_and_exposes_snapshot() {
    let Some(db) = migrated_test_db_or_skip("p309_stale_build_service").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "p309-stale-owner@example.test", "owner").await;
    let worker = seed_worker(pool, "p309-stale-worker").await;
    let service = StaleBuildService::new(pool.clone(), expectation());

    // Current build/renderers: stored but no stale event/audit.
    let current = service
        .evaluate_worker(worker, at(0))
        .await
        .expect("evaluate");
    assert_eq!(current.build_status, Freshness::Current);
    assert_eq!(current.renderer_status, Freshness::Current);
    assert!(!current.stale_build);
    assert!(!current.stale_renderer);
    assert!(!current.degraded);
    assert!(current.design_render_allowed);
    assert_eq!(event_count(pool, worker).await, 0);
    assert_eq!(audit_count(pool, worker).await, 0);

    // Unknown reported commit/version -> stale/unknown fail-closed, persisted + event/audit once.
    sqlx::query("UPDATE workers SET version = 'unknown', build_commit = 'unknown' WHERE id = $1")
        .bind(worker)
        .execute(pool)
        .await
        .expect("mark unknown");
    // The durable evaluation describes the report it actually assessed.
    // A live read can already show a different build before the next refresh.
    assert_eq!(
        service.persisted_status(worker).await.unwrap().unwrap(),
        current,
    );
    assert!(
        service
            .preview_worker(worker, at(1))
            .await
            .unwrap()
            .stale_build
    );
    let stale = service
        .evaluate_worker(worker, at(1))
        .await
        .expect("evaluate");
    assert_eq!(stale.build_status, Freshness::Unknown);
    assert!(stale.stale_build);
    assert!(stale.degraded);
    assert!(!stale.design_render_allowed);
    assert_eq!(event_count(pool, worker).await, 1);
    assert_eq!(audit_count(pool, worker).await, 1);
    let persisted = service
        .persisted_status(worker)
        .await
        .expect("persisted")
        .expect("row");
    assert_eq!(persisted.stale_build, stale.stale_build);
    assert_eq!(persisted.build_status, Freshness::Unknown);
    let db_row = sqlx::query(
        "SELECT build_status, renderer_status, stale_build, degraded, design_render_allowed, \
                expected_commit, reported_build_commit \
         FROM worker_build_status WHERE worker_id = $1",
    )
    .bind(worker)
    .fetch_one(pool)
    .await
    .expect("status row");
    assert_eq!(db_row.get::<String, _>("build_status"), "unknown");
    assert!(db_row.get::<bool, _>("stale_build"));
    assert!(db_row.get::<bool, _>("degraded"));
    assert!(!db_row.get::<bool, _>("design_render_allowed"));
    assert_eq!(
        db_row
            .get::<Option<String>, _>("expected_commit")
            .as_deref(),
        Some(EXPECTED_COMMIT)
    );
    assert_eq!(db_row.get::<String, _>("reported_build_commit"), "unknown");
    let payload: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE type = 'worker.stale_build' AND worker_id = $1 LIMIT 1",
    )
    .bind(worker)
    .fetch_one(pool)
    .await
    .expect("event payload");
    assert_eq!(payload["stale_build"], true);
    assert_eq!(payload["build_status"], "unknown");

    // Repeated identical evaluation is idempotent (no duplicate event/audit).
    let again = service.evaluate_worker(worker, at(2)).await.expect("again");
    assert!(again.stale_build);
    assert_eq!(event_count(pool, worker).await, 1);
    assert_eq!(audit_count(pool, worker).await, 1);

    // Build current but renderer version mismatched -> stale renderer blocks design.render.
    let mut stale_renderers = fixture_renderers();
    stale_renderers[0].adapter_version = "0.1.0".to_owned();
    sqlx::query(
        "UPDATE workers SET version = $2, build_commit = $3, capabilities = $4 WHERE id = $1",
    )
    .bind(worker)
    .bind(TARGET_VERSION)
    .bind(EXPECTED_COMMIT)
    .bind(serde_json::json!({
        "command_kinds": ["run_task"],
        "sandboxes": ["process"],
        "toolchains": [],
        "renderers": stale_renderers,
        "opencode": {"version": "unknown"}
    }))
    .execute(pool)
    .await
    .expect("update worker");
    let renderer_stale = service
        .evaluate_worker(worker, at(3))
        .await
        .expect("evaluate");
    assert_eq!(renderer_stale.build_status, Freshness::Current);
    assert_eq!(renderer_stale.renderer_status, Freshness::Stale);
    assert!(renderer_stale.stale_renderer);
    assert!(!renderer_stale.stale_build);
    assert!(!renderer_stale.design_render_allowed);
    assert_eq!(event_count(pool, worker).await, 2);
    assert_eq!(audit_count(pool, worker).await, 2);
    assert!(
        !service
            .design_render_allowed(worker, at(3))
            .await
            .expect("gate")
    );

    // Read snapshot for P3-08 reflects configured expectation and worker degradation.
    let snapshot = service.snapshot(at(4)).await.expect("snapshot");
    assert_eq!(snapshot.expected_version.as_deref(), Some(TARGET_VERSION));
    assert_eq!(snapshot.expected_commit.as_deref(), Some(EXPECTED_COMMIT));
    assert_eq!(snapshot.workers.len(), 1);
    assert!(snapshot.workers[0].stale_renderer);
    assert!(!snapshot.workers[0].design_render_allowed);

    // Fixing renderer -> current and design.render allowed; no stale event for clearing.
    sqlx::query("UPDATE workers SET capabilities = $2 WHERE id = $1")
        .bind(worker)
        .bind(serde_json::json!({
            "command_kinds": ["run_task"],
            "sandboxes": ["process"],
            "toolchains": [],
            "renderers": fixture_renderers_json(),
            "opencode": {"version": "unknown"}
        }))
        .execute(pool)
        .await
        .expect("fix renderer");
    let fixed = service
        .evaluate_worker(worker, at(5))
        .await
        .expect("evaluate");
    assert!(!fixed.degraded);
    assert!(fixed.design_render_allowed);
    assert_eq!(event_count(pool, worker).await, 2);
    let workers_stale: bool = sqlx::query_scalar("SELECT stale_build FROM workers WHERE id = $1")
        .bind(worker)
        .fetch_one(pool)
        .await
        .expect("workers stale flag");
    assert!(!workers_stale);
    let _ = (owner, RendererAdapter::StaticHtml);
}

#[tokio::test]
async fn updates_migration_clean_apply_upgrade_and_rerun_are_safe() {
    let Some(db) = migrated_test_db_or_skip("p309_migration_clean").await else {
        return;
    };
    let pool = db.pool();
    let embedded = migrations::embedded_versions();
    assert!(embedded.contains(&10));
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations");
    let migration_10 = applied
        .iter()
        .find(|row| row.0 == 10)
        .expect("0010 applied");
    assert!(migration_10.1);
    assert_eq!(migration_10.2, "updates");
    db.run_migrations().await.expect("rerun migrator no-op");
    let applied_again: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("migrations again");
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
        "checkout_sync_jobs",
        "worker_update_jobs",
        "worker_build_status",
        "update_request_idempotency",
    ] {
        assert!(tables.contains(table), "missing table {table}");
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
        "checkout_sync_jobs_claim_idx",
        "checkout_sync_jobs_idempotency_key_key",
        "worker_update_jobs_active_worker_key",
        "worker_update_jobs_idempotency_key_key",
        "worker_build_status_stale_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }

    // Raw rerun of 0010 must be safe/preserving.
    sqlx::raw_sql(include_str!("../migrations/0010_updates.sql"))
        .execute(pool)
        .await
        .expect("rerun 0010 raw");
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn updates_migration_upgrades_existing_worker_commands_preserving_rows() {
    let Some(db) = empty_test_db_or_skip("p309_migration_upgrade").await else {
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
    let owner = seed_account(pool, "p309-migrate@example.test", "owner").await;
    let project = seed_project(pool, "p309-migrate-project", owner, None, "dev").await;
    let task = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Migrate task')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let old_command = Uuid::now_v7();
    let old_merge = Uuid::now_v7();
    let run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, 'succeeded')",
    )
    .bind(run)
    .bind(task)
    .execute(pool)
    .await
    .expect("run");
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key) \
         VALUES ($1, $2, $3, 'run_task', 'queued', 'legacy-run-1')",
    )
    .bind(old_command)
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("old run_task row");
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, idempotency_key) \
         VALUES ($1, $2, $3, $4, 'merge_run', 'queued', 'legacy-merge-1')",
    )
    .bind(old_merge)
    .bind(project)
    .bind(task)
    .bind(run)
    .execute(pool)
    .await
    .expect("old merge_run row");

    sqlx::raw_sql(include_str!("../migrations/0010_updates.sql"))
        .execute(pool)
        .await
        .expect("apply 0010");
    // Re-apply to prove idempotent DDL preserves rows.
    sqlx::raw_sql(include_str!("../migrations/0010_updates.sql"))
        .execute(pool)
        .await
        .expect("reapply 0010");

    let preserved: Vec<(String, String)> = sqlx::query_as(
        "SELECT kind, status::text FROM worker_commands WHERE id IN ($1, $2) ORDER BY id",
    )
    .bind(old_command)
    .bind(old_merge)
    .fetch_all(pool)
    .await
    .expect("preserved rows");
    assert_eq!(preserved.len(), 2);
    assert!(preserved.iter().any(|(kind, _)| kind == "run_task"));
    assert!(preserved.iter().any(|(kind, _)| kind == "merge_run"));

    // All registered kinds are accepted by the widened CHECK; unknown is rejected.
    for (index, kind) in [
        "opencode",
        "command",
        "git",
        "design.render",
        "worker.update",
        "checkout.sync",
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key) \
             VALUES ($1, $2, $3, $4, 'queued', $5)",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(task)
        .bind(kind)
        .bind(format!("kind-{index}"))
        .execute(pool)
        .await
        .unwrap_or_else(|error| panic!("kind {kind} rejected: {error}"));
    }
    let invalid = sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key) \
         VALUES ($1, $2, $3, 'bogus.kind', 'queued', 'kind-invalid')",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .execute(pool)
    .await;
    assert!(invalid.is_err(), "unknown kind must be rejected");

    // Partial unique active update per worker + unique idempotency keys.
    let worker = seed_worker(pool, "p309-migrate-worker").await;
    let insert_update = |job_id: Uuid, status: &'static str, key: String| {
        let pool = pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO worker_update_jobs ( \
                     id, worker_id, status, target_version, expected_commit, artifact_url, \
                     sha256, signature, signing_key_id, manifest, manifest_hash, \
                     drain_timeout_ms, idempotency_key, finished_at \
                 ) VALUES ($1, $2, $3, '0.2.0', $4, 'https://updates.atrium.invalid/x.bin', \
                     $5, 'fixture:v1:sig', 'key-1', '{}'::jsonb, $5, 60000, $6, \
                     CASE WHEN $3 IN ('restarted','failed') THEN now() ELSE NULL END)",
            )
            .bind(job_id)
            .bind(worker)
            .bind(status)
            .bind(EXPECTED_COMMIT)
            .bind(format!("sha256:{}", "a".repeat(64)))
            .bind(key)
            .execute(&pool)
            .await
        }
    };
    insert_update(Uuid::now_v7(), "requested", "upd-key-1".to_owned())
        .await
        .expect("first active update");
    let second_active = insert_update(Uuid::now_v7(), "draining", "upd-key-2".to_owned()).await;
    assert!(second_active.is_err(), "second active update must fail");
    insert_update(Uuid::now_v7(), "restarted", "upd-key-3".to_owned())
        .await
        .expect("terminal update allowed");
    let duplicate_key = insert_update(Uuid::now_v7(), "restarted", "upd-key-3".to_owned()).await;
    assert!(
        duplicate_key.is_err(),
        "duplicate idempotency key must fail"
    );
    db.cleanup().await.expect("cleanup");
}
