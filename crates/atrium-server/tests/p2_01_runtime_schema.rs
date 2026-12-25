//! P2-01 real-PostgreSQL runtime schema tests: clean migration, P1-baseline upgrade,
//! constraints/indexes/triggers and append-only event log immutability.

mod support;

use std::collections::BTreeSet;

use atrium_server::db::migrations;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

fn new_id() -> Uuid {
    Uuid::now_v7()
}

fn database_error_code(error: &sqlx::Error) -> Option<String> {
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
                database_error_code(&error).as_deref(),
                Some(expected_code),
                "unexpected database error: {error}"
            );
        }
    }
}

async fn insert_account_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Runtime Test User')",
    )
    .bind(account)
    .bind(format!("{slug}@example.test"))
    .execute(pool)
    .await
    .expect("insert account");
    let project = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, $2, $3, $4)")
        .bind(project)
        .bind(format!("Project {slug}"))
        .bind(slug)
        .bind(account)
        .execute(pool)
        .await
        .expect("insert project");
    (account, project)
}

async fn insert_task(pool: &PgPool, project: Uuid, title: &str) -> Uuid {
    let task = new_id();
    sqlx::query("INSERT INTO tasks (id, project_id, title) VALUES ($1, $2, $3)")
        .bind(task)
        .bind(project)
        .bind(title)
        .execute(pool)
        .await
        .expect("insert task");
    task
}

async fn insert_worker(pool: &PgPool, key: &str) -> Uuid {
    let worker = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name) VALUES ($1, $2, 'Runtime Test Worker')",
    )
    .bind(worker)
    .bind(key)
    .execute(pool)
    .await
    .expect("insert worker");
    worker
}

async fn insert_run(pool: &PgPool, task: Uuid, attempt: i32) -> Uuid {
    let run = new_id();
    sqlx::query("INSERT INTO runs (id, task_id, attempt_number) VALUES ($1, $2, $3)")
        .bind(run)
        .bind(task)
        .bind(attempt)
        .execute(pool)
        .await
        .expect("insert run");
    run
}

#[tokio::test]
async fn runtime_migration_applies_from_clean_database_and_is_idempotent() {
    let Some(db) =
        empty_test_db_or_skip("runtime_migration_applies_from_clean_database_and_is_idempotent")
            .await
    else {
        return;
    };
    let pool = db.pool();
    db.run_migrations().await.expect("apply migrations");
    let applied: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT version, success, description FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await
    .expect("read migrations");
    let embedded = migrations::embedded_versions();
    assert_eq!(applied.len(), embedded.len());
    assert_eq!(applied[0].0, 1);
    assert!(applied[0].1);
    assert_eq!(applied[0].2, "baseline");
    assert_eq!(applied[1].0, 2);
    assert!(applied[1].1);
    assert_eq!(applied[1].2, "runtime");
    assert!(embedded.starts_with(&[1, 2]));

    db.run_migrations()
        .await
        .expect("rerun migrations is no-op");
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
    .expect("list tables")
    .into_iter()
    .collect();
    for table in [
        "tasks",
        "runs",
        "worker_commands",
        "events",
        "review_decisions",
        "project_loops",
    ] {
        assert!(tables.contains(table), "missing runtime table {table}");
    }

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn command_lease_upgrade_snapshots_legacy_activity_once_and_tracks_rolling_renewals() {
    let Some(db) = empty_test_db_or_skip("command_lease_upgrade").await else {
        return;
    };
    let pool = db.pool();
    for sql in [
        include_str!("../migrations/0001_baseline.sql"),
        include_str!("../migrations/0002_runtime.sql"),
    ] {
        sqlx::raw_sql(sql)
            .execute(pool)
            .await
            .expect("runtime schema");
    }
    let (_, project) = insert_account_project(pool, "lease-upgrade").await;
    let task = insert_task(pool, project, "Legacy command").await;
    let worker = insert_worker(pool, "lease-upgrade-worker").await;
    let command = new_id();
    let now = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key, \
         worker_id, lease_id, claimed_at, updated_at, lease_expires_at) VALUES \
         ($1,$2,$3,'run_task','running','legacy',$4,$5,$6 - interval '1 hour',$6,$6 + interval '90 minutes')",
    ).bind(command).bind(project).bind(task).bind(worker).bind(new_id()).bind(now)
        .execute(pool).await.expect("legacy command");
    let upgrade = include_str!("../migrations/0084_command_lease_renewal.sql");
    sqlx::raw_sql(upgrade).execute(pool).await.expect("upgrade");
    sqlx::query(
        "UPDATE worker_commands SET updated_at=updated_at + interval '30 seconds' WHERE id=$1",
    )
    .bind(command)
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(upgrade).execute(pool).await.expect("reapply");
    let read = || {
        sqlx::query_scalar::<_, OffsetDateTime>(
            "SELECT lease_renewed_at FROM worker_commands WHERE id=$1",
        )
        .bind(command)
        .fetch_one(pool)
    };
    assert_eq!(read().await.unwrap(), now);
    sqlx::raw_sql(include_str!(
        "../migrations/0085_command_lease_deadline.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
    let deadline = |ttl: time::Duration| {
        sqlx::query_scalar::<_, OffsetDateTime>(
            "SELECT command_lease_deadline(lease_expires_at, lease_renewed_at, $2) \
             FROM worker_commands WHERE id=$1",
        )
        .bind(command)
        .bind(ttl)
        .fetch_one(pool)
    };
    for seconds in [47, 173] {
        let ttl = time::Duration::seconds(seconds);
        assert_eq!(deadline(ttl).await.unwrap(), now + ttl);
    }
    // Pre-upgrade binaries can still serve lease requests during a rolling deployment.
    sqlx::query("UPDATE worker_commands SET lease_expires_at=$1, updated_at=$2 WHERE id=$3")
        .bind(now + time::Duration::minutes(3))
        .bind(now + time::Duration::minutes(1))
        .bind(command)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(read().await.unwrap(), now + time::Duration::minutes(1));
    // The stored expiry remains an upper bound even with a longer configured TTL.
    assert_eq!(
        deadline(time::Duration::minutes(5)).await.unwrap(),
        now + time::Duration::minutes(3)
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn runtime_migration_upgrades_p1_baseline_data_and_backfills_project_loops() {
    let Some(db) = empty_test_db_or_skip(
        "runtime_migration_upgrades_p1_baseline_data_and_backfills_project_loops",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("apply baseline SQL");
    let baseline_table: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('public.tasks')::text")
            .fetch_one(pool)
            .await
            .expect("check tasks table before upgrade");
    assert!(baseline_table.is_none());

    let (account, project) = insert_account_project(pool, "upgrade-project").await;
    sqlx::raw_sql(include_str!("../migrations/0002_runtime.sql"))
        .execute(pool)
        .await
        .expect("apply runtime SQL");

    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("backfilled project loop");
    assert_eq!(loop_state, "active");
    let projects_kept: i64 = sqlx::query_scalar("SELECT count(*) FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("count projects");
    assert_eq!(projects_kept, 1);

    // New projects created after the upgrade get a seeded loop row through the trigger.
    let second = new_id();
    sqlx::query("INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'Second', 'second-project', $2)")
        .bind(second)
        .bind(account)
        .execute(pool)
        .await
        .expect("insert second project");
    let seeded: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(second)
            .fetch_one(pool)
            .await
            .expect("seeded project loop");
    assert_eq!(seeded, "active");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn runtime_schema_columns_constraints_indexes_and_triggers_exist() {
    let Some(db) =
        migrated_test_db_or_skip("runtime_schema_columns_constraints_indexes_and_triggers_exist")
            .await
    else {
        return;
    };
    let pool = db.pool();

    let columns: BTreeSet<(String, String)> = sqlx::query_as::<_, (String, String)>(
        "SELECT table_name::text, column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("read columns")
    .into_iter()
    .collect();
    for (table, column) in [
        ("tasks", "project_id"),
        ("tasks", "parent_id"),
        ("tasks", "kind"),
        ("tasks", "status"),
        ("tasks", "priority"),
        ("tasks", "attempts_used"),
        ("tasks", "max_attempts"),
        ("tasks", "infra_attempts"),
        ("tasks", "last_feedback_signature"),
        ("tasks", "same_signature_streak"),
        ("tasks", "needs_attention_reason"),
        ("tasks", "branch_name"),
        ("tasks", "queue_epoch"),
        ("tasks", "revision"),
        ("tasks", "created_by"),
        ("tasks", "updated_by"),
        ("runs", "task_id"),
        ("runs", "attempt_number"),
        ("runs", "worker_id"),
        ("runs", "status"),
        ("runs", "failure_class"),
        ("runs", "failure_reason"),
        ("runs", "base_commit"),
        ("runs", "head_commit"),
        ("runs", "merge_commit"),
        ("runs", "verify_output"),
        ("runs", "tokens_in"),
        ("runs", "tokens_out"),
        ("runs", "cost_usd"),
        ("worker_commands", "kind"),
        ("worker_commands", "status"),
        ("worker_commands", "idempotency_key"),
        ("worker_commands", "payload"),
        ("worker_commands", "result"),
        ("worker_commands", "lease_id"),
        ("worker_commands", "lease_token_hash"),
        ("worker_commands", "lease_expires_at"),
        ("events", "seq"),
        ("events", "event_id"),
        ("events", "schema_version"),
        ("events", "dedupe_key"),
        ("events", "worker_seq"),
        ("events", "command_id"),
        ("events", "payload"),
        ("events", "actor_type"),
        ("events", "created_at"),
        ("review_decisions", "source"),
        ("review_decisions", "verdict"),
        ("review_decisions", "feedback_signature"),
        ("review_decisions", "policy_snapshot"),
        ("project_loops", "project_id"),
        ("project_loops", "state"),
        ("project_loops", "updated_at"),
    ] {
        assert!(
            columns.contains(&(table.to_owned(), column.to_owned())),
            "missing column {table}.{column}"
        );
    }

    let indexes: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT indexname::text FROM pg_indexes WHERE schemaname = 'public'",
    )
    .fetch_all(pool)
    .await
    .expect("read indexes")
    .into_iter()
    .collect();
    for index in [
        "tasks_project_status_priority_created_idx",
        "tasks_status_priority_created_idx",
        "tasks_parent_id_idx",
        "runs_task_attempt_key",
        "runs_task_id_idx",
        "runs_status_idx",
        "runs_worker_id_idx",
        "worker_commands_idempotency_key_key",
        "worker_commands_active_run_task_key",
        "worker_commands_active_merge_run_key",
        "worker_commands_claim_idx",
        "worker_commands_lease_expiry_idx",
        "events_project_seq_idx",
        "events_task_seq_idx",
        "events_run_seq_idx",
        "events_dedupe_key_key",
        "events_event_id_key",
        "events_command_worker_seq_key",
        "review_decisions_run_id_idx",
        "review_decisions_task_id_idx",
    ] {
        assert!(indexes.contains(index), "missing index {index}");
    }

    let triggers: BTreeSet<String> = sqlx::query_scalar::<_, String>(
        "SELECT tgname::text FROM pg_trigger WHERE NOT tgisinternal",
    )
    .fetch_all(pool)
    .await
    .expect("read triggers")
    .into_iter()
    .collect();
    for trigger in [
        "events_forbid_mutation",
        "events_forbid_truncate",
        "projects_seed_loop",
    ] {
        assert!(triggers.contains(trigger), "missing trigger {trigger}");
    }

    let (account, project) = insert_account_project(pool, "schema-checks").await;

    // Task enum CHECK constraints.
    assert_db_error(
        sqlx::query(
            "INSERT INTO tasks (id, project_id, title, kind) VALUES ($1, $2, 'Bad Kind', 'chore')",
        )
        .bind(new_id())
        .bind(project)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'Bad Status', 'queued')")
            .bind(new_id())
            .bind(project)
            .execute(pool)
            .await,
        "23514",
    );
    let task = insert_task(pool, project, "Schema Task").await;
    let run = insert_run(pool, task, 1).await;
    assert_db_error(
        sqlx::query(
            "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 2, 'lost')",
        )
        .bind(new_id())
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query("INSERT INTO runs (id, task_id, attempt_number, failure_class) VALUES ($1, $2, 2, 'other')")
            .bind(new_id())
            .bind(task)
            .execute(pool)
            .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO runs (id, task_id, attempt_number, failure_class, failure_reason) \
             VALUES ($1, $2, 2, 'infrastructure', NULL)",
        )
        .bind(new_id())
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query("INSERT INTO runs (id, task_id, attempt_number) VALUES ($1, $2, 1)")
            .bind(new_id())
            .bind(task)
            .execute(pool)
            .await,
        "23505",
    );

    // Worker command checks and one-active-command partial unique indexes.
    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key) \
             VALUES ($1, $2, $3, 'not-a-kind', 'bad-kind')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key) \
             VALUES ($1, $2, $3, 'run_task', 'lost', 'bad-status')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, status, idempotency_key) \
             VALUES ($1, $2, $3, 'run_task', 'running', 'missing-lease')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key, payload) \
             VALUES ($1, $2, $3, 'run_task', 'bad-payload', '[]'::jsonb)",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    let first_command = new_id();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key) \
         VALUES ($1, $2, $3, 'run_task', 'active-run-task-1')",
    )
    .bind(first_command)
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("insert active run_task command");
    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key) \
             VALUES ($1, $2, $3, 'run_task', 'active-run-task-2')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23505",
    );
    sqlx::query("UPDATE worker_commands SET status = 'cancelled' WHERE id = $1")
        .bind(first_command)
        .execute(pool)
        .await
        .expect("cancel first command");
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key) \
         VALUES ($1, $2, $3, 'run_task', 'active-run-task-2')",
    )
    .bind(new_id())
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("insert replacement active command");

    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, kind, idempotency_key) \
             VALUES ($1, $2, $3, 'merge_run', 'merge-without-run')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    let merge_one = new_id();
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, idempotency_key) \
         VALUES ($1, $2, $3, $4, 'merge_run', 'active-merge-1')",
    )
    .bind(merge_one)
    .bind(project)
    .bind(task)
    .bind(run)
    .execute(pool)
    .await
    .expect("insert active merge command");
    assert_db_error(
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, idempotency_key) \
             VALUES ($1, $2, $3, $4, 'merge_run', 'active-merge-2')",
        )
        .bind(new_id())
        .bind(project)
        .bind(task)
        .bind(run)
        .execute(pool)
        .await,
        "23505",
    );
    sqlx::query("UPDATE worker_commands SET status = 'failed' WHERE id = $1")
        .bind(merge_one)
        .execute(pool)
        .await
        .expect("fail first merge command");
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, idempotency_key) \
         VALUES ($1, $2, $3, $4, 'merge_run', 'active-merge-2')",
    )
    .bind(new_id())
    .bind(project)
    .bind(task)
    .bind(run)
    .execute(pool)
    .await
    .expect("insert replacement merge command");

    // Events: immutable, typed, bounded, redacted before insert by service, validated by CHECKs.
    let event_id = new_id();
    sqlx::query(
        "INSERT INTO events (event_id, type, actor_type, actor_id, project_id, task_id, payload) \
         VALUES ($1, 'task.status_changed', 'user', $2, $3, $4, '{\"to_status\":\"ready\"}'::jsonb)",
    )
    .bind(event_id)
    .bind(account.to_string())
    .bind(project)
    .bind(task)
    .execute(pool)
    .await
    .expect("insert event");
    assert_db_error(
        sqlx::query("UPDATE events SET payload = '{}'::jsonb WHERE event_id = $1")
            .bind(event_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("DELETE FROM events WHERE event_id = $1")
            .bind(event_id)
            .execute(pool)
            .await,
        "42501",
    );
    assert_db_error(
        sqlx::query("TRUNCATE TABLE events").execute(pool).await,
        "42501",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO events (event_id, type, actor_type, actor_id) \
             VALUES ($1, 'Bad Type', 'user', 'actor')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO events (event_id, type, actor_type, actor_id) \
             VALUES ($1, 'task.updated', 'robot', 'actor')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO events (event_id, type, actor_type, actor_id, payload) \
             VALUES ($1, 'task.updated', 'user', 'actor', '[]'::jsonb)",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23514",
    );
    let oversized = format!("{{\"blob\":\"{}\"}}", "x".repeat(70_000));
    assert_db_error(
        sqlx::query(
            "INSERT INTO events (event_id, type, actor_type, actor_id, payload) \
             VALUES ($1, 'task.updated', 'user', 'actor', $2::jsonb)",
        )
        .bind(new_id())
        .bind(oversized)
        .execute(pool)
        .await,
        "23514",
    );
    sqlx::query(
        "INSERT INTO events (event_id, type, actor_type, actor_id, dedupe_key) \
         VALUES ($1, 'task.updated', 'user', 'actor', 'dup-key')",
    )
    .bind(new_id())
    .execute(pool)
    .await
    .expect("insert dedupe event");
    assert_db_error(
        sqlx::query(
            "INSERT INTO events (event_id, type, actor_type, actor_id, dedupe_key) \
             VALUES ($1, 'task.updated', 'user', 'actor', 'dup-key')",
        )
        .bind(new_id())
        .execute(pool)
        .await,
        "23505",
    );

    // Review decision checks.
    assert_db_error(
        sqlx::query(
            "INSERT INTO review_decisions (id, run_id, task_id, source, verdict) \
             VALUES ($1, $2, $3, 'robot', 'approve')",
        )
        .bind(new_id())
        .bind(run)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO review_decisions (id, run_id, task_id, source, verdict) \
             VALUES ($1, $2, $3, 'system', 'maybe')",
        )
        .bind(new_id())
        .bind(run)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );
    assert_db_error(
        sqlx::query(
            "INSERT INTO review_decisions (id, run_id, task_id, source, verdict) \
             VALUES ($1, $2, $3, 'human', 'approve')",
        )
        .bind(new_id())
        .bind(run)
        .bind(task)
        .execute(pool)
        .await,
        "23514",
    );

    // Project loop checks and seeding: `stopped` is a valid lifecycle state; unknown values are
    // rejected by the check constraint.
    sqlx::query("UPDATE project_loops SET state = 'stopped' WHERE project_id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("stopped loop state accepted");
    assert_db_error(
        sqlx::query("UPDATE project_loops SET state = 'bogus' WHERE project_id = $1")
            .bind(project)
            .execute(pool)
            .await,
        "23514",
    );
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(pool)
            .await
            .expect("seeded loop row");
    assert_eq!(loop_state, "stopped");

    // Run timestamp CHECK rejects finished before started.
    assert_db_error(
        sqlx::query("UPDATE runs SET started_at = $1, finished_at = $2 WHERE id = $3")
            .bind(OffsetDateTime::now_utc())
            .bind(OffsetDateTime::now_utc() - time::Duration::seconds(10))
            .bind(run)
            .execute(pool)
            .await,
        "23514",
    );
    let _worker = insert_worker(pool, "schema-worker").await;

    db.cleanup().await.expect("cleanup");
}
