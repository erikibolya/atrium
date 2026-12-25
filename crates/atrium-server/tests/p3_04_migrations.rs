//! P3-04 migration 0005 budgets: clean apply/idempotent runner, upgrade from 0004 with existing
//! `runs.cost_usd` reconciliation, constraints, indexes, append-only ledger and triggers.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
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

fn assert_db_error<T>(result: Result<T, sqlx::Error>, expected_code: &str) {
    match result {
        Ok(_) => panic!("statement unexpectedly succeeded; expected SQLSTATE {expected_code}"),
        Err(error) => {
            assert_eq!(
                sqlstate(&error).as_deref(),
                Some(expected_code),
                "unexpected database error: {error}"
            );
        }
    }
}

async fn seed_owner_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role) \
         VALUES ($1, $2, 'Budget User', 'member')",
    )
    .bind(account)
    .bind(format!("{slug}@example.test"))
    .execute(pool)
    .await
    .expect("account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(project)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(account)
        .execute(pool)
        .await
        .expect("project");
    (account, project)
}

#[tokio::test]
async fn budgets_migration_applies_cleanly_and_runner_is_idempotent() {
    let Some(db) =
        migrated_test_db_or_skip("budgets_migration_applies_cleanly_and_runner_is_idempotent")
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
    .expect("read migrations");
    let embedded = migrations::embedded_versions();
    assert_eq!(applied.len(), embedded.len());
    assert!(embedded.starts_with(&[1, 2, 3, 4, 5]));
    let budget_migration = applied.iter().find(|row| row.0 == 5).expect("0005 applied");
    assert!(budget_migration.1);
    assert_eq!(budget_migration.2, "budgets");

    db.run_migrations().await.expect("rerun migrations no-op");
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
        "budget_limits",
        "spend_ledger",
        "budget_reservations",
        "budget_waits",
        "temporary_boosts",
    ] {
        assert!(tables.contains(table), "missing table {table}");
    }

    let run_columns: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'runs'",
    )
    .fetch_all(pool)
    .await
    .expect("run columns")
    .into_iter()
    .collect();
    for column in ["cost_usd", "cost_micros", "tokens_in", "tokens_out"] {
        assert!(run_columns.contains(column), "missing runs.{column}");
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
        "budget_limits_project_scope_key",
        "budget_limits_task_scope_key",
        "spend_ledger_idempotency_key_key",
        "spend_ledger_run_attempt_source_key",
        "spend_ledger_project_bucket_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }
    for index in [
        "budget_reservations_key_key",
        "budget_reservations_project_active_idx",
        "budget_waits_open_task_key",
        "temporary_boosts_project_window_idx",
        "temporary_boosts_release_due_idx",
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
        "budget_limits_task_project_check",
        "spend_ledger_forbid_mutation",
        "spend_ledger_forbid_truncate",
        "runs_sync_cost_micros",
    ] {
        assert!(triggers.contains(trigger), "missing trigger {trigger}");
    }
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn budgets_migration_upgrades_0004_and_reconciles_existing_run_cost() {
    let Some(db) =
        empty_test_db_or_skip("budgets_migration_upgrades_0004_and_reconciles_existing_run_cost")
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
    ] {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .expect("apply prior migration");
    }
    let (_account, project) = seed_owner_project(pool, "upgrade-budget").await;
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Upgrade task')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let run = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, tokens_in, tokens_out, cost_usd) \
         VALUES ($1, $2, 1, 'succeeded', 120, 30, 0.250000)",
    )
    .bind(run)
    .bind(task)
    .execute(pool)
    .await
    .expect("legacy run");
    let run_two = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, cost_usd) \
         VALUES ($1, $2, 2, 'failed', 1.234567)",
    )
    .bind(run_two)
    .bind(task)
    .execute(pool)
    .await
    .expect("legacy run two");
    let run_unknown = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 3, 'failed')",
    )
    .bind(run_unknown)
    .bind(task)
    .execute(pool)
    .await
    .expect("legacy run without cost");

    let before: Option<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_name = 'runs' AND column_name = 'cost_micros'",
    )
    .fetch_optional(pool)
    .await
    .expect("check column before");
    assert!(before.is_none());

    sqlx::raw_sql(include_str!("../migrations/0005_budgets.sql"))
        .execute(pool)
        .await
        .expect("apply 0005");

    let row = sqlx::query("SELECT cost_micros, cost_usd::text AS cost_usd FROM runs WHERE id = $1")
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("reconciled run");
    assert_eq!(row.get::<Option<i64>, _>("cost_micros"), Some(250_000));
    assert_eq!(row.get::<String, _>("cost_usd"), "0.250000");
    let row_two: Option<i64> = sqlx::query_scalar("SELECT cost_micros FROM runs WHERE id = $1")
        .bind(run_two)
        .fetch_one(pool)
        .await
        .expect("reconciled run two");
    assert_eq!(row_two, Some(1_234_567));
    let row_unknown: Option<i64> = sqlx::query_scalar("SELECT cost_micros FROM runs WHERE id = $1")
        .bind(run_unknown)
        .fetch_one(pool)
        .await
        .expect("unknown run");
    assert_eq!(row_unknown, None);

    // New/updated cost_usd writes from P2 code stay synchronized without touching P2 files.
    sqlx::query("UPDATE runs SET cost_usd = 0.500000 WHERE id = $1")
        .bind(run)
        .execute(pool)
        .await
        .expect("update cost_usd");
    let synced: Option<i64> = sqlx::query_scalar("SELECT cost_micros FROM runs WHERE id = $1")
        .bind(run)
        .fetch_one(pool)
        .await
        .expect("synced cost");
    assert_eq!(synced, Some(500_000));
    let inserted = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, cost_usd) VALUES ($1, $2, 4, 2.000001)",
    )
    .bind(inserted)
    .bind(task)
    .execute(pool)
    .await
    .expect("insert cost run");
    let inserted_cost: Option<i64> =
        sqlx::query_scalar("SELECT cost_micros FROM runs WHERE id = $1")
            .bind(inserted)
            .fetch_one(pool)
            .await
            .expect("inserted cost");
    assert_eq!(inserted_cost, Some(2_000_001));

    // Existing data survived the migration and limits/spend can reference the project/task.
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("project kept");
    assert_eq!(kept, 1);

    // Negative reconciled cost is rejected by the new check constraint.
    assert_db_error(
        sqlx::query("UPDATE runs SET cost_micros = -1 WHERE id = $1")
            .bind(run_unknown)
            .execute(pool)
            .await,
        "23514",
    );

    let ledger = new_id();
    sqlx::query(
        "INSERT INTO spend_ledger (id, project_id, task_id, run_id, attempt, source, \
         idempotency_key, bucket_date, cost_micros, tokens_in, tokens_out, cost_known, \
         tokens_known, occurred_at) \
         VALUES ($1, $2, $3, $4, 1, 'run_usage', 'upgrade-key', DATE '2026-12-15', 500000, 120, 30, \
                 true, true, now())",
    )
    .bind(ledger)
    .bind(project)
    .bind(task)
    .bind(run)
    .execute(pool)
    .await
    .expect("insert ledger after upgrade");
    assert_db_error(
        sqlx::query("UPDATE spend_ledger SET cost_micros = 1 WHERE id = $1")
            .bind(ledger)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("DELETE FROM spend_ledger WHERE id = $1")
            .bind(ledger)
            .execute(pool)
            .await,
        "42501",
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn budget_schema_constraints_reject_invalid_rows() {
    let Some(db) = migrated_test_db_or_skip("budget_schema_constraints_reject_invalid_rows").await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_owner_project(pool, "budget-constraints").await;
    let other_project = seed_owner_project(pool, "budget-constraints-other").await.1;
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Constraint task')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let other_task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, 'Other task')")
        .bind(other_task)
        .bind(other_project)
        .execute(pool)
        .await
        .expect("other task");
    let run = new_id();
    sqlx::query("INSERT INTO runs (id, task_id, attempt_number) VALUES ($1, $2, 1)")
        .bind(run)
        .bind(task)
        .execute(pool)
        .await
        .expect("run");

    // budget_limits constraints.
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_micros, revision) \
         VALUES ($1, $2, NULL, 'project', 1000000, 2)",
    )
    .bind(new_id())
    .bind(project)
    .execute(pool)
    .await
    .expect("project budget row");
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_micros) \
             VALUES ($1, $2, NULL, 'project', 5)",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23505",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_micros) \
             VALUES ($1, $2, NULL, 'daily', -1)",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_micros) \
             VALUES ($1, $2, NULL, 'task', 5)",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_tokens) \
             VALUES ($1, $2, NULL, 'daily', NULL)",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_micros) \
             VALUES ($1, $2, $3, 'task', 5)",
        )
        .bind(new_id())
        .bind(project)
        .bind(other_task)
        .execute(pool)
        .await,
        "23514",
    );
    sqlx::query(
        "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_tokens) \
         VALUES ($1, $2, $3, 'task', 500)",
    )
    .bind(new_id())
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("task budget row");
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_limits (id, project_id, task_id, scope, limit_tokens) \
             VALUES ($1, $2, $3, 'task', 100)",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23505",
    );

    // spend_ledger constraints and append-only trigger.
    assert_db_error(
        sqlx::query(
            "INSERT INTO spend_ledger (id, project_id, task_id, attempt, source, idempotency_key, \
             bucket_date, cost_micros, occurred_at) \
             VALUES ($1, $2, $3, 1, 'run_usage', 'neg', DATE '2026-12-15', -5, now())",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    // Known partial cost subtotals survive with `cost_known = false`; completeness is tracked
    // separately from the numeric subtotal.
    sqlx::query(
        "INSERT INTO spend_ledger (id, project_id, task_id, attempt, source, idempotency_key, \
         bucket_date, cost_micros, cost_known, occurred_at) \
         VALUES ($1, $2, $3, 1, 'run_usage', 'unknown-known-subtotal', DATE '2026-12-15', 10, false, now())",
    )
    .bind(new_id())
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("known partial cost subtotal with incomplete flag");
    assert_db_error(
        sqlx::query(
            "INSERT INTO spend_ledger (id, project_id, task_id, run_id, attempt, source, \
             idempotency_key, bucket_date, cost_micros, occurred_at) \
             VALUES ($1, $2, $3, $4, NULL, 'run_usage', 'missing-attempt', DATE '2026-12-15', 0, \
                     now())",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .bind(run)
        .execute(pool)
        .await,
        "23514",
    );
    let ledger_id = new_id();
    sqlx::query(
        "INSERT INTO spend_ledger (id, project_id, task_id, run_id, attempt, source, \
         idempotency_key, bucket_date, cost_micros, tokens_in, tokens_out, cost_known, \
         tokens_known, occurred_at) \
         VALUES ($1, $2, $3, $4, 1, 'run_usage', 'valid-ledger', DATE '2026-12-15', 10, 1, 2, \
                 true, true, now())",
    )
    .bind(ledger_id)
    .bind(project)
    .bind(task)
    .bind(run)
    .execute(pool)
    .await
    .expect("valid ledger");
    assert_db_error(
        sqlx::query(
            "INSERT INTO spend_ledger (id, project_id, task_id, run_id, attempt, source, \
             idempotency_key, bucket_date, cost_micros, occurred_at) \
             VALUES ($1, $2, $3, $4, 1, 'run_usage', 'second-key-same-run', DATE '2026-12-15', 5, now())",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .bind(run)
        .execute(pool)
        .await,
        "23505",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO spend_ledger (id, project_id, task_id, run_id, attempt, source, \
             idempotency_key, bucket_date, cost_micros, occurred_at) \
             VALUES ($1, $2, $3, $4, 1, 'run_usage', 'valid-ledger', DATE '2026-12-15', 5, now())",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .bind(run)
        .execute(pool)
        .await,
        "23505",
    );
    assert_db_error(
        sqlx::query("UPDATE spend_ledger SET tokens_in = 5 WHERE id = $1")
            .bind(ledger_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("DELETE FROM spend_ledger WHERE id = $1")
            .bind(ledger_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("TRUNCATE TABLE spend_ledger")
            .execute(pool)
            .await,
        "42501",
    );

    // temporary_boosts constraints.
    let boost_id = new_id();
    let start = OffsetDateTime::now_utc();
    sqlx::query(
        "INSERT INTO temporary_boosts (id, project_id, slots, starts_at, expires_at, created_by) \
         VALUES ($1, $2, 4, $3, $4, $5)",
    )
    .bind(boost_id)
    .bind(project)
    .bind(start)
    .bind(start + time::Duration::hours(1))
    .bind(account)
    .execute(pool)
    .await
    .expect("valid boost");
    assert_db_error(
        sqlx::query(
            "INSERT INTO temporary_boosts (id, project_id, slots, starts_at, expires_at) \
             VALUES ($1, $2, 17, $3, $4)",
        )
        .bind(new_id())
        .bind(project)
        .bind(start)
        .bind(start + time::Duration::hours(1))
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO temporary_boosts (id, project_id, slots, starts_at, expires_at) \
             VALUES ($1, $2, 2, $3, $4)",
        )
        .bind(new_id())
        .bind(project)
        .bind(start)
        .bind(start)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO temporary_boosts (id, project_id, slots, starts_at, expires_at, \
             released_at, released_reason) \
             VALUES ($1, $2, 2, $3, $4, $3, 'revoked')",
        )
        .bind(new_id())
        .bind(project)
        .bind(start)
        .bind(start + time::Duration::hours(1))
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "UPDATE temporary_boosts SET revoked_at = $2, released_at = $2, \
             released_reason = 'revoked' WHERE id = $1",
        )
        .bind(boost_id)
        .bind(start)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "UPDATE temporary_boosts SET released_at = $2, released_reason = 'expired', \
             revoked_at = $2, revoke_reason = 'mismatch' WHERE id = $1",
        )
        .bind(boost_id)
        .bind(start)
        .execute(pool)
        .await,
        "23514",
    );
    // Rewriting an active boost to expired release succeeds when consistent.
    sqlx::query(
        "UPDATE temporary_boosts SET released_at = expires_at, released_reason = 'expired' \
         WHERE id = $1",
    )
    .bind(boost_id)
    .execute(pool)
    .await
    .expect("release boost expired");

    // reservation, wait and release constraints.
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_reservations (id, project_id, task_id, reservation_key, status) \
             VALUES ($1, $2, $3, 'bad-res', 'released')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    sqlx::query(
        "INSERT INTO budget_reservations (id, project_id, task_id, reservation_key, cost_micros, \
         tokens, status, expires_at) \
         VALUES ($1, $2, $3, 'ok-res', 100, 10, 'active', $4)",
    )
    .bind(new_id())
    .bind(project)
    .bind(task)
    .bind(start + time::Duration::minutes(5))
    .execute(pool)
    .await
    .expect("valid reservation");
    assert_db_error(
        sqlx::query(
            "INSERT INTO budget_waits (id, task_id, project_id, reason_code, cleared_at) \
             VALUES ($1, $2, $3, 'project_budget_exceeded', $4)",
        )
        .bind(new_id())
        .bind(task)
        .bind(project)
        .bind(start - time::Duration::minutes(1))
        .execute(pool)
        .await,
        "23514",
    );
    sqlx::query(
        "INSERT INTO budget_waits (id, task_id, project_id, reason_code, started_at, created_at, \
         updated_at) VALUES ($1, $2, $3, 'project_budget_exceeded', $4, $4, $4)",
    )
    .bind(new_id())
    .bind(task)
    .bind(project)
    .bind(start)
    .execute(pool)
    .await
    .expect("valid wait");

    db.cleanup().await.expect("cleanup");
}
