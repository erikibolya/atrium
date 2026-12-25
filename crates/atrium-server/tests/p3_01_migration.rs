//! P3-01 migration `0009_supervisor.sql`: clean apply after prior migrations, upgrade from the
//! P2 schema, idempotent re-apply, immutable plan triggers, constraints and singleton seed.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use sqlx::{PgPool, Row};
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

async fn seed_account_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Supervisor Migration User')",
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
async fn supervisor_migration_applies_cleanly_and_reruns_idempotently() {
    let Some(db) =
        migrated_test_db_or_skip("supervisor_migration_applies_cleanly_and_reruns_idempotently")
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
    assert!(embedded.starts_with(&[1, 2, 3, 4]));
    assert!(embedded.contains(&9), "supervisor migration 0009 embedded");
    let migration = applied.iter().find(|row| row.0 == 9).expect("0009 applied");
    assert!(migration.1);
    assert_eq!(migration.2, "supervisor");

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
        "supervisor_state",
        "supervisor_plans",
        "supervisor_plan_entries",
        "supervisor_project_drains",
    ] {
        assert!(tables.contains(table), "missing supervisor table {table}");
    }

    let columns: BTreeSet<(String, String)> = sqlx::query_as::<_, (String, String)>(
        "SELECT table_name::text, column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name LIKE 'supervisor%'",
    )
    .fetch_all(pool)
    .await
    .expect("columns")
    .into_iter()
    .collect();
    for (table, column) in [
        ("supervisor_state", "rotation_offset"),
        ("supervisor_state", "plan_sequence"),
        ("supervisor_state", "queue_state"),
        ("supervisor_state", "deploy_draining"),
        ("supervisor_state", "deploy_drain_revision"),
        ("supervisor_plans", "sequence"),
        ("supervisor_plans", "version"),
        ("supervisor_plans", "fingerprint"),
        ("supervisor_plans", "rotation_before"),
        ("supervisor_plans", "rotation_after"),
        ("supervisor_plan_entries", "position"),
        ("supervisor_plan_entries", "decision"),
        ("supervisor_plan_entries", "reason"),
        ("supervisor_plan_entries", "score"),
        ("supervisor_plan_entries", "boost_slots"),
        ("supervisor_plan_entries", "rotation_after"),
        ("supervisor_project_drains", "draining_since"),
        ("supervisor_project_drains", "drained_at"),
    ] {
        assert!(
            columns.contains(&(table.to_owned(), column.to_owned())),
            "missing {table}.{column}"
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
        "supervisor_plans_sequence_key",
        "supervisor_plans_version_key",
        "supervisor_plans_published_idx",
        "supervisor_plan_entries_project_idx",
        "supervisor_plan_entries_task_idx",
        "supervisor_plan_entries_command_idx",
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
        "supervisor_plans_forbid_mutation",
        "supervisor_plans_forbid_truncate",
        "supervisor_plan_entries_forbid_mutation",
        "supervisor_plan_entries_forbid_truncate",
    ] {
        assert!(triggers.contains(trigger), "missing trigger {trigger}");
    }

    let state_rows: i64 = sqlx::query_scalar("SELECT count(*) FROM supervisor_state WHERE id = 1")
        .fetch_one(pool)
        .await
        .expect("state row");
    assert_eq!(state_rows, 1);
    let state = sqlx::query(
        "SELECT rotation_offset, plan_sequence, queue_state, deploy_draining, deploy_drain_revision \
         FROM supervisor_state WHERE id = 1",
    )
    .fetch_one(pool)
    .await
    .expect("state values");
    assert_eq!(state.get::<i32, _>("rotation_offset"), 0);
    assert_eq!(state.get::<i64, _>("plan_sequence"), 0);
    assert_eq!(state.get::<String, _>("queue_state"), "stopped");
    assert!(!state.get::<bool, _>("deploy_draining"));
    assert_eq!(state.get::<i64, _>("deploy_drain_revision"), 1);

    assert_db_error(
        sqlx::query("INSERT INTO supervisor_state (id) VALUES (2)")
            .execute(pool)
            .await,
        "23514",
    );
    assert_db_error(
        sqlx::query("UPDATE supervisor_state SET queue_state = 'idle' WHERE id = 1")
            .execute(pool)
            .await,
        "23514",
    );

    // Immutable plan snapshots and entries reject UPDATE/DELETE/TRUNCATE.
    let (account, project) = seed_account_project(pool, "plan-immutability").await;
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'Immutable task', 'ready')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let plan_id = new_id();
    let fingerprint = "a".repeat(64);
    sqlx::query(
        "INSERT INTO supervisor_plans \
         (id, sequence, version, now_at, published_at, rotation_before, rotation_after, \
          capacity, in_flight, queue_state, deploy_draining, entry_count, scheduled_count, \
          fingerprint) \
         VALUES ($1, 1, 1, now(), now(), 0, 0, 1, 0, 'running', false, 1, 1, $2)",
    )
    .bind(plan_id)
    .bind(&fingerprint)
    .execute(pool)
    .await
    .expect("insert plan");
    sqlx::query(
        "INSERT INTO supervisor_plan_entries \
         (plan_id, plan_sequence, position, project_id, task_id, decision, reason, score, \
          priority, task_kind, project_loop_state, project_slots, project_active, project_cap, \
          boost_slots, boost_active_slots, boost_active_count, rotation_before, rotation_after) \
         VALUES ($1, 1, 0, $2, $3, 'scheduled', 'new_enqueue', 1, 0, 'implementation', \
                 'active', 1, 0, 1, 0, 0, 0, 0, 0)",
    )
    .bind(plan_id)
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("insert entry");
    let _ = account;

    assert_db_error(
        sqlx::query("UPDATE supervisor_plans SET rotation_after = 9 WHERE id = $1")
            .bind(plan_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("DELETE FROM supervisor_plans WHERE id = $1")
            .bind(plan_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("UPDATE supervisor_plan_entries SET reason = 'changed' WHERE plan_id = $1")
            .bind(plan_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("DELETE FROM supervisor_plan_entries WHERE plan_id = $1")
            .bind(plan_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("TRUNCATE TABLE supervisor_plan_entries")
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("TRUNCATE TABLE supervisor_plans CASCADE")
            .execute(pool)
            .await,
        "42501",
    );

    // Invalid plan/entry constraints.
    assert_db_error(
        sqlx::query(
            "INSERT INTO supervisor_plans \
             (id, sequence, version, now_at, published_at, rotation_before, rotation_after, \
              capacity, in_flight, queue_state, deploy_draining, entry_count, scheduled_count, \
              fingerprint) \
             VALUES ($1, 2, 2, now(), now(), 0, 0, 1, 0, 'running', false, 1, 2, $2)",
        )
        .bind(new_id())
        .bind(&fingerprint)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO supervisor_plans \
             (id, sequence, version, now_at, published_at, rotation_before, rotation_after, \
              capacity, in_flight, queue_state, deploy_draining, entry_count, scheduled_count, \
              fingerprint) \
             VALUES ($1, 3, 3, now(), now(), 0, 0, 1, 0, 'running', false, 0, 0, 'not-a-hash')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );

    // Raw SQL re-application is idempotent and preserves data.
    sqlx::raw_sql(include_str!("../migrations/0009_supervisor.sql"))
        .execute(pool)
        .await
        .expect("re-apply 0009 SQL");
    let plan_count: i64 = sqlx::query_scalar("SELECT count(*) FROM supervisor_plans")
        .fetch_one(pool)
        .await
        .expect("plan count");
    assert_eq!(plan_count, 1);
    let state_rows_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM supervisor_state WHERE id = 1")
            .fetch_one(pool)
            .await
            .expect("state row after reapply");
    assert_eq!(state_rows_after, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn supervisor_migration_upgrades_p2_runtime_with_existing_projects_and_tasks() {
    let Some(db) = empty_test_db_or_skip(
        "supervisor_migration_upgrades_p2_runtime_with_existing_projects_and_tasks",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("baseline");
    sqlx::raw_sql(include_str!("../migrations/0002_runtime.sql"))
        .execute(pool)
        .await
        .expect("runtime");
    let (_account, project) = seed_account_project(pool, "p2-upgrade").await;
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'Existing ready', 'ready')")
        .bind(task)
        .bind(project)
        .execute(pool)
        .await
        .expect("task");
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("loop");
    assert_eq!(loop_state, "active");

    sqlx::raw_sql(include_str!("../migrations/0009_supervisor.sql"))
        .execute(pool)
        .await
        .expect("apply supervisor migration over runtime schema");
    let tasks_kept: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("tasks kept");
    assert_eq!(tasks_kept, 1);
    let seeded_state: String =
        sqlx::query_scalar("SELECT queue_state FROM supervisor_state WHERE id = 1")
            .fetch_one(pool)
            .await
            .expect("state seeded");
    assert_eq!(seeded_state, "stopped");
    let loops_kept: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("loop kept");
    assert_eq!(loops_kept, "active");

    // Re-applying the guarded script is safe with existing data.
    sqlx::raw_sql(include_str!("../migrations/0009_supervisor.sql"))
        .execute(pool)
        .await
        .expect("reapply supervisor migration");
    let tasks_still_kept: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("tasks kept after reapply");
    assert_eq!(tasks_still_kept, 1);

    db.cleanup().await.expect("cleanup");
}
