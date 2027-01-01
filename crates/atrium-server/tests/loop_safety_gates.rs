//! Loop safety-gates parity slice (real PostgreSQL): migration durability, manual stop with
//! typed reason/detail + revision/If-Match guards + claim gating, deadline gate, repeated
//! task-attributable failure gate (excluding infrastructure/lease/lock failures), budget hard stop,
//! resume/start clearing semantics and audit/event evidence.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p7_03_support;
mod support;

use atrium_core::budget::BudgetLimit;
use atrium_server::budgets::{
    BudgetActor, BudgetLimitService, NewSpendEntry, ReplaceBudgetLimitsInput,
    append_spend_entry_in_tx,
};
use atrium_server::queue::{ClaimContext, CommandKind, QueueActor, QueueService, QueueTaskRequest};
use atrium_server::supervisor::{PlanDecision, SupervisorService};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use uuid::Uuid;

use p7_03_support::{
    TestApp, add_membership, dt, login, seed_account, seed_project, seed_task, send_json,
};
use support::db::{empty_test_db_or_skip, migrated_test_db_or_skip};

const NOW_TEXT: &str = "2026-12-16T12:00:00.000Z";

fn now() -> OffsetDateTime {
    dt(NOW_TEXT)
}

async fn read_loop(
    pool: &sqlx::PgPool,
    project: Uuid,
) -> (
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<OffsetDateTime>,
    Option<Uuid>,
    Option<Uuid>,
    Option<OffsetDateTime>,
    Option<OffsetDateTime>,
) {
    let row = sqlx::query(
        "SELECT state, revision, stop_reason, stop_detail, stopped_at, stopped_by, updated_by, \
                deadline_at, started_at FROM project_loops WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("project loop row");
    (
        row.try_get("state").expect("state"),
        row.try_get("revision").expect("revision"),
        row.try_get("stop_reason").expect("stop_reason"),
        row.try_get("stop_detail").expect("stop_detail"),
        row.try_get("stopped_at").expect("stopped_at"),
        row.try_get("stopped_by").expect("stopped_by"),
        row.try_get("updated_by").expect("updated_by"),
        row.try_get("deadline_at").expect("deadline_at"),
        row.try_get("started_at").expect("started_at"),
    )
}

#[allow(clippy::too_many_arguments)]
async fn insert_run(
    pool: &sqlx::PgPool,
    task: Uuid,
    attempt: i32,
    status: &str,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
    verify_output: Option<&str>,
    started_at: OffsetDateTime,
    finished_at: Option<OffsetDateTime>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason, \
         verify_output, started_at, finished_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $8, $8)",
    )
    .bind(id)
    .bind(task)
    .bind(attempt)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .bind(verify_output)
    .bind(started_at)
    .bind(finished_at)
    .execute(pool)
    .await
    .expect("insert run");
    id
}

fn claim_context(worker: Uuid, project: Uuid) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now: now(),
    }
}

#[tokio::test]
async fn loop_safety_gates_migration_is_idempotent_and_preserves_rows() {
    let Some(db) =
        empty_test_db_or_skip("loop_safety_gates_migration_is_idempotent_and_preserves_rows").await
    else {
        return;
    };
    let pool = db.pool();
    db.run_migrations().await.expect("apply migrations");
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = 'project_loops' \
         ORDER BY ordinal_position",
    )
    .fetch_all(pool)
    .await
    .expect("columns");
    for column in [
        "stop_reason",
        "stop_detail",
        "stopped_at",
        "stopped_by",
        "deadline_at",
        "started_at",
    ] {
        assert!(columns.contains(&column.to_owned()), "missing {column}");
    }

    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Migration')")
        .bind(account)
        .bind("loop-gates-migration@example.test")
        .execute(pool)
        .await
        .expect("account");
    let project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, created_by) VALUES ($1, 'P', 'loop-gates-m', $2)",
    )
    .bind(project)
    .bind(account)
    .execute(pool)
    .await
    .expect("project");
    sqlx::query(
        "UPDATE project_loops SET state = 'paused', revision = 4, updated_at = $2 \
         WHERE project_id = $1",
    )
    .bind(project)
    .bind(now())
    .execute(pool)
    .await
    .expect("seed loop");
    sqlx::query("UPDATE project_loops SET state = 'stopped' WHERE project_id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("stopped state accepted by constraint");
    sqlx::query("UPDATE project_loops SET state = 'paused' WHERE project_id = $1")
        .bind(project)
        .execute(pool)
        .await
        .expect("restore paused");

    // Re-applying the migration DDL is guarded/idempotent and preserves the existing row.
    sqlx::raw_sql(include_str!("../migrations/0028_loop_safety_gates.sql"))
        .execute(pool)
        .await
        .expect("reapply 0028");
    let (state, revision, stop_reason, stop_detail, stopped_at, _, _, deadline_at, started_at) =
        read_loop(pool, project).await;
    assert_eq!(state, "paused");
    assert_eq!(revision, 4);
    assert!(stop_reason.is_none());
    assert!(stop_detail.is_none());
    assert!(stopped_at.is_none());
    assert!(deadline_at.is_none());
    assert!(started_at.is_none());

    let decision_def: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conrelid = 'supervisor_plan_entries'::regclass \
           AND conname = 'supervisor_plan_entries_decision_check'",
    )
    .fetch_one(pool)
    .await
    .expect("decision constraint");
    assert!(decision_def.contains("project_stopped"));
    let loop_state_def: String = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conrelid = 'supervisor_plan_entries'::regclass \
           AND conname = 'supervisor_plan_entries_project_loop_state_check'",
    )
    .fetch_one(pool)
    .await
    .expect("loop state constraint");
    assert!(loop_state_def.contains("stopped"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn scoped_resume_preserves_other_commands_across_ticks_pauses_and_restarts() {
    let Some(db) = migrated_test_db_or_skip("scoped_resume").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "scope-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "limited", "Selected repair", owner).await;
    let foreign = seed_project(&app.pool, "foreign", "Other project", owner).await;
    let session = login(&app, "scope-owner@example.test").await;
    let base = format!("/api/v1/projects/{project}/loop");
    let held = seed_task(&app.pool, project, "Already queued", "ready", 0, 0, 3, 5).await;
    let selected = seed_task(&app.pool, project, "Only repair", "ready", 0, 0, 3, 5).await;
    let other = seed_task(&app.pool, project, "Do not schedule", "ready", 0, 0, 3, 5).await;
    let review = seed_task(&app.pool, project, "Unrelated review", "review", 1, 0, 3, 5).await;
    let outside = seed_task(&app.pool, foreign, "Foreign", "ready", 0, 0, 3, 5).await;
    let worker = p7_03_support::seed_worker(&app.pool, "scope-worker").await;
    let queue = QueueService::new(app.pool.clone());
    let existing = queue
        .queue_task(&QueueTaskRequest {
            task_id: held,
            expected_revision: None,
            payload: None,
            priority: Some(999_999),
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .unwrap();
    let pause = send_json(
        &app,
        Method::POST,
        &format!("{base}/pause"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK, "{}", pause.text);
    let start = send_json(
        &app,
        Method::POST,
        &format!("{base}/resume"),
        session.mutation_headers(),
        Some(&json!({
            "expected_revision":2, "only_task_id":selected,
            "deadline_at":"2026-12-16T13:00:00.000Z"
        })),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    assert_eq!(start.body["only_task_id"], json!(selected));
    let service = SupervisorService::new(app.pool.clone());
    service.tick(now()).await.unwrap();
    let commands: Vec<Uuid> = sqlx::query_scalar(
        "SELECT task_id FROM worker_commands WHERE project_id=$1 AND status='queued'",
    )
    .bind(project)
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert!(!commands.contains(&other));
    assert!(commands.contains(&held));
    assert!(
        commands.contains(&selected),
        "held work must not occupy the only scheduling slot"
    );
    let pause = send_json(
        &app,
        Method::POST,
        &format!("{base}/pause"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":3})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK);
    for rejected in [
        json!({"expected_revision":4, "only_task_id":outside, "deadline_at":"2026-12-16T13:00:00.000Z"}),
        json!({"expected_revision":4, "only_task_id":review, "deadline_at":"2026-12-16T13:00:00.000Z"}),
        json!({"expected_revision":4, "only_task_id":other, "resume_all_tasks":true}),
        json!({"expected_revision":3, "resume_all_tasks":true}),
        json!({"only_task_id":other}),
        json!({"resume_all_tasks":true}),
        json!({"deadline_at":"2026-12-16T14:00:00.000Z"}),
        json!({"expected_revision":4, "deadline_at":"2026-12-16T14:00:00.000Z"}),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("{base}/resume"),
            session.mutation_headers(),
            Some(&rejected),
        )
        .await;
        assert!(response.status.is_client_error(), "{}", response.text);
    }
    let resumed = send_json(
        &app,
        Method::POST,
        &format!("{base}/resume"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":4})),
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    assert_eq!(resumed.body["only_task_id"], json!(selected));
    let fresh = QueueService::new(app.pool.clone());
    let mut overdue = claim_context(worker, project);
    overdue.now = dt("2026-12-16T13:00:01.000Z");
    assert!(fresh.claim_next(&overdue).await.unwrap().is_none());
    let claimed = fresh
        .claim_next(&claim_context(worker, project))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.command.task_id, Some(selected));
    let held_state: (String, i32) =
        sqlx::query_as("SELECT status,attempt FROM worker_commands WHERE id=$1")
            .bind(existing.command.id)
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(held_state, ("queued".to_owned(), 0));
    let audit: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE project_id=$1 AND action='loop.updated' ORDER BY seq DESC LIMIT 1",
    ).bind(project).fetch_one(&app.pool).await.unwrap();
    assert_eq!(audit["only_task_id"], json!(selected));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn scheduled_autonomy_cannot_restart_a_restricted_loop() {
    let Some(db) = migrated_test_db_or_skip("restricted_schedule").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "scope-schedule@example.test", "owner").await;
    let project = seed_project(&app.pool, "scope-schedule", "Scheduled work", owner).await;
    let session = login(&app, "scope-schedule@example.test").await;
    let selected = seed_task(&app.pool, project, "Scoped", "ready", 0, 0, 3, 5).await;
    let base = format!("/api/v1/projects/{project}");
    for (action, body) in [
        ("loop/pause", json!({"expected_revision":1})),
        (
            "loop/resume",
            json!({"expected_revision":2, "only_task_id":selected,
            "deadline_at":"2026-12-16T13:00:00.000Z"}),
        ),
        ("loop/pause", json!({"expected_revision":3})),
        (
            "autonomy/schedules",
            json!({
                "name":"Normal schedule", "cadence":"once", "timezone":"UTC",
                "starts_at":"2026-12-16T12:15:00.000Z", "duration_minutes":30,
                "budget_cap_micros":1_000_000, "max_proposals":2, "enabled":true
            }),
        ),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("{base}/{action}"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{action}: {}",
            response.text
        );
    }
    atrium_server::autonomy::tick(&app.pool, dt("2026-12-16T12:15:00.000Z"))
        .await
        .unwrap();
    let scheduled: (String, String, String, Uuid, i64) = sqlx::query_as(
        "SELECT s.state, s.stop_reason, pl.state, pl.only_task_id, pl.revision \
         FROM autonomy_sessions s JOIN project_loops pl ON pl.project_id=s.project_id WHERE s.project_id=$1",
    ).bind(project).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        scheduled,
        (
            "skipped".to_owned(),
            "supervisor_busy".to_owned(),
            "paused".to_owned(),
            selected,
            4
        )
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn restricted_deadline_does_not_move_when_working_hours_reopen() {
    let Some(db) = migrated_test_db_or_skip("restricted_hours").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "scope-hours@example.test", "owner").await;
    let project = seed_project(&app.pool, "scope-hours", "Scheduled window", owner).await;
    let session = login(&app, "scope-hours@example.test").await;
    let selected = seed_task(&app.pool, project, "Scoped", "ready", 0, 0, 3, 5).await;
    let base = format!("/api/v1/projects/{project}");
    for (method, action, body) in [
        (Method::POST, "loop/pause", json!({"expected_revision":1})),
        (
            Method::POST,
            "loop/resume",
            json!({"expected_revision":2,"only_task_id":selected,
            "deadline_at":"2026-12-16T13:00:00.000Z"}),
        ),
        (
            Method::PUT,
            "schedule",
            json!({
                "enabled":true, "timezone":"UTC",
                "windows":[{"days":[3],"start":"14:00","end":"17:00"}]
            }),
        ),
    ] {
        let response = send_json(
            &app,
            method,
            &format!("{base}/{action}"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{action}: {}",
            response.text
        );
    }
    let supervisor = SupervisorService::new(app.pool.clone());
    supervisor.tick(now()).await.unwrap();
    assert_eq!(read_loop(&app.pool, project).await.0, "paused");
    let reopened = dt("2026-12-16T14:01:00.000Z");
    supervisor.tick(reopened).await.unwrap();
    supervisor.tick(reopened).await.unwrap();
    let (state, _, reason, _, _, _, _, deadline, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("deadline"));
    assert_eq!(deadline, Some(dt("2026-12-16T13:00:00.000Z")));
    let scope: (Uuid, bool, i64) = sqlx::query_as(
        "SELECT only_task_id, paused_by_schedule,
           (SELECT count(*) FROM worker_commands WHERE project_id=$1)
           FROM project_loops WHERE project_id=$1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(scope, (selected, false, 0));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn scheduled_session_observes_a_concurrent_operator_selection_after_waiting() {
    let Some(db) = migrated_test_db_or_skip("restricted_schedule_race").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "scope-race@example.test", "owner").await;
    let project = seed_project(&app.pool, "scope-race", "Schedule race", owner).await;
    let session = login(&app, "scope-race@example.test").await;
    let selected = seed_task(&app.pool, project, "Scoped", "ready", 0, 0, 3, 5).await;
    let base = format!("/api/v1/projects/{project}");
    for (action, body) in [
        ("loop/pause", json!({"expected_revision":1})),
        (
            "autonomy/schedules",
            json!({
                "name":"Normal schedule", "cadence":"once", "timezone":"UTC",
                "starts_at":"2026-12-16T12:15:00.000Z", "duration_minutes":30,
                "budget_cap_micros":1_000_000, "max_proposals":2, "enabled":true
            }),
        ),
    ] {
        let response = send_json(
            &app,
            Method::POST,
            &format!("{base}/{action}"),
            session.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::OK,
            "{action}: {}",
            response.text
        );
    }
    let mut operator = app.pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE project_loops SET state='active', only_task_id=$2, revision=revision+1,
         deadline_at=$3 WHERE project_id=$1 AND state='paused'",
    )
    .bind(project)
    .bind(selected)
    .bind(dt("2026-12-16T13:00:00.000Z"))
    .execute(operator.as_mut())
    .await
    .unwrap();
    let pool = app.pool.clone();
    let tick = tokio::spawn(async move {
        atrium_server::autonomy::tick(&pool, dt("2026-12-16T12:15:00.000Z")).await
    });
    support::db::wait_for_lock_wait(&app.pool, "project_loops", None, "operator selection").await;
    operator.commit().await.unwrap();
    tick.await.unwrap().unwrap();
    let persisted: (String, Option<String>, Option<Uuid>, Uuid) = sqlx::query_as(
        "SELECT s.state, s.stop_reason, pl.active_autonomy_session_id, pl.only_task_id
           FROM autonomy_sessions s JOIN project_loops pl ON pl.project_id=s.project_id
           WHERE s.project_id=$1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(
        persisted,
        (
            "skipped".into(),
            Some("supervisor_busy".into()),
            None,
            selected
        )
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn claim_releases_the_command_while_the_supervisor_owns_the_loop_lock() {
    let Some(db) = migrated_test_db_or_skip("restricted_claim_lock").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "claim-lock@example.test", "owner").await;
    let project = seed_project(&app.pool, "claim-lock", "Claim lock", owner).await;
    let task = seed_task(&app.pool, project, "Ready", "ready", 0, 0, 3, 5).await;
    let worker = p7_03_support::seed_worker(&app.pool, "claim-lock-worker").await;
    let queue = QueueService::new(app.pool.clone());
    let command = queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: None,
            priority: None,
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .unwrap()
        .command
        .id;
    let mut planner = app.pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(planner.as_mut())
        .await
        .unwrap();
    let context = claim_context(worker, project);
    let claimed = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        queue.claim_next(&context),
    )
    .await
    .expect("claim must not wait on the loop while holding the command")
    .unwrap();
    assert!(claimed.is_none());
    let untouched: (String, i32) =
        sqlx::query_as("SELECT status, attempt FROM worker_commands WHERE id=$1 FOR UPDATE NOWAIT")
            .bind(command)
            .fetch_one(planner.as_mut())
            .await
            .unwrap();
    assert_eq!(untouched, ("queued".into(), 0));
    planner.commit().await.unwrap();
    assert_eq!(
        queue
            .claim_next(&context)
            .await
            .unwrap()
            .unwrap()
            .command
            .id,
        command
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn deleted_selection_pauses_instead_of_widening_until_explicit_project_resume() {
    let Some(db) = migrated_test_db_or_skip("deleted_selection").await else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "scope-delete@example.test", "owner").await;
    let project = seed_project(&app.pool, "scope-delete", "Delete selected task", owner).await;
    let session = login(&app, "scope-delete@example.test").await;
    let base = format!("/api/v1/projects/{project}/loop");
    let selected = seed_task(&app.pool, project, "Selected", "ready", 0, 0, 3, 5).await;
    let held = seed_task(&app.pool, project, "Held", "ready", 0, 0, 3, 5).await;
    let worker = p7_03_support::seed_worker(&app.pool, "deleted-scope-worker").await;
    let pause = send_json(
        &app,
        Method::POST,
        &format!("{base}/pause"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":1})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK);
    let start = send_json(
        &app,
        Method::POST,
        &format!("{base}/resume"),
        session.mutation_headers(),
        Some(&json!({
            "expected_revision":2,"only_task_id":selected,"deadline_at":"2026-12-16T13:00:00.000Z"
        })),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    sqlx::query("DELETE FROM tasks WHERE id=$1")
        .bind(selected)
        .execute(&app.pool)
        .await
        .unwrap();
    let service = SupervisorService::new(app.pool.clone());
    service.tick(now()).await.unwrap();
    let current = read_loop(&app.pool, project).await;
    assert_eq!((current.0.as_str(), current.1), ("paused", 4));
    let queue = QueueService::new(app.pool.clone());
    assert!(
        queue
            .claim_next(&claim_context(worker, project))
            .await
            .unwrap()
            .is_none()
    );
    let missing_deadline = send_json(
        &app,
        Method::POST,
        &format!("{base}/resume"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":4,"resume_all_tasks":true})),
    )
    .await;
    assert_eq!(missing_deadline.status, StatusCode::CONFLICT);
    let all = send_json(
        &app,
        Method::POST,
        &format!("{base}/resume"),
        session.mutation_headers(),
        Some(&json!({"expected_revision":4,"resume_all_tasks":true,"deadline_at":"2026-12-16T12:15:00.000Z"})),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.text);
    assert_eq!(all.body["deadline_at"], "2026-12-16T12:15:00.000Z");
    assert!(all.body.get("only_task_id").is_none());
    service.tick(now()).await.unwrap();
    let claimed = queue
        .claim_next(&claim_context(worker, project))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.command.task_id, Some(held));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn manual_stop_persists_reason_detail_blocks_claims_and_resume_clears_it() {
    let Some(db) = migrated_test_db_or_skip(
        "manual_stop_persists_reason_detail_blocks_claims_and_resume_clears_it",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "lsg-stop-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "lsg-stop-member@example.test", "member").await;
    let project = seed_project(&app.pool, "lsg-stop", "Loop Stop Project", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    let owner_session = login(&app, "lsg-stop-owner@example.test").await;
    let member_session = login(&app, "lsg-stop-member@example.test").await;

    let task = seed_task(&app.pool, project, "Stopped loop task", "ready", 0, 0, 3, 5).await;
    let worker = p7_03_support::seed_worker(&app.pool, "lsg-stop-worker").await;
    let queue = QueueService::new(app.pool.clone());
    // Include the real run reservation so resuming the loop is sufficient to claim.
    let queued = queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: None,
            priority: None,
            actor: QueueActor::User(owner),
            now: now(),
        })
        .await
        .expect("admit task before stopping");

    // Same permission class as pause: member denied.
    let denied = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/stop"),
        member_session.mutation_headers(),
        Some(&json!({"reason": "stopped_by_human", "detail": "Not allowed"})),
    )
    .await;
    denied.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Manual stop with typed reason/detail, expected revision and If-Match.
    let mut headers = owner_session.mutation_headers();
    headers.insert(
        HeaderName::from_static("if-match"),
        HeaderValue::from_static("W/\"1\""),
    );
    let stop = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/stop"),
        headers,
        Some(&json!({
            "reason": "stopped_by_human",
            "detail": "Planned maintenance window",
        })),
    )
    .await;
    assert_eq!(stop.status, StatusCode::OK, "{}", stop.text);
    assert_eq!(stop.body["state"], "stopped");
    assert_eq!(stop.body["stop_reason"], "stopped_by_human");
    assert_eq!(stop.body["stop_detail"], "Planned maintenance window");
    assert_eq!(stop.body["stopped_by"], owner.to_string());
    assert!(stop.body["stopped_at"].as_str().is_some());
    assert_eq!(stop.body["revision"], 2);
    assert_eq!(stop.header("etag"), Some("W/\"2\""));

    let (
        state,
        revision,
        stop_reason,
        stop_detail,
        stopped_at,
        stopped_by,
        updated_by,
        deadline_at,
        started_at,
    ) = read_loop(&app.pool, project).await;
    assert_eq!(state, "stopped");
    assert_eq!(revision, 2);
    assert_eq!(stop_reason.as_deref(), Some("stopped_by_human"));
    assert_eq!(stop_detail.as_deref(), Some("Planned maintenance window"));
    assert!(stopped_at.is_some());
    assert_eq!(stopped_by, Some(owner));
    assert_eq!(updated_by, Some(owner));
    assert!(deadline_at.is_none());
    assert!(started_at.is_none());

    // Stale If-Match conflicts with the current revision.
    let mut stale_headers = owner_session.mutation_headers();
    stale_headers.insert(
        HeaderName::from_static("if-match"),
        HeaderValue::from_static("W/\"1\""),
    );
    let stale = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/stop"),
        stale_headers,
        Some(&json!({"detail": "stale"})),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale.body["error"]["details"]["revision"], 2);

    // Stopped loop blocks claims.
    assert!(
        queue
            .claim_next(&claim_context(worker, project))
            .await
            .expect("claim while stopped")
            .is_none(),
        "stopped loop blocks claims"
    );

    // Event + audit rows captured the stop metadata.
    let event_payload: Value = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'state' = 'stopped' ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("stop event");
    assert_eq!(event_payload["stop_reason"], "stopped_by_human");
    assert_eq!(event_payload["stop_detail"], "Planned maintenance window");
    assert_eq!(event_payload["revision"], 2);
    let audit_metadata: Value = sqlx::query_scalar(
        "SELECT metadata FROM audit_events WHERE project_id = $1 AND action = 'loop.updated' \
         ORDER BY seq DESC LIMIT 1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("stop audit");
    assert_eq!(audit_metadata["state"], "stopped");
    assert_eq!(audit_metadata["stop_reason"], "stopped_by_human");
    assert_eq!(audit_metadata["stop_detail"], "Planned maintenance window");

    // Resume clears stop metadata, records a start marker, accepts an optional deadline and
    // re-enables claims.
    let resume = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        owner_session.mutation_headers(),
        Some(&json!({
            "expected_revision": 2,
            "deadline_at": "2026-12-16T20:00:00.000Z",
        })),
    )
    .await;
    assert_eq!(resume.status, StatusCode::OK, "{}", resume.text);
    assert_eq!(resume.body["state"], "active");
    assert!(resume.body.get("stop_reason").is_none());
    assert!(resume.body.get("stop_detail").is_none());
    assert!(resume.body.get("stopped_at").is_none());
    assert!(resume.body.get("stopped_by").is_none());
    assert_eq!(resume.body["deadline_at"], "2026-12-16T20:00:00.000Z");
    assert_eq!(resume.body["revision"], 3);
    let (
        state,
        revision,
        stop_reason,
        stop_detail,
        stopped_at,
        stopped_by,
        _,
        deadline_at,
        started_at,
    ) = read_loop(&app.pool, project).await;
    assert_eq!(state, "active");
    assert_eq!(revision, 3);
    assert!(stop_reason.is_none());
    assert!(stop_detail.is_none());
    assert!(stopped_at.is_none());
    assert!(stopped_by.is_none());
    assert!(deadline_at.is_some());
    assert_eq!(started_at, Some(now()));
    let claimed = queue
        .claim_next(&claim_context(worker, project))
        .await
        .expect("claim after resume")
        .expect("resumed loop allows claims");
    assert_eq!(claimed.command.id, queued.command.id);

    // Empty stop body defaults to stopped_by_human; /loop/start clears it like resume and
    // preserves a still-future absolute deadline.
    let default_stop = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/stop"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(default_stop.status, StatusCode::OK, "{}", default_stop.text);
    assert_eq!(default_stop.body["stop_reason"], "stopped_by_human");
    assert_eq!(default_stop.body["state"], "stopped");
    let start = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/start"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(start.status, StatusCode::OK, "{}", start.text);
    assert_eq!(start.body["state"], "active");
    assert!(start.body.get("stop_reason").is_none());
    let (state, _, stop_reason, _, _, _, _, deadline_at, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "active");
    assert!(stop_reason.is_none());
    assert_eq!(
        deadline_at,
        Some(dt("2026-12-16T20:00:00.000Z")),
        "start without explicit deadline preserves the future deadline"
    );

    // Validation: overly long detail or control characters rejected.
    let invalid = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/stop"),
        owner_session.mutation_headers(),
        Some(&json!({"detail": "bad\nline"})),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn deadline_gate_auto_stops_and_resume_semantics_are_explicit() {
    let Some(db) =
        migrated_test_db_or_skip("deadline_gate_auto_stops_and_resume_semantics_are_explicit")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-12-16T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "lsg-deadline-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "lsg-deadline", "Loop Deadline Project", owner).await;
    let owner_session = login(&app, "lsg-deadline-owner@example.test").await;
    let _task = seed_task(&app.pool, project, "Deadline task", "ready", 0, 0, 3, 5).await;
    let service = SupervisorService::new(app.pool.clone());

    let with_deadline = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        owner_session.mutation_headers(),
        Some(&json!({
            "expected_revision": 1,
            "deadline_at": "2026-12-16T10:30:00.000Z",
        })),
    )
    .await;
    assert_eq!(
        with_deadline.status,
        StatusCode::OK,
        "{}",
        with_deadline.text
    );
    assert_eq!(
        with_deadline.body["deadline_at"],
        "2026-12-16T10:30:00.000Z"
    );
    let revision_after_deadline = with_deadline.body["revision"].as_u64().expect("revision");

    let before = service
        .tick(dt("2026-12-16T10:29:59.000Z"))
        .await
        .expect("tick before deadline");
    let plan_before = before.plan.expect("plan before");
    assert_ne!(
        plan_before.entries[0].decision,
        PlanDecision::ProjectStopped
    );
    let (state, _, _, _, _, _, _, _, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "active");

    let stopped = service
        .tick(dt("2026-12-16T10:30:00.000Z"))
        .await
        .expect("tick at deadline");
    let plan_stopped = stopped.plan.expect("stopped plan");
    assert_eq!(plan_stopped.entries.len(), 1);
    assert_eq!(
        plan_stopped.entries[0].decision,
        PlanDecision::ProjectStopped
    );
    let (state, revision, reason, detail, stopped_at, stopped_by, _, deadline_at, _) =
        read_loop(&app.pool, project).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("deadline"));
    assert!(
        detail
            .as_deref()
            .is_some_and(|text| text.contains("deadline"))
    );
    assert!(deadline_at.is_some());
    assert!(stopped_at.is_some());
    assert!(stopped_by.is_none(), "system gate has no human actor");
    assert_eq!(
        revision,
        i64::try_from(revision_after_deadline + 1).expect("revision")
    );
    let stop_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'state' = 'stopped' AND payload->>'stop_reason' = 'deadline'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("deadline events");
    assert_eq!(stop_events, 1);
    let stop_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'loop.updated' \
         AND metadata->>'stop_reason' = 'deadline'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("deadline audits");
    assert_eq!(stop_audits, 1);

    // Resume without a deadline clears the elapsed deadline so the gate does not immediately
    // re-trip.
    app.set_now(dt("2026-12-16T10:35:00.000Z"));
    let resume = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        owner_session.mutation_headers(),
        Some(&json!({"expected_revision": revision})),
    )
    .await;
    assert_eq!(resume.status, StatusCode::OK, "{}", resume.text);
    assert_eq!(resume.body["state"], "active");
    assert!(resume.body.get("deadline_at").is_none());
    let revision_after_resume = resume.body["revision"].as_u64().expect("revision");
    let (_, _, reason, detail, stopped_at, stopped_by, _, deadline_at, started_at) =
        read_loop(&app.pool, project).await;
    assert!(reason.is_none());
    assert!(detail.is_none());
    assert!(stopped_at.is_none());
    assert!(stopped_by.is_none());
    assert!(deadline_at.is_none());
    assert!(started_at.is_some());
    service
        .tick(dt("2026-12-16T11:00:00.000Z"))
        .await
        .expect("tick after resume");
    let (state, _, _, _, _, _, _, _, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "active", "resume without deadline must not re-trip");

    // Resuming with an explicit past deadline is still violated and stops on the next tick.
    app.set_now(dt("2026-12-16T11:00:00.000Z"));
    let past_deadline = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        owner_session.mutation_headers(),
        Some(&json!({
            "expected_revision": revision_after_resume,
            "deadline_at": "2026-12-16T10:59:00.000Z",
        })),
    )
    .await;
    assert_eq!(
        past_deadline.status,
        StatusCode::OK,
        "{}",
        past_deadline.text
    );
    assert_eq!(past_deadline.body["state"], "active");
    service
        .tick(dt("2026-12-16T11:00:00.000Z"))
        .await
        .expect("tick past deadline");
    let (state, _, reason, _, _, _, _, _, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("deadline"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn ops_resume_from_stopped_preserves_future_deadline() {
    let Some(db) =
        migrated_test_db_or_skip("ops_resume_from_stopped_preserves_future_deadline").await
    else {
        return;
    };
    let app = TestApp::new(&db, dt("2026-12-16T10:00:00.000Z"));
    let owner = seed_account(&app.pool, "lsg-ops-resume@example.test", "owner").await;
    let project = seed_project(&app.pool, "lsg-ops-resume", "Ops Resume Project", owner).await;
    let owner_session = login(&app, "lsg-ops-resume@example.test").await;
    let _task = seed_task(&app.pool, project, "Ops resume task", "ready", 0, 0, 3, 5).await;

    let with_deadline = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        owner_session.mutation_headers(),
        Some(&json!({
            "expected_revision": 1,
            "deadline_at": "2026-12-16T11:00:00.000Z",
        })),
    )
    .await;
    assert_eq!(
        with_deadline.status,
        StatusCode::OK,
        "{}",
        with_deadline.text
    );
    let revision = with_deadline.body["revision"].as_u64().expect("revision");
    let stopped = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/stop"),
        owner_session.mutation_headers(),
        Some(&json!({
            "expected_revision": revision,
            "reason": "stopped_by_human",
            "detail": "short maintenance",
        })),
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.text);
    let stopped_revision = stopped.body["revision"].as_u64().expect("revision");
    let resumed = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/ops/actions/loops/{project}/resume"),
        owner_session.mutation_headers(),
        Some(&json!({
            "reason_code": "incident",
            "note": "resume after maintenance",
            "expected_revision": stopped_revision,
        })),
    )
    .await;
    assert_eq!(resumed.status, StatusCode::OK, "{}", resumed.text);
    assert_eq!(resumed.body["state"], "active");
    let (state, _, stop_reason, _, _, _, _, deadline_at, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "active");
    assert!(stop_reason.is_none());
    assert_eq!(
        deadline_at,
        Some(dt("2026-12-16T11:00:00.000Z")),
        "Ops resume must preserve the absolute future deadline"
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn repeated_failure_gate_counts_only_task_attributable_failures_and_resets_on_resume() {
    let Some(db) = migrated_test_db_or_skip(
        "repeated_failure_gate_counts_only_task_attributable_failures_and_resets_on_resume",
    )
    .await
    else {
        return;
    };
    let base = now();
    let app = TestApp::new(&db, base);
    let owner = seed_account(&app.pool, "lsg-fail-owner@example.test", "owner").await;
    let project_fail = seed_project(&app.pool, "lsg-fail-a", "Fail Project", owner).await;
    let project_infra = seed_project(&app.pool, "lsg-fail-b", "Infra Project", owner).await;
    let project_success = seed_project(&app.pool, "lsg-fail-c", "Success Project", owner).await;
    let project_review = seed_project(&app.pool, "lsg-fail-d", "Review Project", owner).await;
    let task_fail = seed_task(&app.pool, project_fail, "Failing task", "ready", 0, 0, 5, 5).await;
    let task_infra = seed_task(&app.pool, project_infra, "Infra task", "ready", 0, 0, 5, 5).await;
    let task_review = seed_task(
        &app.pool,
        project_review,
        "Review iteration task",
        "ready",
        0,
        0,
        5,
        5,
    )
    .await;
    let task_success = seed_task(
        &app.pool,
        project_success,
        "Success task",
        "ready",
        0,
        0,
        5,
        5,
    )
    .await;

    // Project A: three task-attributable failures all started before the tick.
    for (attempt, offset) in [(1, 1), (2, 2), (3, 3)] {
        let at = base - time::Duration::minutes(30 - offset);
        insert_run(
            &app.pool,
            task_fail,
            attempt,
            "failed",
            Some("task_attributable"),
            Some("verify_failed"),
            Some("test assertion failed"),
            at,
            Some(at + time::Duration::seconds(10)),
        )
        .await;
    }
    // Project B: infrastructure/lease/timeout and a lock-marker verify failure (even with a
    // stale task_attributable class column, the shared classifier must exclude it).
    insert_run(
        &app.pool,
        task_infra,
        1,
        "failed",
        Some("infrastructure"),
        Some("lease_expired"),
        None,
        base - time::Duration::minutes(10),
        Some(base - time::Duration::minutes(9)),
    )
    .await;
    insert_run(
        &app.pool,
        task_infra,
        2,
        "failed",
        Some("infrastructure"),
        Some("lease_lost"),
        None,
        base - time::Duration::minutes(9),
        Some(base - time::Duration::minutes(8)),
    )
    .await;
    insert_run(
        &app.pool,
        task_infra,
        3,
        "failed",
        Some("infrastructure"),
        Some("timeout"),
        None,
        base - time::Duration::minutes(8),
        Some(base - time::Duration::minutes(7)),
    )
    .await;
    insert_run(
        &app.pool,
        task_infra,
        4,
        "failed",
        Some("task_attributable"),
        Some("verify_failed"),
        Some("error MSB3026: could not copy locked DLL"),
        base - time::Duration::minutes(7),
        Some(base - time::Duration::minutes(6)),
    )
    .await;
    // Project D: three consecutive review rejections are routine autonomous iterations, not a
    // loop-safety failure; they must not stop the project loop.
    for (attempt, offset) in [(1, 6), (2, 5), (3, 4)] {
        let at = base - time::Duration::minutes(offset);
        insert_run(
            &app.pool,
            task_review,
            attempt,
            "failed",
            Some("review_rejection"),
            Some("review_rejected"),
            Some("Reviewer rejected the run: add a regression test."),
            at,
            Some(at + time::Duration::seconds(5)),
        )
        .await;
    }
    // Project C: two failures followed by a newer success (the latest streak is broken).
    for (attempt, offset) in [(1, 4), (2, 3)] {
        let at = base - time::Duration::minutes(offset);
        insert_run(
            &app.pool,
            task_success,
            attempt,
            "failed",
            Some("task_attributable"),
            Some("opencode_failed"),
            None,
            at,
            Some(at + time::Duration::seconds(5)),
        )
        .await;
    }
    let success_at = base - time::Duration::minutes(2);
    insert_run(
        &app.pool,
        task_success,
        3,
        "succeeded",
        None,
        None,
        None,
        success_at,
        Some(success_at + time::Duration::seconds(5)),
    )
    .await;

    let service = SupervisorService::new(app.pool.clone());
    let outcome = service.tick(base).await.expect("failure gate tick");
    let plan = outcome.plan.expect("plan");
    assert_eq!(
        plan.entries
            .iter()
            .find(|entry| entry.task_id == task_fail)
            .expect("project A entry")
            .decision,
        PlanDecision::ProjectStopped
    );
    let (state, revision, reason, detail, _, _, _, _, _) = read_loop(&app.pool, project_fail).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("repeated_failure"));
    assert!(
        detail
            .as_deref()
            .is_some_and(|text| text.contains("last 3"))
    );
    let (infra_state, _, infra_reason, _, _, _, _, _, _) =
        read_loop(&app.pool, project_infra).await;
    assert_eq!(
        infra_state, "active",
        "infrastructure failures must not trip"
    );
    assert!(infra_reason.is_none());
    let (success_state, _, success_reason, _, _, _, _, _, _) =
        read_loop(&app.pool, project_success).await;
    assert_eq!(success_state, "active");
    assert!(success_reason.is_none());
    let (review_state, _, review_reason, _, _, _, _, _, _) =
        read_loop(&app.pool, project_review).await;
    assert_eq!(
        review_state, "active",
        "review rejections must not stop the autonomous project loop"
    );
    assert!(review_reason.is_none());
    let fail_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'stop_reason' = 'repeated_failure'",
    )
    .bind(project_fail)
    .fetch_one(&app.pool)
    .await
    .expect("fail events");
    assert_eq!(fail_events, 1);
    let fail_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'loop.updated' \
         AND metadata->>'stop_reason' = 'repeated_failure'",
    )
    .bind(project_fail)
    .fetch_one(&app.pool)
    .await
    .expect("fail audits");
    assert_eq!(fail_audits, 1);

    // Resume resets the failure-streak scope: the old runs are before started_at and must not
    // immediately re-trip the gate.
    let resume_at = base + time::Duration::minutes(5);
    let resumed = service
        .set_project_loop_state(
            project_fail,
            atrium_server::queue::ProjectLoopState::Active,
            Some(u64::try_from(revision).expect("revision")),
            Some(owner),
            resume_at,
        )
        .await
        .expect("resume");
    assert_eq!(
        resumed.state,
        atrium_server::queue::ProjectLoopState::Active
    );
    assert!(resumed.stop_reason.is_none());
    assert_eq!(resumed.started_at, Some(resume_at));
    service
        .tick(base + time::Duration::minutes(6))
        .await
        .expect("tick after resume");
    let (state, _, reason, _, _, _, _, _, _) = read_loop(&app.pool, project_fail).await;
    assert_eq!(
        state, "active",
        "old failures must not re-trip after resume"
    );
    assert!(reason.is_none());

    // New failures after started_at are still a violation and trip again.
    for (attempt, offset) in [(4, 1), (5, 2), (6, 3)] {
        let at = resume_at + time::Duration::seconds(offset * 10);
        insert_run(
            &app.pool,
            task_fail,
            attempt,
            "failed",
            Some("task_attributable"),
            Some("verify_failed"),
            Some("still failing"),
            at,
            Some(at + time::Duration::seconds(5)),
        )
        .await;
    }
    service
        .tick(base + time::Duration::minutes(7))
        .await
        .expect("re-trip tick");
    let (state, _, reason, _, _, _, _, _, _) = read_loop(&app.pool, project_fail).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("repeated_failure"));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn budget_hard_stop_persists_and_only_clears_after_raise_and_resume() {
    let Some(db) = migrated_test_db_or_skip(
        "budget_hard_stop_persists_and_only_clears_after_raise_and_resume",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db, now());
    let owner = seed_account(&app.pool, "lsg-budget-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "lsg-budget", "Budget Project", owner).await;
    let task = seed_task(&app.pool, project, "Budget task", "ready", 0, 0, 3, 5).await;
    let limits = BudgetLimitService::new(app.pool.clone());
    limits
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(0), None),
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            now(),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("limits");
    let mut tx = app.pool.begin().await.expect("tx");
    append_spend_entry_in_tx(
        &mut tx,
        &NewSpendEntry {
            project_id: project,
            task_id: Some(task),
            design_generation_job_id: None,
            run_id: None,
            attempt: None,
            source: "test_adjustment".to_owned(),
            idempotency_key: format!("lsg-budget-spend-{project}"),
            cost_micros: 10,
            tokens_in: 0,
            tokens_out: 0,
            cost_known: true,
            tokens_known: true,
            occurred_at: now(),
            created_at: now(),
        },
    )
    .await
    .expect("spend");
    tx.commit().await.expect("commit spend");

    let service = SupervisorService::new(app.pool.clone());
    let outcome = service.tick(now()).await.expect("budget tick");
    let plan = outcome.plan.expect("plan");
    assert_eq!(plan.entries[0].decision, PlanDecision::ProjectStopped);
    let (state, revision, reason, detail, _, _, _, _, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("budget_exhausted"));
    assert!(
        detail
            .as_deref()
            .is_some_and(|text| text.contains("project_budget_exceeded"))
    );
    let events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'stop_reason' = 'budget_exhausted'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("budget events");
    assert_eq!(events, 1);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'loop.updated' \
         AND metadata->>'stop_reason' = 'budget_exhausted'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("budget audits");
    assert_eq!(audits, 1);

    // Budget still violated: resume (or start) is allowed but the next tick stops again.
    let resume_at = now() + time::Duration::seconds(5);
    let resumed = service
        .set_project_loop_state(
            project,
            atrium_server::queue::ProjectLoopState::Active,
            Some(u64::try_from(revision).expect("revision")),
            Some(owner),
            resume_at,
        )
        .await
        .expect("resume");
    assert!(resumed.stop_reason.is_none());
    service
        .tick(resume_at + time::Duration::seconds(1))
        .await
        .expect("re-stop tick");
    let (state, _, reason, _, _, _, _, _, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "stopped");
    assert_eq!(reason.as_deref(), Some("budget_exhausted"));

    // Raising the budget clears the violation; resume + tick stays active.
    limits
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(Some(1_000), None),
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            resume_at + time::Duration::seconds(2),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("raise limits");
    let (_, current_revision, _, _, _, _, _, _, _) = read_loop(&app.pool, project).await;
    let active = service
        .set_project_loop_state(
            project,
            atrium_server::queue::ProjectLoopState::Active,
            Some(u64::try_from(current_revision).expect("revision")),
            Some(owner),
            resume_at + time::Duration::seconds(3),
        )
        .await
        .expect("resume after raise");
    assert_eq!(active.state, atrium_server::queue::ProjectLoopState::Active);
    service
        .tick(resume_at + time::Duration::seconds(4))
        .await
        .expect("tick after raise");
    let (state, _, reason, _, _, _, _, _, _) = read_loop(&app.pool, project).await;
    assert_eq!(state, "active");
    assert!(reason.is_none());

    db.cleanup().await.expect("cleanup");
}
