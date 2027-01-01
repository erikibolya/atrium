//! P3-08 real-PostgreSQL tests: exact project metrics, UTC day/hour boundaries, window filters,
//! idempotent ledger accounting with unknown cost separation, worker/queue health snapshots with
//! injected now, snapshot consistency under concurrent mutation, project isolation and read-only
//! behavior.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments
)]

mod p3_08_support;
mod support;

use atrium_contracts::common::TokenUsage;
use atrium_contracts::metrics::{
    MetricsBucket, MetricsQuery, OpsQueueView, OpsWorkersView, WorkerHealthStatus,
};
use atrium_contracts::ops::ProjectLoopState as WireLoopState;
use atrium_contracts::time::Timestamp;
use atrium_core::redaction::RedactionConfig;
use atrium_server::budgets::{
    NewSpendEntry, RunSpendRecord, append_spend_entry_in_tx, record_run_spend_in_tx,
};
use atrium_server::metrics::MetricsService;
use atrium_server::metrics::service::set_repeatable_read_read_only;
use serde_json::json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p3_08_support::{dt, seed_account, seed_project};
use support::db::migrated_test_db_or_skip;

#[tokio::test]
async fn verification_metrics_follow_only_the_latest_task_receipt() {
    let Some(db) =
        migrated_test_db_or_skip("verification_metrics_follow_only_the_latest_task_receipt").await
    else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "verify@example.test", "owner").await;
    let project = seed_project(pool, "verify", "Verify", owner).await;
    let task = insert_task(pool, project, "Verify", "ready", 0, 0, 0, None, None).await;
    let from = "2026-12-15T10:00:00.000Z";
    let to = "2026-12-15T11:00:00.000Z";
    let service = MetricsService::new(pool.clone());
    let window = query(from, to, MetricsBucket::Hour);
    let mut passed = 0;
    let mut failed = 0;
    let mut not_run = 0;
    for (attempt, exit, receipt, timeout) in [
        (1, Some(0), json!({"verify":{"timed_out":true}}), true),
        (
            2,
            None,
            json!({"result":{"run_task":{"payload":{"verify":{"timed_out":true}}}}}),
            true,
        ),
        (3, Some(0), json!({"timed_out":true}), true),
        (4, None, json!({"timed_out":true}), false),
        (5, Some(0), json!({"timed_out":true,"verify":{}}), false),
        (
            6,
            Some(0),
            json!({"stats":{"timed_out":true},"verify":{"timed_out":"true"}}),
            false,
        ),
    ] {
        let run = insert_run(
            pool,
            task,
            attempt,
            "cancelled",
            None,
            None,
            exit,
            None,
            from,
            None,
            None,
        )
        .await;
        // Earlier receipt disagrees; later merge and result-less task must be ignored.
        for (kind, result, created) in [
            (
                "run_task",
                Some(json!({"verify":{"timed_out":!timeout}})),
                from,
            ),
            ("run_task", Some(receipt), to),
            (
                "merge_run",
                Some(json!({"verify":{"timed_out":!timeout}})),
                "2026-12-15T12:00:00.000Z",
            ),
            ("run_task", None, "2026-12-15T13:00:00.000Z"),
        ] {
            sqlx::query(
                "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
                 idempotency_key, result, created_at) VALUES ($1,$2,$3,$4,$5,'completed',$6,$7,$8)",
            )
            .bind(Uuid::now_v7())
            .bind(project)
            .bind(task)
            .bind(run)
            .bind(kind)
            .bind(format!("{run}:{created}"))
            .bind(result)
            .bind(dt(created))
            .execute(pool)
            .await
            .expect("store receipt");
        }
        if timeout {
            failed += 1;
        } else if exit.is_some() {
            passed += 1;
        } else {
            not_run += 1;
        }
        let runs = service
            .load_project_metrics(project, &window, dt(to))
            .await
            .expect("metrics")
            .runs;
        let v = runs.verify;
        assert_eq!(
            (v.passed, v.failed, v.not_run),
            (passed, failed, not_run),
            "attempt {attempt}"
        );
        assert_eq!(runs.total_runs, passed + failed + not_run);
    }
}

#[tokio::test]
async fn verification_metrics_recover_only_integer_receipt_exits() {
    let Some(db) = migrated_test_db_or_skip("verification_metrics_receipt_exits").await else {
        return;
    };
    let pool = db.pool();
    let owner = seed_account(pool, "history@example.test", "owner").await;
    let project = seed_project(pool, "history", "History", owner).await;
    let task = insert_task(pool, project, "History", "ready", 0, 0, 0, None, None).await;
    let from = "2026-12-15T10:00:00.000Z";
    let to = "2026-12-15T11:00:00.000Z";
    let run = insert_run(
        pool,
        task,
        1,
        "cancelled",
        None,
        None,
        None,
        None,
        from,
        None,
        None,
    )
    .await;
    let service = MetricsService::new(pool.clone());
    let window = query(from, to, MetricsBucket::Hour);
    let pass = (1, 0, 0);
    let fail = (0, 1, 0);
    let unknown = (0, 0, 1);
    for (number, (stored, body, expected)) in [
        (
            None,
            r#"{"result":{"run_task":{"payload":{"verify":{"exit_code":0}}}}}"#,
            pass,
        ),
        (
            None,
            r#"{"payload":{"verify":{"exit_code":2,"timed_out":false}}}"#,
            fail,
        ),
        (None, r#"{"verify":{"exit_code":0,"timed_out":true}}"#, fail),
        (Some(0), r#"{"verify":{"exit_code":1}}"#, pass),
        (Some(2), r#"{"verify":{"exit_code":0}}"#, fail),
        (
            None,
            r#"{"result":{"verify":{"exit_code":0}},"payload":{"verify":{"exit_code":2}}}"#,
            pass,
        ),
        (
            None,
            r#"{"result":null,"run_task":{"timed_out":true,"verify":{"exit_code":0}}}"#,
            pass,
        ),
        (
            None,
            r#"{"exit_code":0,"stats":{"verify":{"exit_code":2}}}"#,
            unknown,
        ),
        (None, r#"{"verify":{"exit_code":-2147483648}}"#, fail),
        (None, r#"{"verify":{"exit_code":2147483647}}"#, fail),
        (None, r#"{"verify":{"exit_code":-2147483649}}"#, unknown),
        (None, r#"{"verify":{"exit_code":2147483648}}"#, unknown),
        (None, r#"{"verify":{"exit_code":1e100000}}"#, unknown),
        (None, r#"{"verify":{"exit_code":0.0}}"#, unknown),
        (None, r#"{"verify":{"exit_code":1.5}}"#, unknown),
        (None, r#"{"verify":{"exit_code":"0"}}"#, unknown),
        (None, r#"{"verify":{"exit_code":false}}"#, unknown),
        (None, r#"{"verify":{"exit_code":null}}"#, unknown),
        (
            None,
            r#"{"verify":{"exit_code":"0","timed_out":true}}"#,
            fail,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query("UPDATE runs SET verify_exit_code=$2 WHERE id=$1")
            .bind(run)
            .bind(stored)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status,
             idempotency_key, result, created_at)
             VALUES ($1,$2,$3,$4,'run_task','completed',$5,$6::text::jsonb,$7)",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(task)
        .bind(run)
        .bind(format!("{run}:{number}"))
        .bind(body)
        .bind(dt(from) + time::Duration::seconds(i64::try_from(number).unwrap()))
        .execute(pool)
        .await
        .unwrap();
        let v = service
            .load_project_metrics(project, &window, dt(to))
            .await
            .unwrap()
            .runs
            .verify;
        assert_eq!(
            (v.passed, v.failed, v.not_run),
            expected,
            "{stored:?}: {body}"
        );
        assert_eq!(v.total, 1);
    }
}

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("timestamp")
}

fn query(from: &str, to: &str, bucket: MetricsBucket) -> MetricsQuery {
    MetricsQuery {
        team_id: None,
        from: Some(ts(from)),
        to: Some(ts(to)),
        bucket: Some(bucket),
    }
}

async fn insert_task(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    status: &str,
    attempts: i32,
    infra: i32,
    same_streak: i32,
    feedback: Option<&str>,
    attention: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, attempts_used, infra_attempts, \
         same_signature_streak, last_feedback_signature, needs_attention_reason) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(project)
    .bind(title)
    .bind(status)
    .bind(attempts)
    .bind(infra)
    .bind(same_streak)
    .bind(feedback)
    .bind(attention)
    .execute(pool)
    .await
    .expect("insert task");
    id
}

#[allow(clippy::too_many_arguments)]
async fn insert_run(
    pool: &PgPool,
    task: Uuid,
    attempt: i32,
    status: &str,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
    verify_exit: Option<i32>,
    merge_commit: Option<&str>,
    created: &str,
    started: Option<&str>,
    finished: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    let created = dt(created);
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         verify_exit_code, merge_commit, started_at, finished_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $11)",
    )
    .bind(id)
    .bind(task)
    .bind(attempt)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(verify_exit)
    .bind(merge_commit)
    .bind(started.map(dt))
    .bind(finished.map(dt))
    .bind(created)
    .execute(pool)
    .await
    .expect("insert run");
    id
}

async fn insert_review(
    pool: &PgPool,
    run: Uuid,
    task: Uuid,
    source: &str,
    verdict: &str,
    signature: Option<&str>,
    actor_account: Option<Uuid>,
    created: &str,
) {
    sqlx::query(
        "INSERT INTO review_decisions (id, run_id, task_id, source, actor_account_id, verdict, \
         feedback_signature, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(run)
    .bind(task)
    .bind(source)
    .bind(actor_account)
    .bind(verdict)
    .bind(signature)
    .bind(dt(created))
    .execute(pool)
    .await
    .expect("insert review decision");
}

async fn insert_event(pool: &PgPool, project: Uuid, task: Option<Uuid>) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO events (event_id, type, project_id, task_id, actor_type, actor_id, payload) \
         VALUES ($1, 'task.updated', $2, $3, 'system', 'system', '{}'::jsonb) RETURNING seq",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("insert event")
}

async fn insert_worker(
    pool: &PgPool,
    key: &str,
    name: &str,
    status: &str,
    capacity: i32,
    heartbeat: Option<&str>,
    registered: &str,
    build_commit: &str,
    stale_build: bool,
    revoked_at: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, build_commit, platform, arch, \
         capacity_slots, status, last_heartbeat_at, registered_at, updated_at, revoked_at, \
         stale_build) \
         VALUES ($1, $2, $3, '0.1.0', $4, 'linux', 'x86_64', $5, $6, $7, $8, $8, $9, $10)",
    )
    .bind(id)
    .bind(key)
    .bind(name)
    .bind(build_commit)
    .bind(capacity)
    .bind(status)
    .bind(heartbeat.map(dt))
    .bind(dt(registered))
    .bind(revoked_at.map(dt))
    .bind(stale_build)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

#[allow(clippy::too_many_arguments)]
async fn insert_command(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    run: Option<Uuid>,
    kind: &str,
    status: &str,
    idempotency_key: &str,
    worker: Option<Uuid>,
    lease_expires_at: Option<&str>,
    created: &str,
    attempt: i32,
) -> Uuid {
    let id = Uuid::now_v7();
    let active = matches!(status, "claimed" | "running");
    let lease_id = active.then(Uuid::now_v7);
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
         idempotency_key, payload, worker_id, lease_id, lease_expires_at, attempt, created_at, \
         updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, '{}'::jsonb, $8, $9, $10, $11, $12, $12)",
    )
    .bind(id)
    .bind(project)
    .bind(task)
    .bind(run)
    .bind(kind)
    .bind(status)
    .bind(idempotency_key)
    .bind(worker)
    .bind(lease_id)
    .bind(lease_expires_at.map(dt))
    .bind(attempt)
    .bind(dt(created))
    .execute(pool)
    .await
    .expect("insert command");
    id
}

async fn append_adjustment(
    pool: &PgPool,
    project: Uuid,
    task: Uuid,
    key: &str,
    cost_micros: u64,
    tokens_in: u64,
    tokens_out: u64,
    occurred: &str,
) {
    let occurred = dt(occurred);
    let mut tx = pool.begin().await.expect("tx");
    append_spend_entry_in_tx(
        &mut tx,
        &NewSpendEntry {
            project_id: project,
            task_id: Some(task),
            design_generation_job_id: None,
            run_id: None,
            attempt: None,
            source: "adjustment".to_owned(),
            idempotency_key: key.to_owned(),
            cost_micros,
            tokens_in,
            tokens_out,
            cost_known: true,
            tokens_known: true,
            occurred_at: occurred,
            created_at: occurred,
        },
    )
    .await
    .expect("append adjustment");
    tx.commit().await.expect("commit adjustment");
}

struct ProjectFixture {
    project: Uuid,
    other_project: Uuid,
    task_ready: Uuid,
    now: OffsetDateTime,
}

async fn seed_project_fixture(pool: &PgPool) -> ProjectFixture {
    let owner = seed_account(pool, "p308-db-owner@example.test", "owner").await;
    let project = seed_project(pool, "p308-db", "Metrics Project", owner).await;
    let other_project = seed_project(pool, "p308-db-other", "Other Metrics Project", owner).await;
    let task_blocked = insert_task(
        pool,
        project,
        "Blocked task",
        "blocked",
        2,
        1,
        2,
        Some("sig-a"),
        Some("max_attempts"),
    )
    .await;
    let task_done = insert_task(pool, project, "Done task", "done", 1, 0, 0, None, None).await;
    let task_ready = insert_task(pool, project, "Ready task", "ready", 0, 0, 0, None, None).await;
    let task_attention = insert_task(
        pool,
        project,
        "Attention ready task",
        "ready",
        0,
        0,
        0,
        None,
        Some("reviewer_config_failed"),
    )
    .await;
    let task_backlog = insert_task(
        pool,
        project,
        "Backlog task",
        "backlog",
        0,
        0,
        0,
        None,
        None,
    )
    .await;
    let task_running = insert_task(
        pool,
        project,
        "Running task",
        "running",
        0,
        0,
        0,
        None,
        None,
    )
    .await;

    // In-window runs (created_at in [2026-12-15T10:00, 13:00)).
    let run_a = insert_run(
        pool,
        task_done,
        1,
        "succeeded",
        None,
        None,
        Some(0),
        Some("merge111"),
        "2026-12-15T10:05:00.000Z",
        Some("2026-12-15T10:10:00.000Z"),
        Some("2026-12-15T10:15:00.000Z"),
    )
    .await;
    let _run_g = insert_run(
        pool,
        task_done,
        2,
        "succeeded",
        None,
        None,
        Some(0),
        None,
        "2026-12-15T09:50:00.000Z",
        Some("2026-12-15T09:55:00.000Z"),
        Some("2026-12-15T10:30:00.000Z"),
    )
    .await;
    let _run_h = insert_run(
        pool,
        task_done,
        3,
        "cancelled",
        None,
        None,
        None,
        None,
        "2026-12-15T10:00:00.000Z",
        Some("2026-12-15T10:01:00.000Z"),
        Some("2026-12-15T10:45:00.000Z"),
    )
    .await;
    let run_b = insert_run(
        pool,
        task_blocked,
        1,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some(2),
        None,
        "2026-12-15T10:55:00.000Z",
        Some("2026-12-15T11:00:00.000Z"),
        Some("2026-12-15T11:05:00.000Z"),
    )
    .await;
    let run_c = insert_run(
        pool,
        task_blocked,
        2,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        None,
        "2026-12-15T11:25:00.000Z",
        Some("2026-12-15T11:30:00.000Z"),
        Some("2026-12-15T11:40:00.000Z"),
    )
    .await;
    let run_d = insert_run(
        pool,
        task_ready,
        1,
        "running",
        None,
        None,
        None,
        None,
        "2026-12-15T12:00:00.000Z",
        Some("2026-12-15T12:10:00.000Z"),
        None,
    )
    .await;
    let _run_e = insert_run(
        pool,
        task_attention,
        1,
        "starting",
        None,
        None,
        None,
        None,
        "2026-12-15T12:20:00.000Z",
        None,
        None,
    )
    .await;
    let run_m = insert_run(
        pool,
        task_backlog,
        1,
        "failed",
        Some("review_rejection"),
        Some("review_rejected"),
        None,
        None,
        "2026-12-15T12:40:00.000Z",
        Some("2026-12-15T12:41:00.000Z"),
        Some("2026-12-15T12:42:00.000Z"),
    )
    .await;
    // Outside the explicit [10:00, 13:00) window (before / exactly at exclusive `to`).
    let _run_f = insert_run(
        pool,
        task_running,
        1,
        "failed",
        Some("configuration"),
        Some("configuration_failed"),
        None,
        None,
        "2026-12-15T09:30:00.000Z",
        Some("2026-12-15T09:31:00.000Z"),
        Some("2026-12-15T09:32:00.000Z"),
    )
    .await;
    let _run_k = insert_run(
        pool,
        task_running,
        2,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        None,
        "2026-12-15T13:00:00.000Z",
        Some("2026-12-15T13:00:10.000Z"),
        Some("2026-12-15T13:00:20.000Z"),
    )
    .await;

    // Review decisions in/out of the window.
    insert_review(
        pool,
        run_a,
        task_done,
        "reviewer_agent",
        "approve",
        None,
        None,
        "2026-12-15T10:20:00.000Z",
    )
    .await;
    insert_review(
        pool,
        run_b,
        task_blocked,
        "reviewer_agent",
        "reject",
        Some("sig-b"),
        None,
        "2026-12-15T11:10:00.000Z",
    )
    .await;
    insert_review(
        pool,
        run_c,
        task_blocked,
        "reviewer_agent",
        "reject",
        Some("sig-b"),
        None,
        "2026-12-15T11:45:00.000Z",
    )
    .await;
    insert_review(
        pool,
        run_m,
        task_backlog,
        "human",
        "request_changes",
        Some("sig-c"),
        Some(owner),
        "2026-12-15T12:45:00.000Z",
    )
    .await;
    insert_review(
        pool,
        run_a,
        task_done,
        "reviewer_agent",
        "approve",
        Some("sig-x"),
        None,
        "2026-12-15T09:00:00.000Z",
    )
    .await;

    // Loop row fixed for deterministic summary assertions.
    sqlx::query(
        "UPDATE project_loops SET state = 'active', revision = 4, \
         updated_at = '2026-12-15T09:00:00.000Z' WHERE project_id = $1",
    )
    .bind(project)
    .execute(pool)
    .await
    .expect("update loop");

    // Commands for project loop summary: one queued, one active with valid lease.
    let worker = insert_worker(
        pool,
        "p308-project-worker",
        "Project worker",
        "idle",
        2,
        Some("2026-12-15T12:35:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    insert_command(
        pool,
        project,
        task_backlog,
        None,
        "run_task",
        "queued",
        "p308:cmd:q",
        None,
        None,
        "2026-12-15T12:30:00.000Z",
        0,
    )
    .await;
    insert_command(
        pool,
        project,
        task_ready,
        Some(run_d),
        "run_task",
        "running",
        "p308:cmd:a",
        Some(worker),
        Some("2026-12-15T12:45:00.000Z"),
        "2026-12-15T12:00:00.000Z",
        1,
    )
    .await;

    // Ledger entries (occurred_at in [10:00, 13:00) except outside Dec 14 23:30).
    let usage_a = TokenUsage {
        input_tokens: 400,
        output_tokens: 100,
        cost_micros: 125_000,
    };
    let record_a = || RunSpendRecord {
        project_id: project,
        task_id: task_done,
        run_id: run_a,
        attempt: 1,
        usage: Some(usage_a),
        occurred_at: dt("2026-12-15T10:20:00.000Z"),
        source: None,
        actor: None,
    };
    let mut tx = pool.begin().await.expect("tx");
    let first = record_run_spend_in_tx(&mut tx, record_a())
        .await
        .expect("record run A spend");
    assert!(!first.replayed);
    tx.commit().await.expect("commit");
    let mut tx = pool.begin().await.expect("tx");
    let replay = record_run_spend_in_tx(&mut tx, record_a())
        .await
        .expect("replay run A spend");
    assert!(replay.replayed);
    assert_eq!(replay.entry.id, first.entry.id);
    tx.commit().await.expect("commit");

    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: task_blocked,
            run_id: run_b,
            attempt: 1,
            usage: Some(TokenUsage {
                input_tokens: 800,
                output_tokens: 200,
                cost_micros: 250_000,
            }),
            occurred_at: dt("2026-12-15T11:10:00.000Z"),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("record run B spend");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: project,
            task_id: task_blocked,
            run_id: run_c,
            attempt: 2,
            usage: None,
            occurred_at: dt("2026-12-15T11:45:00.000Z"),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("record unknown run C spend");
    tx.commit().await.expect("commit");
    append_adjustment(
        pool,
        project,
        task_ready,
        "p308:adjust:in",
        100,
        10,
        0,
        "2026-12-15T12:05:00.000Z",
    )
    .await;
    append_adjustment(
        pool,
        project,
        task_ready,
        "p308:adjust:outside",
        999,
        1,
        1,
        "2026-12-14T23:30:00.000Z",
    )
    .await;

    // Other project data must never leak into project P metrics.
    let other_task = insert_task(
        pool,
        other_project,
        "Other task",
        "done",
        1,
        0,
        0,
        None,
        None,
    )
    .await;
    let other_run = insert_run(
        pool,
        other_task,
        1,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        None,
        "2026-12-15T10:30:00.000Z",
        Some("2026-12-15T10:30:00.000Z"),
        Some("2026-12-15T10:35:00.000Z"),
    )
    .await;
    let mut tx = pool.begin().await.expect("tx");
    record_run_spend_in_tx(
        &mut tx,
        RunSpendRecord {
            project_id: other_project,
            task_id: other_task,
            run_id: other_run,
            attempt: 1,
            usage: Some(TokenUsage {
                input_tokens: 100,
                output_tokens: 50,
                cost_micros: 50_000,
            }),
            occurred_at: dt("2026-12-15T10:30:00.000Z"),
            source: None,
            actor: None,
        },
    )
    .await
    .expect("record other project spend");
    tx.commit().await.expect("commit");

    insert_event(pool, project, Some(task_done)).await;
    insert_event(pool, project, Some(task_blocked)).await;
    insert_event(pool, other_project, Some(other_task)).await;

    ProjectFixture {
        project,
        other_project,
        task_ready,
        now: dt("2026-12-15T12:35:56.789Z"),
    }
}

async fn domain_state_snapshot(pool: &PgPool) -> Vec<i64> {
    let row = sqlx::query(
        "SELECT \
            (SELECT count(*) FROM projects)::bigint AS projects, \
            (SELECT count(*) FROM tasks)::bigint AS tasks, \
            (SELECT count(*) FROM runs)::bigint AS runs, \
            (SELECT count(*) FROM worker_commands)::bigint AS commands, \
            (SELECT count(*) FROM workers)::bigint AS workers, \
            (SELECT count(*) FROM events)::bigint AS events, \
            (SELECT count(*) FROM audit_events)::bigint AS audits, \
            (SELECT count(*) FROM spend_ledger)::bigint AS ledger, \
            (SELECT COALESCE(SUM(cost_micros), 0)::bigint FROM spend_ledger) AS ledger_cost, \
            (SELECT count(*) FROM review_decisions)::bigint AS reviews, \
            (SELECT count(*) FROM project_loops)::bigint AS loops",
    )
    .fetch_one(pool)
    .await
    .expect("state snapshot");
    [
        "projects",
        "tasks",
        "runs",
        "commands",
        "workers",
        "events",
        "audits",
        "ledger",
        "ledger_cost",
        "reviews",
        "loops",
    ]
    .into_iter()
    .map(|column| row.get::<i64, _>(column))
    .collect()
}

#[tokio::test]
async fn project_metrics_exact_values_windows_ledger_idempotency_and_isolation() {
    let Some(db) = migrated_test_db_or_skip(
        "project_metrics_exact_values_windows_ledger_idempotency_and_isolation",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let fx = seed_project_fixture(&pool).await;
    let before = domain_state_snapshot(&pool).await;
    let service = MetricsService::new(pool.clone()).with_expected_commit(Some("expected-commit"));
    let window = query(
        "2026-12-15T10:00:00.000Z",
        "2026-12-15T13:00:00.000Z",
        MetricsBucket::Hour,
    );

    let view = service
        .load_project_metrics(fx.project, &window, fx.now)
        .await
        .expect("project metrics");
    assert_eq!(view.project_id.as_uuid(), fx.project);
    assert_eq!(view.server_time, ts("2026-12-15T12:35:56.789Z"));
    assert_eq!(view.as_of, view.server_time);
    let max_seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(seq), 0)::bigint FROM events WHERE project_id = $1",
    )
    .bind(fx.project)
    .fetch_one(&pool)
    .await
    .expect("project max seq");
    assert_eq!(view.as_of_seq, u64::try_from(max_seq).expect("seq"));
    assert_eq!(view.window.from, ts("2026-12-15T10:00:00.000Z"));
    assert_eq!(view.window.to, ts("2026-12-15T13:00:00.000Z"));
    assert_eq!(view.window.bucket, MetricsBucket::Hour);

    // Runs: 7 created in [10:00, 13:00); F (09:30), G (09:50), K (13:00) excluded.
    let runs = &view.runs;
    assert_eq!(runs.total_runs, 7);
    assert_eq!(runs.tasks_with_runs, 5);
    assert_eq!(runs.by_status.starting, 1);
    assert_eq!(runs.by_status.running, 1);
    assert_eq!(runs.by_status.waiting_for_approval, 0);
    assert_eq!(runs.by_status.succeeded, 1);
    assert_eq!(runs.by_status.failed, 3);
    assert_eq!(runs.by_status.cancelled, 1);
    assert_eq!(runs.by_status.total, 7);
    assert!(runs.by_status.is_consistent());
    assert_eq!(runs.active_runs, 2);
    assert_eq!(runs.completed_runs, 5);
    assert_eq!(runs.retry_runs, 2);
    assert_eq!(runs.max_attempt_number, 3);
    assert_eq!(runs.verify.passed, 1);
    assert_eq!(runs.verify.failed, 1);
    assert_eq!(runs.verify.not_run, 5);
    assert_eq!(runs.verify.total, 7);
    assert_eq!(runs.durations.started_runs, 6);
    assert_eq!(runs.durations.finished_runs, 5);
    assert_eq!(runs.durations.timed_runs, 5);
    assert_eq!(runs.durations.total_ms, 3_900_000);
    assert_eq!(runs.durations.average_ms, 780_000);
    assert_eq!(runs.durations.max_ms, 2_640_000);
    assert_eq!(runs.merged_runs, 1);

    // Throughput buckets include G's finish inside the window even though G was created earlier.
    assert_eq!(view.throughput.len(), 3);
    let t10 = &view.throughput[0];
    assert_eq!(t10.bucket_start, ts("2026-12-15T10:00:00.000Z"));
    assert_eq!(t10.bucket_end, ts("2026-12-15T11:00:00.000Z"));
    assert_eq!(
        (
            t10.runs_started,
            t10.runs_finished,
            t10.runs_succeeded,
            t10.runs_failed,
            t10.runs_cancelled
        ),
        (2, 3, 2, 0, 1)
    );
    let t11 = &view.throughput[1];
    assert_eq!(
        (
            t11.runs_started,
            t11.runs_finished,
            t11.runs_succeeded,
            t11.runs_failed,
            t11.runs_cancelled
        ),
        (2, 2, 0, 2, 0)
    );
    let t12 = &view.throughput[2];
    assert_eq!(
        (
            t12.runs_started,
            t12.runs_finished,
            t12.runs_succeeded,
            t12.runs_failed,
            t12.runs_cancelled
        ),
        (2, 1, 0, 1, 0)
    );

    // Task current snapshot counters.
    let tasks = &view.tasks;
    assert_eq!(tasks.total_tasks, 6);
    assert_eq!(tasks.by_status.backlog, 1);
    assert_eq!(tasks.by_status.ready, 2);
    assert_eq!(tasks.by_status.running, 1);
    assert_eq!(tasks.by_status.review, 0);
    assert_eq!(tasks.by_status.done, 1);
    assert_eq!(tasks.by_status.blocked, 1);
    assert_eq!(tasks.by_status.cancelled, 0);
    assert!(tasks.by_status.is_consistent());
    assert_eq!(tasks.blocked_tasks, 1);
    assert_eq!(tasks.needs_attention_tasks, 2);
    assert_eq!(tasks.repeated_failure_tasks, 1);
    assert_eq!(tasks.tasks_with_feedback_signature, 1);
    assert_eq!(tasks.tasks_with_agent_attempts, 2);
    assert_eq!(tasks.tasks_with_infra_attempts, 1);
    assert_eq!(tasks.agent_attempts_total, 3);
    assert_eq!(tasks.infra_attempts_total, 1);

    // Failure split from stored failure_class/failure_reason (never SQL pattern matching).
    let failures = &view.failures;
    assert_eq!(failures.classified_failures, 3);
    assert_eq!(failures.infrastructure, 1);
    assert_eq!(failures.task_attributable, 1);
    assert_eq!(failures.review_rejection, 1);
    assert_eq!(failures.configuration, 0);
    assert_eq!(failures.non_infrastructure, 2);
    let reasons: Vec<(&str, u64)> = failures
        .by_reason
        .iter()
        .map(|entry| (entry.reason.as_str(), entry.count))
        .collect();
    assert_eq!(
        reasons,
        vec![("timeout", 1), ("verify_failed", 1), ("review_rejected", 1)]
    );

    // Reviews in window.
    let reviews = &view.reviews;
    assert_eq!(reviews.total_decisions, 4);
    assert_eq!(reviews.approve, 1);
    assert_eq!(reviews.reject, 2);
    assert_eq!(reviews.request_changes, 1);
    assert_eq!(reviews.reviewer_agent, 3);
    assert_eq!(reviews.human, 1);
    assert_eq!(reviews.system, 0);
    assert_eq!(reviews.with_feedback_signature, 3);
    assert_eq!(reviews.distinct_feedback_signatures, 2);

    // Cost from spend_ledger integer micros, idempotent replay not double-counted, unknown separate.
    let cost = &view.cost;
    assert_eq!(cost.entries, 4);
    assert_eq!(cost.cost_micros, 375_100);
    assert_eq!(cost.tokens_in, 1_210);
    assert_eq!(cost.tokens_out, 300);
    assert_eq!(cost.total_tokens, 1_510);
    assert_eq!(cost.known_cost_entries, 3);
    assert_eq!(cost.unknown_cost_entries, 1);
    assert_eq!(cost.known_token_entries, 3);
    assert_eq!(cost.unknown_token_entries, 1);
    assert_eq!(cost.by_bucket.len(), 3);
    assert_eq!(cost.by_bucket[0].entries, 1);
    assert_eq!(cost.by_bucket[0].cost_micros, 125_000);
    assert_eq!(cost.by_bucket[0].unknown_cost_entries, 0);
    assert_eq!(cost.by_bucket[1].entries, 2);
    assert_eq!(cost.by_bucket[1].cost_micros, 250_000);
    assert_eq!(cost.by_bucket[1].unknown_cost_entries, 1);
    assert_eq!(cost.by_bucket[1].unknown_token_entries, 1);
    assert_eq!(cost.by_bucket[2].entries, 1);
    assert_eq!(cost.by_bucket[2].cost_micros, 100);
    assert_eq!(cost.by_bucket[2].tokens_in, 10);

    // Loop summary plus task/command counters from the same snapshot.
    let loop_summary = &view.loop_summary;
    assert_eq!(loop_summary.state, WireLoopState::Active);
    assert_eq!(loop_summary.revision, 4);
    assert_eq!(loop_summary.updated_at, ts("2026-12-15T09:00:00.000Z"));
    assert_eq!(loop_summary.ready_tasks, 2);
    assert_eq!(loop_summary.running_tasks, 1);
    assert_eq!(loop_summary.blocked_tasks, 1);
    assert_eq!(loop_summary.needs_attention_tasks, 2);
    assert_eq!(loop_summary.queued_commands, 1);
    assert_eq!(loop_summary.active_commands, 1);

    // Narrow [10:00, 11:00) window: H at exactly `from` is included; B created 10:55 included,
    // C created 11:25 excluded; throughput includes G's 10:30 finish.
    let narrow = service
        .load_project_metrics(
            fx.project,
            &query(
                "2026-12-15T10:00:00.000Z",
                "2026-12-15T11:00:00.000Z",
                MetricsBucket::Hour,
            ),
            fx.now,
        )
        .await
        .expect("narrow metrics");
    assert_eq!(narrow.runs.total_runs, 3);
    assert_eq!(narrow.runs.by_status.succeeded, 1);
    assert_eq!(narrow.runs.by_status.failed, 1);
    assert_eq!(narrow.runs.by_status.cancelled, 1);
    assert_eq!(narrow.runs.tasks_with_runs, 2);
    assert_eq!(narrow.runs.retry_runs, 1);
    assert_eq!(narrow.runs.max_attempt_number, 3);
    assert_eq!(narrow.runs.verify.passed, 1);
    assert_eq!(narrow.runs.verify.failed, 1);
    assert_eq!(narrow.runs.verify.not_run, 1);
    assert_eq!(narrow.runs.durations.timed_runs, 3);
    assert_eq!(narrow.runs.durations.total_ms, 3_240_000);
    assert_eq!(narrow.runs.durations.average_ms, 1_080_000);
    assert_eq!(narrow.runs.durations.max_ms, 2_640_000);
    assert_eq!(narrow.throughput.len(), 1);
    assert_eq!(narrow.throughput[0].runs_started, 2);
    assert_eq!(narrow.throughput[0].runs_finished, 3);
    assert_eq!(narrow.throughput[0].runs_succeeded, 2);
    assert_eq!(narrow.throughput[0].runs_failed, 0);
    assert_eq!(narrow.throughput[0].runs_cancelled, 1);
    assert_eq!(narrow.cost.entries, 1);
    assert_eq!(narrow.cost.cost_micros, 125_000);
    assert_eq!(narrow.reviews.total_decisions, 1);
    assert_eq!(narrow.reviews.approve, 1);
    assert_eq!(narrow.reviews.with_feedback_signature, 0);

    // UTC day window Dec 14 includes the 23:30 UTC ledger entry (inclusive of Dec 14 day bucket)
    // and excludes Dec 15 entries; current tasks/loop are snapshot values not window-filtered.
    let day14 = service
        .load_project_metrics(
            fx.project,
            &query(
                "2026-12-14T00:00:00.000Z",
                "2026-12-15T00:00:00.000Z",
                MetricsBucket::Day,
            ),
            fx.now,
        )
        .await
        .expect("day14 metrics");
    assert_eq!(day14.throughput.len(), 1);
    assert_eq!(
        day14.throughput[0].bucket_start,
        ts("2026-12-14T00:00:00.000Z")
    );
    assert_eq!(
        day14.throughput[0].bucket_end,
        ts("2026-12-15T00:00:00.000Z")
    );
    assert_eq!(day14.runs.total_runs, 0);
    assert_eq!(day14.cost.entries, 1);
    assert_eq!(day14.cost.cost_micros, 999);
    assert_eq!(day14.cost.tokens_in, 1);
    assert_eq!(day14.cost.tokens_out, 1);
    assert_eq!(day14.cost.total_tokens, 2);
    assert_eq!(day14.tasks.total_tasks, 6);

    // Empty window produces zero runs/costs and zero-filled buckets.
    let empty = service
        .load_project_metrics(
            fx.project,
            &query(
                "2026-12-16T00:00:00.000Z",
                "2026-12-16T03:00:00.000Z",
                MetricsBucket::Hour,
            ),
            fx.now,
        )
        .await
        .expect("empty metrics");
    assert_eq!(empty.runs.total_runs, 0);
    assert_eq!(empty.throughput.len(), 3);
    assert!(
        empty
            .throughput
            .iter()
            .all(|bucket| bucket.runs_started == 0 && bucket.runs_finished == 0)
    );
    assert_eq!(empty.cost.entries, 0);
    assert_eq!(empty.cost.cost_micros, 0);
    assert_eq!(empty.cost.by_bucket.len(), 3);
    assert!(
        empty
            .cost
            .by_bucket
            .iter()
            .all(|bucket| bucket.entries == 0)
    );

    // Project isolation: other project metrics contain only its own task/run/ledger data.
    let other = service
        .load_project_metrics(fx.other_project, &window, fx.now)
        .await
        .expect("other project metrics");
    assert_eq!(other.project_id.as_uuid(), fx.other_project);
    assert_eq!(other.runs.total_runs, 1);
    assert_eq!(other.runs.by_status.failed, 1);
    assert_eq!(other.failures.infrastructure, 1);
    assert_eq!(other.failures.task_attributable, 0);
    assert_eq!(other.tasks.total_tasks, 1);
    assert_eq!(other.tasks.by_status.done, 1);
    assert_eq!(other.cost.entries, 1);
    assert_eq!(other.cost.cost_micros, 50_000);
    assert_eq!(other.throughput.len(), 3);
    assert_eq!(other.throughput[0].runs_started, 1);
    assert_eq!(other.throughput[0].runs_finished, 1);
    assert_eq!(other.throughput[0].runs_failed, 1);
    let other_seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(seq), 0)::bigint FROM events WHERE project_id = $1",
    )
    .bind(fx.other_project)
    .fetch_one(&pool)
    .await
    .expect("other max seq");
    assert_eq!(other.as_of_seq, u64::try_from(other_seq).expect("seq"));

    // Read-only service calls (including Ops snapshots) do not mutate any domain/event/audit rows.
    let _ops_metrics = service
        .load_ops_metrics(&window, fx.now)
        .await
        .expect("ops metrics");
    let _ops_workers = service.load_ops_workers(fx.now).await.expect("ops workers");
    let _ops_queue = service.load_ops_queue(fx.now).await.expect("ops queue");
    let _ = fx.task_ready;
    assert_eq!(domain_state_snapshot(&pool).await, before);
}

#[tokio::test]
async fn metrics_snapshot_is_consistent_under_concurrent_mutation() {
    let Some(db) =
        migrated_test_db_or_skip("metrics_snapshot_is_consistent_under_concurrent_mutation").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "p308-snap-owner@example.test", "owner").await;
    let project = seed_project(&pool, "p308-snap", "Snapshot Project", owner).await;
    let task = insert_task(
        &pool,
        project,
        "Snapshot task",
        "ready",
        0,
        0,
        0,
        None,
        None,
    )
    .await;
    let _run = insert_run(
        &pool,
        task,
        1,
        "succeeded",
        None,
        None,
        Some(0),
        None,
        "2026-12-15T12:00:00.000Z",
        Some("2026-12-15T11:50:00.000Z"),
        Some("2026-12-15T12:00:00.000Z"),
    )
    .await;
    append_adjustment(
        &pool,
        project,
        task,
        "p308:snap:initial",
        100,
        10,
        2,
        "2026-12-15T12:05:00.000Z",
    )
    .await;

    let now = dt("2026-12-15T12:35:56.789Z");
    let window = query(
        "2026-12-15T10:00:00.000Z",
        "2026-12-15T13:00:00.000Z",
        MetricsBucket::Hour,
    );
    let service = MetricsService::new(pool.clone());

    let mut tx = pool.begin().await.expect("begin snapshot tx");
    set_repeatable_read_read_only(&mut tx)
        .await
        .expect("set snapshot mode");
    let isolation: String = sqlx::query_scalar("SHOW transaction_isolation")
        .fetch_one(tx.as_mut())
        .await
        .expect("isolation");
    assert_eq!(isolation, "repeatable read");
    let read_only: String = sqlx::query_scalar("SHOW transaction_read_only")
        .fetch_one(tx.as_mut())
        .await
        .expect("read_only");
    assert_eq!(read_only, "on");
    let initial = service
        .load_project_metrics_in_tx(&mut tx, project, &window, now)
        .await
        .expect("initial snapshot metrics");
    assert_eq!(initial.runs.total_runs, 1);
    assert_eq!(initial.tasks.by_status.ready, 1);
    assert_eq!(initial.cost.entries, 1);

    // Mutate on a separate connection while the snapshot transaction stays open.
    let pool_for_mutation = pool.clone();
    let mutation = tokio::spawn(async move {
        let task2 = insert_task(
            &pool_for_mutation,
            project,
            "Concurrent task",
            "blocked",
            2,
            0,
            2,
            Some("sig"),
            Some("max_attempts"),
        )
        .await;
        sqlx::query("UPDATE tasks SET status = 'done' WHERE id = $1")
            .bind(task)
            .execute(&pool_for_mutation)
            .await
            .expect("update task");
        let _run2 = insert_run(
            &pool_for_mutation,
            task2,
            1,
            "failed",
            Some("infrastructure"),
            Some("timeout"),
            None,
            None,
            "2026-12-15T12:10:00.000Z",
            Some("2026-12-15T12:10:00.000Z"),
            Some("2026-12-15T12:11:00.000Z"),
        )
        .await;
        append_adjustment(
            &pool_for_mutation,
            project,
            task2,
            "p308:snap:concurrent",
            500,
            5,
            5,
            "2026-12-15T12:15:00.000Z",
        )
        .await;
    });
    mutation.await.expect("concurrent mutation task");

    // The same repeatable-read transaction still sees the original snapshot across all queries.
    let still_initial = service
        .load_project_metrics_in_tx(&mut tx, project, &window, now)
        .await
        .expect("snapshot metrics after concurrent mutation");
    assert_eq!(still_initial, initial);
    tx.commit().await.expect("commit read-only snapshot");

    // A fresh snapshot sees the concurrent mutation.
    let updated = service
        .load_project_metrics(project, &window, now)
        .await
        .expect("fresh metrics");
    assert_eq!(updated.runs.total_runs, 2);
    assert_eq!(updated.runs.by_status.succeeded, 1);
    assert_eq!(updated.runs.by_status.failed, 1);
    assert_eq!(updated.tasks.total_tasks, 2);
    assert_eq!(updated.tasks.by_status.done, 1);
    assert_eq!(updated.tasks.by_status.blocked, 1);
    assert_eq!(updated.cost.entries, 2);
    assert_eq!(updated.cost.cost_micros, 600);
    assert_eq!(updated.failures.infrastructure, 1);
}

#[tokio::test]
async fn ops_workers_queue_and_global_metrics_snapshots_are_exact() {
    let Some(db) =
        migrated_test_db_or_skip("ops_workers_queue_and_global_metrics_snapshots_are_exact").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "p308-ops-owner@example.test", "owner").await;
    let project1 = seed_project(&pool, "p308-ops-1", "Ops Project One", owner).await;
    let secret_project_name = "Project atr_pat_TEST_p308_ops_secret".to_owned();
    let project2 = seed_project(&pool, "p308-ops-2", &secret_project_name, owner).await;
    let project3 = seed_project(&pool, "p308-ops-3", "Ops Project Three", owner).await;
    sqlx::query(
        "UPDATE project_loops SET state = 'active', revision = 1, \
         updated_at = '2026-12-15T09:00:00.000Z' WHERE project_id = $1",
    )
    .bind(project1)
    .execute(&pool)
    .await
    .expect("loop p1");
    sqlx::query(
        "UPDATE project_loops SET state = 'paused', revision = 2, \
         updated_at = '2026-12-15T09:05:00.000Z' WHERE project_id = $1",
    )
    .bind(project2)
    .execute(&pool)
    .await
    .expect("loop p2");
    sqlx::query(
        "UPDATE project_loops SET state = 'draining', revision = 3, \
         updated_at = '2026-12-15T09:10:00.000Z' WHERE project_id = $1",
    )
    .bind(project3)
    .execute(&pool)
    .await
    .expect("loop p3");

    // Tasks P1: 7 tasks; P2: 3 tasks.
    let p1_t1 = insert_task(&pool, project1, "P1 ready 1", "ready", 0, 0, 0, None, None).await;
    let p1_t2 = insert_task(
        &pool,
        project1,
        "P1 backlog",
        "backlog",
        0,
        0,
        0,
        None,
        None,
    )
    .await;
    let p1_t3 = insert_task(
        &pool,
        project1,
        "P1 running 1",
        "running",
        0,
        0,
        0,
        None,
        None,
    )
    .await;
    let p1_t4 = insert_task(
        &pool,
        project1,
        "P1 running 2",
        "running",
        0,
        0,
        0,
        None,
        None,
    )
    .await;
    let p1_t5 = insert_task(
        &pool,
        project1,
        "P1 blocked",
        "blocked",
        2,
        1,
        2,
        Some("sig"),
        Some("max_attempts"),
    )
    .await;
    let p1_t6 = insert_task(
        &pool,
        project1,
        "P1 attention ready",
        "ready",
        0,
        0,
        0,
        None,
        Some("reviewer_config_failed"),
    )
    .await;
    let p1_t7 = insert_task(&pool, project1, "P1 done", "done", 1, 0, 0, None, None).await;
    let p2_t1 = insert_task(&pool, project2, "P2 ready", "ready", 0, 0, 0, None, None).await;
    let p2_t2 = insert_task(
        &pool,
        project2,
        "P2 blocked",
        "blocked",
        0,
        0,
        0,
        None,
        Some("merge_conflict"),
    )
    .await;
    let _p2_t3 = insert_task(&pool, project2, "P2 done", "done", 0, 0, 0, None, None).await;

    // Workers (10): statuses, stale heartbeat boundary, revoked, never heartbeated.
    let w_idle = insert_worker(
        &pool,
        "p308-w-idle",
        "atr_pat_TEST_p308_worker_secret",
        "idle",
        2,
        Some("2026-12-15T12:34:30.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    let w_busy = insert_worker(
        &pool,
        "p308-w-busy",
        "Busy worker",
        "busy",
        3,
        Some("2026-12-15T12:34:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    let _w_draining = insert_worker(
        &pool,
        "p308-w-draining",
        "Draining worker",
        "draining",
        1,
        Some("2026-12-15T12:34:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    let w_updating = insert_worker(
        &pool,
        "p308-w-updating",
        "Updating worker",
        "updating",
        2,
        Some("2026-12-15T12:34:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "old-commit",
        true,
        None,
    )
    .await;
    let _w_degraded = insert_worker(
        &pool,
        "p308-w-degraded",
        "Degraded worker",
        "degraded",
        2,
        Some("2026-12-15T12:34:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    let _w_offline_stored = insert_worker(
        &pool,
        "p308-w-offline-stored",
        "Stored offline worker",
        "offline",
        4,
        Some("2026-12-15T12:34:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    let w_offline_stale = insert_worker(
        &pool,
        "p308-w-offline-stale",
        "Stale worker",
        "idle",
        4,
        Some("2026-12-15T12:29:59.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        true,
        None,
    )
    .await;
    let w_revoked = insert_worker(
        &pool,
        "p308-w-revoked",
        "Revoked worker",
        "busy",
        2,
        Some("2026-12-15T12:34:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        true,
        Some("2026-12-15T12:00:00.000Z"),
    )
    .await;
    let w_never = insert_worker(
        &pool,
        "p308-w-never",
        "Never heartbeated worker",
        "idle",
        1,
        None,
        "2026-12-15T12:34:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;
    let w_exact = insert_worker(
        &pool,
        "p308-w-exact",
        "Exact threshold worker",
        "idle",
        2,
        Some("2026-12-15T12:30:00.000Z"),
        "2026-12-15T10:00:00.000Z",
        "expected-commit",
        false,
        None,
    )
    .await;

    // Runs: r1 succeeded, r2 infrastructure failed (attempt 2), run_valid running, run_expired
    // running, run_orphan starting without any command; P1 has a waiting run too.
    let r1 = insert_run(
        &pool,
        p1_t7,
        1,
        "succeeded",
        None,
        None,
        Some(0),
        Some("mergeops"),
        "2026-12-15T11:00:00.000Z",
        Some("2026-12-15T11:00:00.000Z"),
        Some("2026-12-15T11:10:00.000Z"),
    )
    .await;
    let _r2 = insert_run(
        &pool,
        p1_t5,
        2,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        None,
        "2026-12-15T11:30:00.000Z",
        Some("2026-12-15T11:30:00.000Z"),
        Some("2026-12-15T11:35:00.000Z"),
    )
    .await;
    let run_valid = insert_run(
        &pool,
        p1_t3,
        1,
        "running",
        None,
        None,
        None,
        None,
        "2026-12-15T12:00:00.000Z",
        Some("2026-12-15T12:05:00.000Z"),
        None,
    )
    .await;
    let run_expired = insert_run(
        &pool,
        p1_t4,
        1,
        "running",
        None,
        None,
        None,
        None,
        "2026-12-15T12:00:00.000Z",
        Some("2026-12-15T12:05:00.000Z"),
        None,
    )
    .await;
    let _run_orphan = insert_run(
        &pool,
        p2_t2,
        1,
        "starting",
        None,
        None,
        None,
        None,
        "2026-12-15T12:10:00.000Z",
        None,
        None,
    )
    .await;

    // Commands (8): queued 2, claimed 1, running 2 (valid + expired), completed/failed/cancelled.
    let cmd_q_old = insert_command(
        &pool,
        project2,
        p2_t1,
        None,
        "run_task",
        "queued",
        "p308:ops:cmd:q_old",
        None,
        None,
        "2026-12-15T12:30:00.000Z",
        0,
    )
    .await;
    insert_command(
        &pool,
        project1,
        p1_t1,
        None,
        "run_task",
        "queued",
        "p308:ops:cmd:q_new",
        None,
        None,
        "2026-12-15T12:34:00.000Z",
        0,
    )
    .await;
    insert_command(
        &pool,
        project1,
        p1_t2,
        None,
        "run_task",
        "claimed",
        "p308:ops:cmd:claimed",
        Some(w_busy),
        Some("2026-12-15T12:45:00.000Z"),
        "2026-12-15T12:20:00.000Z",
        1,
    )
    .await;
    insert_command(
        &pool,
        project1,
        p1_t3,
        Some(run_valid),
        "run_task",
        "running",
        "p308:ops:cmd:valid",
        Some(w_idle),
        Some("2026-12-15T12:45:00.000Z"),
        "2026-12-15T12:05:00.000Z",
        1,
    )
    .await;
    insert_command(
        &pool,
        project1,
        p1_t4,
        Some(run_expired),
        "run_task",
        "running",
        "p308:ops:cmd:expired",
        Some(w_idle),
        Some("2026-12-15T12:45:00.000Z"),
        "2026-12-15T12:33:00.000Z",
        1,
    )
    .await;
    // Two recent renewals; the third long lease expires exactly at the snapshot.
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = lease_expires_at, updated_at = $1 \
         WHERE idempotency_key IN ('p308:ops:cmd:claimed', 'p308:ops:cmd:valid')",
    )
    .bind(dt("2026-12-15T12:34:00.000Z"))
    .execute(&pool)
    .await
    .unwrap();
    insert_command(
        &pool,
        project1,
        p1_t7,
        Some(r1),
        "run_task",
        "completed",
        "p308:ops:cmd:completed",
        None,
        None,
        "2026-12-15T11:00:00.000Z",
        1,
    )
    .await;
    insert_command(
        &pool,
        project2,
        p2_t2,
        None,
        "run_task",
        "failed",
        "p308:ops:cmd:failed",
        None,
        None,
        "2026-12-15T11:40:00.000Z",
        1,
    )
    .await;
    insert_command(
        &pool,
        project1,
        p1_t6,
        None,
        "run_task",
        "cancelled",
        "p308:ops:cmd:cancelled",
        None,
        None,
        "2026-12-15T11:50:00.000Z",
        1,
    )
    .await;

    // Review decision and ledger entries across both projects.
    insert_review(
        &pool,
        r1,
        p1_t7,
        "reviewer_agent",
        "approve",
        None,
        None,
        "2026-12-15T11:15:00.000Z",
    )
    .await;
    append_adjustment(
        &pool,
        project1,
        p1_t1,
        "p308:ops:cost:p1",
        1_000,
        10,
        2,
        "2026-12-15T12:00:00.000Z",
    )
    .await;
    append_adjustment(
        &pool,
        project2,
        p2_t1,
        "p308:ops:cost:p2",
        500,
        5,
        1,
        "2026-12-15T12:05:00.000Z",
    )
    .await;
    insert_event(&pool, project1, Some(p1_t1)).await;
    insert_event(&pool, project2, Some(p2_t1)).await;
    insert_event(&pool, project3, None).await;

    let now = dt("2026-12-15T12:35:00.000Z");
    let service = MetricsService::new(pool.clone()).with_expected_commit(Some("expected-commit"));

    // Ops workers snapshot.
    let workers: OpsWorkersView = service.load_ops_workers(now).await.expect("ops workers");
    assert_eq!(workers.server_time, ts("2026-12-15T12:35:00.000Z"));
    assert_eq!(workers.as_of, workers.server_time);
    let max_seq: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0)::bigint FROM events")
        .fetch_one(&pool)
        .await
        .expect("global max seq");
    assert_eq!(workers.as_of_seq, u64::try_from(max_seq).expect("seq"));
    assert_eq!(workers.expected_commit.as_deref(), Some("expected-commit"));
    assert_eq!(workers.workers.len(), 10);
    let summary = &workers.summary;
    assert_eq!(summary.registered, 10);
    assert_eq!(summary.online, 3);
    assert_eq!(summary.idle, 2);
    assert_eq!(summary.busy, 1);
    assert_eq!(summary.draining, 1);
    assert_eq!(summary.updating, 1);
    assert_eq!(summary.degraded, 1);
    assert_eq!(summary.offline, 3);
    assert_eq!(summary.revoked, 1);
    assert_eq!(summary.stale_build, 2);
    assert_eq!(summary.total_capacity_slots, 11);
    assert_eq!(summary.used_slots, 2);
    assert_eq!(summary.active_leases, 2);
    assert!(summary.is_consistent());
    let by_id: std::collections::BTreeMap<Uuid, _> = workers
        .workers
        .iter()
        .map(|worker| (worker.worker_id.as_uuid(), worker))
        .collect();
    let idle = by_id[&w_idle];
    assert_eq!(idle.status, WorkerHealthStatus::Idle);
    assert_eq!(
        idle.wire_status,
        atrium_contracts::worker::WorkerViewStatus::Online
    );
    assert_eq!(idle.last_heartbeat_age_ms, Some(30_000));
    assert_eq!(idle.used_slots, 1);
    assert_eq!(idle.active_leases, 1);
    assert_eq!(idle.capacity_slots, 2);
    assert!(!idle.name.contains("atr_pat_TEST"));
    assert!(idle.name.contains("[REDACTED]"));
    assert_eq!(by_id[&w_busy].status, WorkerHealthStatus::Busy);
    assert_eq!(by_id[&w_busy].last_heartbeat_age_ms, Some(60_000));
    assert_eq!(by_id[&w_busy].active_leases, 1);
    assert_eq!(by_id[&w_updating].status, WorkerHealthStatus::Updating);
    assert!(by_id[&w_updating].stale_build);
    assert_eq!(by_id[&w_offline_stale].status, WorkerHealthStatus::Offline);
    assert_eq!(by_id[&w_exact].status, WorkerHealthStatus::Offline);
    assert_eq!(by_id[&w_exact].last_heartbeat_age_ms, Some(300_000));
    assert_eq!(by_id[&w_revoked].status, WorkerHealthStatus::Revoked);
    assert_eq!(by_id[&w_never].status, WorkerHealthStatus::Idle);
    assert!(by_id[&w_never].last_heartbeat_at.is_none());
    assert_eq!(by_id[&w_never].last_heartbeat_age_ms, Some(60_000));
    assert_eq!(by_id[&w_offline_stale].last_heartbeat_age_ms, Some(301_000));

    // Ops queue snapshot.
    let queue: OpsQueueView = service.load_ops_queue(now).await.expect("ops queue");
    assert_eq!(queue.server_time, ts("2026-12-15T12:35:00.000Z"));
    assert_eq!(queue.as_of, queue.server_time);
    assert_eq!(queue.health.commands.queued, 2);
    assert_eq!(queue.health.commands.claimed, 1);
    assert_eq!(queue.health.commands.running, 2);
    assert_eq!(queue.health.commands.completed, 1);
    assert_eq!(queue.health.commands.failed, 1);
    assert_eq!(queue.health.commands.cancelled, 1);
    assert_eq!(queue.health.commands.total, 8);
    let tasks = &queue.health.tasks;
    assert_eq!(tasks.total, 10);
    assert_eq!(tasks.backlog, 1);
    assert_eq!(tasks.ready, 3);
    assert_eq!(tasks.running, 2);
    assert_eq!(tasks.review, 0);
    assert_eq!(tasks.done, 2);
    assert_eq!(tasks.blocked, 2);
    assert!(tasks.is_consistent());
    assert_eq!(queue.health.active_leases, 2);
    assert_eq!(queue.health.expired_leases, 1);
    assert_eq!(queue.health.pending_recovery, 1);
    assert_eq!(
        queue.health.oldest_queued_command_id,
        Some(atrium_contracts::ids::CommandId::from_uuid(cmd_q_old))
    );
    assert_eq!(
        queue.health.oldest_queued_at,
        Some(ts("2026-12-15T12:30:00.000Z"))
    );
    assert_eq!(queue.health.oldest_queued_age_ms, Some(300_000));
    assert_eq!(queue.health.stuck_runs, 2);
    assert_eq!(queue.health.loops.active, 1);
    assert_eq!(queue.health.loops.paused, 1);
    assert_eq!(queue.health.loops.draining, 1);
    assert_eq!(queue.health.loops.total, 3);
    assert_eq!(queue.projects.len(), 3);
    let p1 = queue
        .projects
        .iter()
        .find(|p| p.project_id.as_uuid() == project1)
        .expect("p1 summary");
    assert_eq!(p1.project_name, "Ops Project One");
    assert_eq!(
        p1.project_status,
        atrium_contracts::projects::ProjectStatus::Active
    );
    assert_eq!(p1.loop_state, WireLoopState::Active);
    assert_eq!(p1.loop_revision, 1);
    assert_eq!(p1.ready_tasks, 2);
    assert_eq!(p1.running_tasks, 2);
    assert_eq!(p1.blocked_tasks, 1);
    assert_eq!(p1.needs_attention_tasks, 2);
    assert_eq!(p1.queued_commands, 1);
    assert_eq!(p1.active_commands, 3);
    assert_eq!(p1.active_runs, 2);
    let p2 = queue
        .projects
        .iter()
        .find(|p| p.project_id.as_uuid() == project2)
        .expect("p2 summary");
    assert_eq!(p2.loop_state, WireLoopState::Paused);
    assert_eq!(p2.loop_revision, 2);
    assert_eq!(p2.ready_tasks, 1);
    assert_eq!(p2.blocked_tasks, 1);
    assert_eq!(p2.needs_attention_tasks, 1);
    assert_eq!(p2.queued_commands, 1);
    assert_eq!(p2.active_commands, 0);
    assert_eq!(p2.active_runs, 1);
    assert!(!p2.project_name.contains("atr_pat_TEST"));
    assert!(p2.project_name.contains("[REDACTED]"));
    let p3 = queue
        .projects
        .iter()
        .find(|p| p.project_id.as_uuid() == project3)
        .expect("p3 summary");
    assert_eq!(p3.loop_state, WireLoopState::Draining);
    assert_eq!(p3.loop_revision, 3);
    assert_eq!(p3.ready_tasks, 0);
    assert_eq!(p3.active_runs, 0);

    // Global ops metrics (default hourly window: 24 buckets ending at 13:00 UTC).
    let ops = service
        .load_ops_metrics(&MetricsQuery::default(), now)
        .await
        .expect("ops metrics");
    assert_eq!(ops.server_time, ts("2026-12-15T12:35:00.000Z"));
    assert_eq!(ops.as_of, ops.server_time);
    assert_eq!(ops.window.bucket, MetricsBucket::Hour);
    assert_eq!(ops.window.from, ts("2026-12-14T13:00:00.000Z"));
    assert_eq!(ops.window.to, ts("2026-12-15T13:00:00.000Z"));
    assert_eq!(ops.throughput.len(), 24);
    assert_eq!(ops.runs.total_runs, 5);
    assert_eq!(ops.runs.tasks_with_runs, 5);
    assert_eq!(ops.runs.by_status.starting, 1);
    assert_eq!(ops.runs.by_status.running, 2);
    assert_eq!(ops.runs.by_status.succeeded, 1);
    assert_eq!(ops.runs.by_status.failed, 1);
    assert_eq!(ops.runs.total_runs, 5);
    assert_eq!(ops.runs.retry_runs, 1);
    assert_eq!(ops.runs.max_attempt_number, 2);
    assert_eq!(ops.runs.verify.passed, 1);
    assert_eq!(ops.runs.verify.failed, 0);
    assert_eq!(ops.runs.verify.not_run, 4);
    assert_eq!(ops.runs.durations.timed_runs, 2);
    assert_eq!(ops.runs.durations.total_ms, 900_000);
    assert_eq!(ops.runs.durations.average_ms, 450_000);
    assert_eq!(ops.runs.durations.max_ms, 600_000);
    assert_eq!(ops.runs.completed_runs, 2);
    assert_eq!(ops.runs.merged_runs, 1);
    assert_eq!(ops.tasks.total_tasks, 10);
    assert_eq!(ops.tasks.needs_attention_tasks, 3);
    assert_eq!(ops.tasks.repeated_failure_tasks, 1);
    assert_eq!(ops.failures.infrastructure, 1);
    assert_eq!(ops.failures.task_attributable, 0);
    assert_eq!(ops.reviews.total_decisions, 1);
    assert_eq!(ops.reviews.approve, 1);
    assert_eq!(ops.cost.entries, 2);
    assert_eq!(ops.cost.cost_micros, 1_500);
    assert_eq!(ops.cost.tokens_in, 15);
    assert_eq!(ops.cost.tokens_out, 3);
    assert_eq!(ops.cost.total_tokens, 18);
    assert_eq!(ops.cost.known_cost_entries, 2);
    assert_eq!(ops.cost.unknown_cost_entries, 0);
    assert_eq!(ops.cost.by_bucket.len(), 24);
    let last_bucket = ops.cost.by_bucket.last().expect("last bucket");
    assert_eq!(last_bucket.bucket_start, ts("2026-12-15T12:00:00.000Z"));
    assert_eq!(last_bucket.entries, 2);
    assert_eq!(last_bucket.cost_micros, 1_500);
    assert_eq!(ops.workers, workers.summary);
    assert_eq!(ops.queue, queue.health);
    assert_eq!(ops.projects.len(), 3);

    // Serialized snapshots never contain fixture secrets.
    let serialized = format!(
        "{}{}{}",
        serde_json::to_string(&workers).expect("workers json"),
        serde_json::to_string(&queue).expect("queue json"),
        serde_json::to_string(&ops).expect("ops json")
    );
    let secret = "atr_pat_TEST_p308_ops_secret";
    assert!(!serialized.contains(secret));
    assert!(!serialized.contains("atr_pat_TEST_p308_worker_secret"));
    let redacted = RedactionConfig::default().redact_text(secret);
    assert!(redacted.contains("[REDACTED]"));
}
