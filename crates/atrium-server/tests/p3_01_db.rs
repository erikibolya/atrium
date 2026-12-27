//! P3-01 layer 3 real-Postgres tests: plan atomicity/versioning/idempotency, concurrent ticks,
//! publish-vs-claim race, wake during tick, pause/resume/drain filtering, queue-empty stop/restart,
//! budget wait/boost gate integration, deploy drain state/wait/idempotency and redaction.

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::unreadable_literal
)]

mod support;

use std::collections::BTreeMap;
use std::time::Duration as StdDuration;

use atrium_contracts::budgets::BoostKind as WireBoostKind;
use atrium_core::TaskKind;
use atrium_core::budget::BudgetLimit;
use atrium_server::budgets::{
    BoostService, BudgetActor, BudgetLimitService, GrantBoostInput, NewSpendEntry,
    ReplaceBudgetLimitsInput, append_spend_entry_in_tx,
};
use atrium_server::queue::{
    CancelTaskRequest, ClaimContext, ClaimedCommand, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, NoopCompletionHook, ProjectLoopState, QueueActor, QueueService,
    QueueTaskRequest,
};
use atrium_server::supervisor::planner::{PlannerInput, PlannerProject, PlannerTask};
use atrium_server::supervisor::{
    PlanDecision, SupervisorQueueState, SupervisorService, WakeReason, compute_plan,
    supervisor_wake_generation, wait_for_supervisor_wake, wake_supervisor,
};
use serde_json::json;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn fixed(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed time")
}

async fn seed_account_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = Uuid::now_v7();
    sqlx::query("INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'P301 User')")
        .bind(account)
        .bind(format!("{slug}@example.test"))
        .execute(pool)
        .await
        .expect("account");
    let project = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(project)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(account)
    .execute(pool)
    .await
    .expect("project");
    (account, project)
}

async fn seed_ready_task(
    pool: &PgPool,
    project: Uuid,
    title: &str,
    priority: i32,
    created_seconds: i64,
) -> Uuid {
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, 'implementation', 'ready', $4, $5, $5)",
    )
    .bind(task)
    .bind(project)
    .bind(title)
    .bind(priority)
    .bind(fixed(created_seconds))
    .execute(pool)
    .await
    .expect("ready task");
    task
}

async fn seed_worker(pool: &PgPool, key: &str, slots: i32, heartbeat_seconds: i64) -> Uuid {
    let worker = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status, capacity_slots, \
         last_heartbeat_at) \
         VALUES ($1, $2, 'P301 Worker', '0.1.0', 'linux', 'idle', $3, $4)",
    )
    .bind(worker)
    .bind(key)
    .bind(slots)
    .bind(fixed(heartbeat_seconds))
    .execute(pool)
    .await
    .expect("worker");
    worker
}

fn claim_context(worker: Uuid, project: Uuid, now: OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: vec![CommandKind::RunTask],
        available_slots: 1,
        now,
    }
}

async fn complete_noop(service: &QueueService, claimed: &ClaimedCommand, now: OffsetDateTime) {
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: claimed.command.worker_id.expect("worker"),
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some(claimed.command.idempotency_key.clone()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(json!({"branch_name": "atrium/test", "head_commit": "abc123"})),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: claimed.command.started_at.or(Some(now)),
        finished_at: Some(now),
        now,
    };
    service
        .complete_command(&request, &NoopCompletionHook)
        .await
        .expect("complete command");
}

#[tokio::test]
async fn capacity_override_limits_plans_before_the_next_heartbeat() {
    let Some(db) = migrated_test_db_or_skip("p301_override").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "override").await;
    let worker = seed_worker(pool, "overridden-worker", 3, 0).await;
    for i in 0..5 {
        seed_ready_task(pool, project, &format!("Task {i}"), 0, i).await;
    }
    let supervisor = SupervisorService::new(pool.clone());
    for (second, limit, expected) in [(1, 1, 1), (2, 6, 3)] {
        sqlx::query("UPDATE workers SET capacity_override=$2 WHERE id=$1")
            .bind(worker)
            .bind(limit)
            .execute(pool)
            .await
            .unwrap();
        let plan = supervisor.tick(fixed(second)).await.unwrap().plan.unwrap();
        assert_eq!(plan.capacity, expected);
        assert_eq!(plan.scheduled_count(), usize::try_from(expected).unwrap());
        let rows: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM worker_commands WHERE status='queued'),
                    (SELECT count(*) FROM budget_reservations WHERE status='active')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(rows, (i64::from(expected), i64::from(expected)));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_paused_queue_does_not_take_a_shared_worker_from_an_active_project() {
    let Some(db) = migrated_test_db_or_skip("p301_paused_queue").await else {
        return;
    };
    let pool = db.pool();
    let (owner, paused) = seed_account_project(pool, "paused").await;
    let (_, active) = seed_account_project(pool, "active").await;
    let worker = seed_worker(pool, "shared-worker", 1, 0).await;
    let first = seed_ready_task(pool, paused, "Leave me alone", 10, 0).await;
    let service = SupervisorService::new(pool.clone());
    let queue = QueueService::new(pool.clone());
    let held = service.tick(fixed(0)).await.unwrap().plan.unwrap().entries[0]
        .command_id
        .unwrap();
    service
        .set_project_loop_state(
            paused,
            ProjectLoopState::Paused,
            None,
            Some(owner),
            fixed(1),
        )
        .await
        .unwrap();
    let other = seed_ready_task(pool, active, "Independent", 0, 1).await;
    let plan = service.tick(fixed(2)).await.unwrap().plan.unwrap();
    assert!(
        plan.entries
            .iter()
            .any(|e| e.task_id == other && e.command_id.is_some())
    );
    let picked = queue
        .claim_next(&ClaimContext {
            allowed_project_ids: vec![paused, active],
            ..claim_context(worker, active, fixed(3))
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(picked.command.task_id, Some(other));
    let preserved: bool = sqlx::query_scalar(
        "SELECT c.status='queued' AND c.attempt=0 AND c.claimed_at IS NULL
          AND t.status='ready' AND t.attempts_used=0 AND pl.state='paused'
          AND EXISTS(SELECT FROM budget_reservations b WHERE b.task_id=t.id AND b.status='active')
         FROM worker_commands c JOIN tasks t ON t.id=c.task_id JOIN project_loops pl ON pl.project_id=t.project_id
         WHERE c.id=$1 AND c.task_id=$2",
    ).bind(held).bind(first).fetch_one(pool).await.unwrap();
    assert!(preserved);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_paused_queue_still_accounts_for_the_shared_workers_live_lease() {
    let Some(db) = migrated_test_db_or_skip("p301_paused_lease").await else {
        return;
    };
    let pool = db.pool();
    let (owner, paused) = seed_account_project(pool, "leased-pause").await;
    let (_, active) = seed_account_project(pool, "active-other").await;
    let worker = seed_worker(pool, "shared-worker", 1, 0).await;
    let first = seed_ready_task(pool, paused, "Finish in flight", 0, 0).await;
    let supervisor = SupervisorService::new(pool.clone());
    let queue = QueueService::new(pool.clone());
    supervisor.tick(fixed(0)).await.unwrap();
    let lease = queue
        .claim_next(&claim_context(worker, paused, fixed(1)))
        .await
        .unwrap()
        .unwrap();
    supervisor
        .set_project_loop_state(
            paused,
            ProjectLoopState::Paused,
            None,
            Some(owner),
            fixed(2),
        )
        .await
        .unwrap();
    let other = seed_ready_task(pool, active, "Wait for the slot", 10, 2).await;
    let plan = supervisor.tick(fixed(3)).await.unwrap().plan.unwrap();
    assert_eq!(plan.scheduled_count(), 0);
    let held: bool = sqlx::query_scalar(
        "SELECT c.status IN ('claimed','running') AND c.lease_id=$2 AND c.task_id=$3
          AND EXISTS(SELECT FROM budget_reservations WHERE run_id=c.run_id AND status='active')
          AND NOT EXISTS(SELECT FROM worker_commands WHERE task_id=$4)
          AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=$4)
         FROM worker_commands c WHERE c.id=$1",
    )
    .bind(lease.command.id)
    .bind(lease.lease_id)
    .bind(first)
    .bind(other)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(held);
    support::db::with_project_reader(
        pool,
        paused,
        first,
        Box::pin(
            queue.release_lease(&atrium_server::queue::ReleaseLeaseRequest {
                command_id: lease.command.id,
                worker_id: worker,
                lease_id: lease.lease_id,
                lease_token: lease.lease_token,
                now: fixed(4),
            }),
        ),
    )
    .await
    .unwrap();
    let plan = supervisor.tick(fixed(5)).await.unwrap().plan.unwrap();
    assert_eq!(plan.scheduled_count(), 1);
    let next = queue
        .claim_next(&ClaimContext {
            allowed_project_ids: vec![paused, active],
            ..claim_context(worker, active, fixed(6))
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next.command.task_id, Some(other));
    let paused_state:(String,i32,i32)=sqlx::query_as(
        "SELECT l.state,t.attempts_used,t.infra_attempts FROM tasks t JOIN project_loops l ON l.project_id=t.project_id WHERE t.id=$1"
    ).bind(first).fetch_one(pool).await.unwrap();
    assert_eq!(paused_state, ("paused".into(), 0, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_queued_dependent_cannot_take_the_last_slot_from_its_own_prerequisite() {
    check_dependency_capacity(false, false).await;
}

#[tokio::test]
async fn a_queued_dependent_cannot_reserve_the_whole_budget_ahead_of_its_prerequisite() {
    check_dependency_capacity(true, false).await;
}

#[tokio::test]
async fn direct_queue_of_a_prerequisite_releases_only_blocked_dependents_estimates() {
    check_dependency_capacity(true, true).await;
}

async fn check_dependency_capacity(limit: bool, direct: bool) {
    let Some(db) = migrated_test_db_or_skip("p301_prerequisite").await else {
        return;
    };
    let pool = db.pool();
    let (owner, project) = seed_account_project(pool, "prerequisite").await;
    let worker = seed_worker(pool, "dependency-worker", if limit { 2 } else { 1 }, 0).await;
    let first = seed_ready_task(pool, project, "First", 1, 0).await;
    let dependent = seed_ready_task(pool, project, "After first", 100, 0).await;
    sqlx::query(
        "INSERT INTO task_dependencies(task_id,depends_on_task_id,project_id) VALUES ($1,$2,$3)",
    )
    .bind(dependent)
    .bind(first)
    .bind(project)
    .execute(pool)
    .await
    .unwrap();
    if limit {
        sqlx::query(
            "UPDATE projects SET settings=jsonb_set(settings,'{ai_budget}',$2) WHERE id=$1",
        )
        .bind(project)
        .bind(json!({
            "agent_input_tokens":40,"agent_output_tokens":20,
            "reviewer_input_tokens":20,"reviewer_output_tokens":10
        }))
        .execute(pool)
        .await
        .unwrap();
        BudgetLimitService::new(pool.clone())
            .replace_limits(
                project,
                &ReplaceBudgetLimitsInput {
                    project_limit: BudgetLimit::new(None, Some(90)),
                    daily_limit: BudgetLimit::default(),
                    task_limits: Vec::new(),
                    expected_revision: None,
                    if_match: None,
                },
                fixed(0),
                None,
                &BudgetActor::system(),
            )
            .await
            .unwrap();
    }
    let queue = QueueService::new(pool.clone());
    let held = queue
        .queue_task(&QueueTaskRequest {
            task_id: dependent,
            expected_revision: None,
            payload: Some(json!({"keep":"original"})),
            priority: None,
            actor: QueueActor::User(owner),
            now: fixed(0),
        })
        .await
        .unwrap()
        .command
        .id;
    if direct {
        queue
            .queue_task(&QueueTaskRequest {
                task_id: first,
                expected_revision: None,
                payload: None,
                priority: None,
                actor: QueueActor::User(owner),
                now: fixed(1),
            })
            .await
            .expect("the prerequisite must fit before the next supervisor tick");
    }
    let service = SupervisorService::new(pool.clone());
    let plan = service.tick(fixed(1)).await.unwrap().plan.unwrap();
    assert!(
        plan.entries
            .iter()
            .any(|entry| entry.task_id == first && entry.command_id.is_some()),
        "the prerequisite must be able to run: {:?}",
        plan.entries
    );
    let live: Vec<Uuid> = sqlx::query_scalar(
        "SELECT task_id FROM budget_reservations WHERE project_id=$1 AND status='active'",
    )
    .bind(project)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(live, [first]);
    let picked = queue
        .claim_next(&claim_context(worker, project, fixed(2)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(picked.command.task_id, Some(first));
    let preserved: bool = sqlx::query_scalar(
        "SELECT c.status='queued' AND c.attempt=0 AND c.claimed_at IS NULL AND c.payload->>'keep'='original'
          AND t.status='ready' AND t.attempts_used=0 AND t.queue_epoch=1
         FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1 AND c.task_id=$2",
    ).bind(held).bind(dependent).fetch_one(pool).await.unwrap();
    assert!(preserved);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn tick_publishes_versioned_plan_and_reuses_preexisting_commands() {
    let Some(db) =
        migrated_test_db_or_skip("tick_publishes_versioned_plan_and_reuses_preexisting_commands")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project_a) = seed_account_project(pool, "p301-plan-a").await;
    let (_account_b, project_b) = seed_account_project(pool, "p301-plan-b").await;
    seed_worker(pool, "p301-plan-worker", 2, 0).await;
    let a1 = seed_ready_task(pool, project_a, "A1", 5, 1).await;
    let a2 = seed_ready_task(pool, project_a, "A2", 4, 2).await;
    let b1 = seed_ready_task(pool, project_b, "B1", 5, 1).await;

    // P2 hook/path already enqueued A1 before the supervisor tick.
    let queue = QueueService::new(pool.clone());
    let queued = queue
        .queue_task(&QueueTaskRequest {
            task_id: a1,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(0),
        })
        .await
        .expect("pre-queue A1");

    let service = SupervisorService::new(pool.clone());
    let now = fixed(1);
    let first = service.tick(now).await.expect("tick");
    assert!(first.published);
    let plan = first.plan.expect("plan");
    assert_eq!(plan.sequence, 1);
    assert_eq!(plan.version, 1);
    assert_eq!(plan.queue_state, SupervisorQueueState::Running);
    assert_eq!(plan.capacity, 2);
    assert_eq!(plan.entries.len(), 3);
    assert_eq!(plan.scheduled_count(), 2);
    let a1_entry = plan
        .entries
        .iter()
        .find(|entry| entry.task_id == a1)
        .expect("A1 entry");
    assert_eq!(a1_entry.decision, PlanDecision::Scheduled);
    assert_eq!(a1_entry.command_id, Some(queued.command.id));
    assert_eq!(a1_entry.reason, "existing_command");
    let scheduled_ids: Vec<Uuid> = plan
        .entries
        .iter()
        .filter(|entry| entry.decision == PlanDecision::Scheduled)
        .map(|entry| entry.task_id)
        .collect();
    assert!(scheduled_ids.contains(&a1));
    assert_eq!(scheduled_ids.len(), 2);
    let new_task = if scheduled_ids.contains(&a2) { a2 } else { b1 };
    let a1_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(a1)
    .fetch_one(pool)
    .await
    .expect("a1 commands");
    assert_eq!(a1_commands, 1, "existing command reused, no duplicate");
    let new_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' AND status = 'queued'",
    )
    .bind(new_task)
    .fetch_one(pool)
    .await
    .expect("new command");
    assert_eq!(new_commands, 1);
    let total_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE status IN ('queued','claimed','running')",
    )
    .fetch_one(pool)
    .await
    .expect("active commands");
    assert_eq!(total_active, 2, "no over-allocation beyond pool capacity");
    // Plan order is written onto command priorities so claim order matches the plan.
    let ordered_commands: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE status = 'queued' ORDER BY priority DESC, created_at ASC, id ASC",
    )
    .fetch_all(pool)
    .await
    .expect("ordered commands");
    let plan_commands: Vec<Uuid> = plan
        .entries
        .iter()
        .filter(|entry| entry.decision == PlanDecision::Scheduled)
        .filter_map(|entry| entry.command_id)
        .collect();
    assert_eq!(ordered_commands, plan_commands);

    // Published rows/events/audit persisted in the same transaction.
    let plans: i64 = sqlx::query_scalar("SELECT count(*) FROM supervisor_plans")
        .fetch_one(pool)
        .await
        .expect("plans");
    assert_eq!(plans, 1);
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM supervisor_plan_entries")
        .fetch_one(pool)
        .await
        .expect("entries");
    assert_eq!(entries, 3);
    let plan_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE type = 'supervisor.plan_published'")
            .fetch_one(pool)
            .await
            .expect("plan events");
    assert_eq!(plan_events, 1);
    let plan_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'supervisor.plan_published'",
    )
    .fetch_one(pool)
    .await
    .expect("plan audits");
    assert_eq!(plan_audits, 1);
    let rotation_after = plan.rotation_after;
    let state = service.state_snapshot().await.expect("state");
    assert_eq!(state.plan_sequence, 1);
    assert_eq!(state.rotation_offset, rotation_after);
    assert_eq!(state.queue_state, SupervisorQueueState::Running);

    // Re-tick with the same workload is idempotent: no new plan version, no new commands/events.
    let second = service.tick(fixed(2)).await.expect("second tick");
    assert!(!second.published);
    assert_eq!(second.enqueued_command_ids.len(), 0);
    assert_eq!(second.plan.as_ref().map(|plan| plan.sequence), Some(1));
    let plans_after: i64 = sqlx::query_scalar("SELECT count(*) FROM supervisor_plans")
        .fetch_one(pool)
        .await
        .expect("plans after");
    assert_eq!(plans_after, 1);
    let plan_events_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE type = 'supervisor.plan_published'")
            .fetch_one(pool)
            .await
            .expect("plan events after");
    assert_eq!(plan_events_after, 1);
    let commands_after: i64 = sqlx::query_scalar("SELECT count(*) FROM worker_commands")
        .fetch_one(pool)
        .await
        .expect("commands after");
    assert_eq!(commands_after, 2);

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn concurrent_ticks_publish_once_and_enqueue_no_duplicates() {
    let Some(db) =
        migrated_test_db_or_skip("concurrent_ticks_publish_once_and_enqueue_no_duplicates").await
    else {
        return;
    };
    let pool = db.pool();
    let (_account, project) = seed_account_project(pool, "p301-concurrent").await;
    seed_worker(pool, "p301-concurrent-worker", 1, 0).await;
    let _t1 = seed_ready_task(pool, project, "T1", 5, 1).await;
    let _t2 = seed_ready_task(pool, project, "T2", 4, 2).await;
    let _t3 = seed_ready_task(pool, project, "T3", 3, 3).await;

    let service = SupervisorService::new(pool.clone());
    let now = fixed(0);
    let handles: Vec<_> = (0..3)
        .map(|_| {
            let service = service.clone();
            tokio::spawn(async move { service.tick(now).await })
        })
        .collect();
    let mut outcomes = Vec::new();
    for handle in handles {
        outcomes.push(handle.await.expect("join").expect("tick"));
    }
    let published = outcomes.iter().filter(|outcome| outcome.published).count();
    assert_eq!(
        published, 1,
        "exactly one concurrent tick publishes the plan"
    );
    let plans: i64 = sqlx::query_scalar("SELECT count(*) FROM supervisor_plans")
        .fetch_one(pool)
        .await
        .expect("plans");
    assert_eq!(plans, 1);
    let commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE kind = 'run_task' \
         AND status IN ('queued','claimed','running')",
    )
    .fetch_one(pool)
    .await
    .expect("commands");
    assert_eq!(commands, 1, "no duplicate enqueue under concurrent ticks");
    let enqueue_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'queue.run_task_enqueued'",
    )
    .fetch_one(pool)
    .await
    .expect("enqueue audits");
    assert_eq!(enqueue_audits, 1);
    let per_task_dupes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ( \
            SELECT task_id FROM worker_commands WHERE kind = 'run_task' \
            AND status IN ('queued','claimed','running') GROUP BY task_id HAVING count(*) > 1 \
         ) dupes",
    )
    .fetch_one(pool)
    .await
    .expect("dupes");
    assert_eq!(per_task_dupes, 0);

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn publish_vs_claim_race_keeps_plan_order_and_single_active_run() {
    let Some(db) =
        migrated_test_db_or_skip("publish_vs_claim_race_keeps_plan_order_and_single_active_run")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (_account, project) = seed_account_project(pool, "p301-race").await;
    let worker = seed_worker(pool, "p301-race-worker", 1, 0).await;
    let t1 = seed_ready_task(pool, project, "T1", 5, 1).await;
    let t2 = seed_ready_task(pool, project, "T2", 1, 2).await;
    let service = SupervisorService::new(pool.clone());
    let queue = QueueService::new(pool.clone());
    let plan = service.tick(fixed(0)).await.expect("initial plan");
    assert!(plan.published);
    let first_plan = plan.plan.expect("plan");
    let first_planned = first_plan
        .entries
        .iter()
        .find(|entry| entry.decision == PlanDecision::Scheduled)
        .expect("scheduled entry")
        .task_id;
    assert_eq!(first_planned, t1);
    let first_command = first_plan
        .entries
        .iter()
        .find(|entry| entry.task_id == t1)
        .and_then(|entry| entry.command_id)
        .expect("first command");

    // Concurrent re-tick and worker claim race on the already published plan.
    let tick_service = service.clone();
    let tick_now = fixed(1);
    let claim_worker = worker;
    let claim_now = fixed(1);
    let (tick_result, claim_result) = tokio::join!(
        async move { tick_service.tick(tick_now).await },
        async move {
            let queue = QueueService::new(pool.clone());
            queue
                .claim_next(&ClaimContext {
                    worker_id: claim_worker,
                    allowed_project_ids: vec![project],
                    supported_kinds: vec![CommandKind::RunTask],
                    available_slots: 1,
                    now: claim_now,
                })
                .await
        }
    );
    let tick_result = tick_result.expect("tick race");
    let claimed = claim_result.expect("claim race");
    let claimed = if let Some(claimed) = claimed {
        Some(claimed)
    } else {
        Some(
            queue
                .claim_next(&ClaimContext {
                    worker_id: worker,
                    allowed_project_ids: vec![project],
                    supported_kinds: vec![CommandKind::RunTask],
                    available_slots: 1,
                    now: fixed(2),
                })
                .await
                .expect("second claim")
                .expect("plan command claimed"),
        )
    }
    .expect("claimed command");
    assert_eq!(
        claimed.command.id, first_command,
        "worker claims the published plan's first command"
    );
    assert_eq!(claimed.command.task_id, Some(t1));
    assert_eq!(tick_result.enqueued_command_ids, [] as [Uuid; 0]);
    let active_runtime_dup: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ( \
            SELECT task_id FROM worker_commands WHERE kind = 'run_task' \
            AND status IN ('queued','claimed','running') GROUP BY task_id HAVING count(*) > 1 \
         ) dupes",
    )
    .fetch_one(pool)
    .await
    .expect("active dupes");
    assert_eq!(active_runtime_dup, 0);
    let active_runs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE status IN ('claimed','running')",
    )
    .fetch_one(pool)
    .await
    .expect("active leases");
    assert_eq!(active_runs, 1, "worker capacity is never over-allocated");
    let task_state: (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE id = $1")
            .bind(t1)
            .fetch_one(pool)
            .await
            .expect("task state");
    assert_eq!(task_state, ("running".to_owned(), 1));
    // Second task remains ready and not claimed while capacity is full.
    let second_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(t2)
        .fetch_one(pool)
        .await
        .expect("task2 status");
    assert_eq!(second_status, "ready");
    // Both tasks were Ready in the original plan. Its persisted order must be immutable.
    let original = service
        .plan_by_sequence(first_plan.sequence)
        .await
        .expect("read original")
        .expect("original plan");
    assert_eq!(original, first_plan);
    let order: Vec<_> = original
        .entries
        .iter()
        .map(|e| (e.position, e.task_id, e.decision, e.command_id))
        .collect();
    assert_eq!(
        order,
        [
            (0, t1, PlanDecision::Scheduled, Some(first_command)),
            (1, t2, PlanDecision::NoCapacity, None),
        ]
    );
    let latest = service.latest_plan().await.expect("latest").expect("plan");
    assert_eq!(tick_result.plan.as_ref(), Some(&latest));

    // Once the claim has committed, only T2 is Ready, and T1 occupies the sole slot.
    let after_claim = service.tick(fixed(3)).await.expect("post-claim tick");
    assert_eq!(after_claim.enqueued_command_ids, [] as [Uuid; 0]);
    let settled = service.latest_plan().await.expect("latest").expect("plan");
    assert_eq!(after_claim.plan.as_ref(), Some(&settled));
    assert_eq!(settled.sequence, original.sequence + 1);
    assert_eq!(settled.in_flight, 1);
    let [waiting] = settled.entries.as_slice() else {
        panic!("expected only the waiting task, got {:?}", settled.entries);
    };
    assert_eq!((waiting.position, waiting.task_id), (0, t2));
    assert_eq!(waiting.decision, PlanDecision::NoCapacity);
    assert_eq!(waiting.command_id, None);

    // The racing tick must observe exactly one of the two serial orders.
    assert_ne!(tick_result.published, after_claim.published);
    let expected = if tick_result.published {
        settled
    } else {
        original
    };
    assert_eq!(latest, expected);

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn queue_empty_stop_wake_restart_preserves_rotation_and_restart_state() {
    let Some(db) = migrated_test_db_or_skip(
        "queue_empty_stop_wake_restart_preserves_rotation_and_restart_state",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (_account, project_a) = seed_account_project(pool, "p301-stop-a").await;
    let (_account_b, project_b) = seed_account_project(pool, "p301-stop-b").await;
    seed_worker(pool, "p301-stop-worker", 1, 0).await;
    let a1 = seed_ready_task(pool, project_a, "A1", 0, 1).await;
    let b1 = seed_ready_task(pool, project_b, "B1", 0, 1).await;
    let service = SupervisorService::new(pool.clone());
    let first = service.tick(fixed(0)).await.expect("first tick");
    assert!(first.published);
    let first_plan = first.plan.expect("plan");
    assert_eq!(first_plan.rotation_before, 0);
    assert_eq!(first_plan.rotation_after, 1);
    assert_eq!(first_plan.plan_queue_scheduled(), vec![a1]);

    // Cancel both tasks so the durable queue is empty (no Ready, no active commands/runs).
    let queue = QueueService::new(pool.clone());
    for task_id in [a1, b1] {
        queue
            .cancel_task(&CancelTaskRequest {
                task_id,
                expected_revision: None,
                reason: Some("test cancel".to_owned()),
                actor: QueueActor::System,
                now: fixed(1),
            })
            .await
            .expect("cancel task");
    }
    let stopped = service.tick(fixed(1)).await.expect("stopped tick");
    assert!(stopped.published);
    assert_eq!(stopped.queue_state, SupervisorQueueState::Stopped);
    let stopped_plan = stopped.plan.expect("stopped plan");
    assert_eq!(stopped_plan.queue_state, SupervisorQueueState::Stopped);
    assert_eq!(stopped_plan.entries.len(), 0);
    assert_eq!(stopped_plan.rotation_before, 1);
    assert_eq!(stopped_plan.rotation_after, 1);
    let stopped_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE type = 'supervisor.queue_stopped'")
            .fetch_one(pool)
            .await
            .expect("stopped event");
    assert_eq!(stopped_events, 1);
    let loop_state: String =
        sqlx::query_scalar("SELECT state FROM project_loops WHERE project_id = $1")
            .bind(project_a)
            .fetch_one(pool)
            .await
            .expect("loop state");
    assert_eq!(
        loop_state, "active",
        "queue-empty stop never pauses projects"
    );
    let done_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks WHERE project_id = ANY($1) AND status = 'done'",
    )
    .bind(vec![project_a, project_b])
    .fetch_one(pool)
    .await
    .expect("done count");
    assert_eq!(done_count, 0, "queue-empty stop never marks tasks done");
    // Idle tick is a no-op publication-wise.
    let idle = service.tick(fixed(2)).await.expect("idle tick");
    assert!(!idle.published);
    assert_eq!(idle.queue_state, SupervisorQueueState::Stopped);

    // Wake during tick: generation captured before tick remains changed and wakes immediately.
    let observed = supervisor_wake_generation();
    seed_ready_task(pool, project_a, "A2", 0, 2).await;
    seed_ready_task(pool, project_b, "B2", 0, 2).await;
    wake_supervisor(WakeReason::TaskReady);
    assert!(wait_for_supervisor_wake(observed, StdDuration::from_millis(10)).await);
    let a2: Uuid = sqlx::query_scalar("SELECT id FROM tasks WHERE title = 'A2'")
        .fetch_one(pool)
        .await
        .expect("A2");
    let b2: Uuid = sqlx::query_scalar("SELECT id FROM tasks WHERE title = 'B2'")
        .fetch_one(pool)
        .await
        .expect("B2");

    // Simulate a server restart: a new service instance reads all state from Postgres.
    let restarted = SupervisorService::new(pool.clone());
    let resumed = restarted.tick(fixed(3)).await.expect("resumed tick");
    assert!(resumed.published);
    assert_eq!(resumed.queue_state, SupervisorQueueState::Running);
    let resumed_plan = resumed.plan.expect("resumed plan");
    assert_eq!(resumed_plan.sequence, 3);
    assert_eq!(resumed_plan.rotation_before, 1);
    assert_eq!(resumed_plan.rotation_after, 0);
    let scheduled: Vec<Uuid> = resumed_plan
        .entries
        .iter()
        .filter(|entry| entry.decision == PlanDecision::Scheduled)
        .map(|entry| entry.task_id)
        .collect();
    assert_eq!(
        scheduled,
        vec![b2],
        "persisted rotation serves project B first after restart"
    );
    assert!(!resumed_plan.plan_queue_has(a2));
    let started_events: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE type = 'supervisor.queue_started'")
            .fetch_one(pool)
            .await
            .expect("started events");
    assert_eq!(
        started_events, 2,
        "initial activation and wake restart each emit one queue_started transition"
    );
    let persisted = restarted
        .state_snapshot()
        .await
        .expect("state after restart");
    assert_eq!(persisted.plan_sequence, 3);
    assert_eq!(persisted.rotation_offset, 0);
    assert_eq!(persisted.queue_state, SupervisorQueueState::Running);

    drop(queue);
    drop(service);
    drop(restarted);
    db.cleanup().await.expect("cleanup");
}

trait PlanTestExt {
    fn plan_queue_scheduled(&self) -> Vec<Uuid>;
    fn plan_queue_has(&self, task_id: Uuid) -> bool;
}

impl PlanTestExt for atrium_server::supervisor::PlanSnapshot {
    fn plan_queue_scheduled(&self) -> Vec<Uuid> {
        self.entries
            .iter()
            .filter(|entry| entry.decision == PlanDecision::Scheduled)
            .map(|entry| entry.task_id)
            .collect()
    }

    fn plan_queue_has(&self, task_id: Uuid) -> bool {
        self.plan_queue_scheduled().contains(&task_id)
    }
}

#[tokio::test]
async fn a_busy_loop_or_project_defers_only_its_own_drain_until_the_next_scan() {
    let Some(db) = migrated_test_db_or_skip("busy_project_drain").await else {
        return;
    };
    let pool = db.pool();
    let queue = QueueService::new(pool.clone());
    let busy_loop = seed_account_project(pool, "busy-loop").await;
    let busy_project = seed_account_project(pool, "busy-project").await;
    let free = seed_account_project(pool, "unrelated").await;
    for (account, project_id) in [busy_loop, busy_project, free] {
        queue
            .set_project_loop_state(&atrium_server::queue::SetProjectLoopStateRequest {
                project_id,
                state: ProjectLoopState::Draining,
                expected_revision: Some(1),
                actor_account_id: Some(account),
                now: fixed(0),
            })
            .await
            .unwrap();
    }
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT project_id FROM project_loops WHERE project_id=$1 FOR UPDATE")
        .bind(busy_loop.1)
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR UPDATE")
        .bind(busy_project.1)
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
    let mut scan = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL lock_timeout='1s'")
        .execute(scan.as_mut())
        .await
        .unwrap();
    let first = atrium_server::supervisor::evaluate_project_drains_in_tx(&mut scan, fixed(1))
        .await
        .expect("unrelated drains must not wait behind a project edit");
    scan.commit().await.unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].project_id, free.1);
    writer.commit().await.unwrap();
    let supervisor = SupervisorService::new(pool.clone());
    let mut remaining = supervisor.tick(fixed(2)).await.unwrap().drained_projects;
    remaining.sort_unstable();
    let mut deferred = [busy_project.1, busy_loop.1];
    deferred.sort_unstable();
    assert_eq!(remaining, deferred);
    let repeated = supervisor.tick(fixed(3)).await.unwrap();
    assert_eq!(repeated.drained_projects.len(), 0);
    let persisted: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM supervisor_project_drains WHERE drained_at IS NOT NULL),
                (SELECT count(*) FROM events WHERE type='supervisor.project_drained'),
                (SELECT count(*) FROM audit_events WHERE action='supervisor.project_drained')",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(persisted, (3, 3, 3));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn project_pause_resume_and_drain_filter_claims_and_emit_drain_once() {
    let Some(db) = migrated_test_db_or_skip(
        "project_pause_resume_and_drain_filter_claims_and_emit_drain_once",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "p301-loop").await;
    let worker = seed_worker(pool, "p301-loop-worker", 2, 0).await;
    let task1 = seed_ready_task(pool, project, "L1", 5, 1).await;
    let task2 = seed_ready_task(pool, project, "L2", 4, 2).await;
    let task3 = seed_ready_task(pool, project, "L3", 3, 3).await;
    let service = SupervisorService::new(pool.clone());
    let queue = QueueService::new(pool.clone());

    let first = service.tick(fixed(0)).await.expect("tick");
    assert!(first.published);
    let claimed1 = queue
        .claim_next(&claim_context(worker, project, fixed(0)))
        .await
        .expect("claim")
        .expect("claimed");
    assert_eq!(claimed1.command.task_id, Some(task1));
    let claimed2 = queue
        .claim_next(&ClaimContext {
            available_slots: 2,
            ..claim_context(worker, project, fixed(0))
        })
        .await
        .expect("claim2")
        .expect("claimed2");
    assert_eq!(claimed2.command.task_id, Some(task2));

    // Pause stops new claims; active runs stay active.
    let paused = service
        .set_project_loop_state(
            project,
            ProjectLoopState::Paused,
            None,
            Some(account),
            fixed(1),
        )
        .await
        .expect("pause");
    assert_eq!(paused.state, ProjectLoopState::Paused);
    let paused_tick = service.tick(fixed(1)).await.expect("paused tick");
    let paused_plan = paused_tick.plan.expect("paused plan");
    assert!(
        paused_plan.entries.iter().all(|entry| {
            entry.task_id != task3 || entry.decision == PlanDecision::ProjectPaused
        })
    );
    let paused_claim = queue
        .claim_next(&claim_context(worker, project, fixed(1)))
        .await
        .expect("claim paused");
    assert!(paused_claim.is_none(), "paused loop blocks new claims");
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE status IN ('claimed','running')",
    )
    .fetch_one(pool)
    .await
    .expect("active");
    assert_eq!(active_commands, 2, "active runs continue while paused");

    // Resume restarts scheduling and wakes the supervisor.
    let resumed = service
        .set_project_loop_state(
            project,
            ProjectLoopState::Active,
            None,
            Some(account),
            fixed(2),
        )
        .await
        .expect("resume");
    assert_eq!(resumed.state, ProjectLoopState::Active);
    let resumed_tick = service.tick(fixed(2)).await.expect("resumed tick");
    assert_eq!(resumed_tick.queue_state, SupervisorQueueState::Running);
    let resumed_plan = resumed_tick.plan.expect("resumed plan");
    assert!(
        resumed_plan.entries.iter().all(|entry| {
            entry.task_id != task3 || entry.decision != PlanDecision::ProjectPaused
        })
    );
    assert!(
        resumed_plan
            .entries
            .iter()
            .all(|entry| entry.decision != PlanDecision::Scheduled || entry.task_id != task3)
    );

    // Complete the two active commands, then drain the project with a new active lease.
    complete_noop(&queue, &claimed1, fixed(3)).await;
    complete_noop(&queue, &claimed2, fixed(4)).await;
    // Reset project loop events: drain with zero active leases completes immediately once.
    let drained = service
        .set_project_loop_state(
            project,
            ProjectLoopState::Draining,
            None,
            Some(account),
            fixed(5),
        )
        .await
        .expect("drain");
    assert_eq!(drained.state, ProjectLoopState::Draining);
    let drain_claim = queue
        .claim_next(&claim_context(worker, project, fixed(5)))
        .await
        .expect("claim draining");
    assert!(drain_claim.is_none(), "draining loop blocks new claims");
    let drained_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("drained events");
    assert_eq!(drained_events, 1);
    let drain_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("drain audits");
    assert_eq!(drain_audits, 1);
    let tick_again = service.tick(fixed(6)).await.expect("drain tick");
    let _ = tick_again;
    let evaluate_again = service
        .evaluate_project_drain(project, fixed(6))
        .await
        .expect("evaluate drain");
    assert!(evaluate_again.is_none(), "drain completion is one-shot");
    let drained_events_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("drained events after");
    assert_eq!(drained_events_after, 1);

    // Resume again and confirm scheduling works after drain.
    service
        .set_project_loop_state(
            project,
            ProjectLoopState::Active,
            None,
            Some(account),
            fixed(7),
        )
        .await
        .expect("resume after drain");
    let tick_after_resume = service.tick(fixed(7)).await.expect("tick resume");
    assert_eq!(tick_after_resume.queue_state, SupervisorQueueState::Running);
    let _ = task3;

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn drain_waits_for_active_leases_and_completes_when_lease_finishes() {
    let Some(db) =
        migrated_test_db_or_skip("drain_waits_for_active_leases_and_completes_when_lease_finishes")
            .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "p301-drain-wait").await;
    let worker = seed_worker(pool, "p301-drain-wait-worker", 2, 0).await;
    let task1 = seed_ready_task(pool, project, "D1", 5, 1).await;
    let task2 = seed_ready_task(pool, project, "D2", 4, 2).await;
    let service = SupervisorService::new(pool.clone());
    let queue = QueueService::new(pool.clone());
    let _ = service.tick(fixed(0)).await.expect("tick");
    let claimed1 = queue
        .claim_next(&claim_context(worker, project, fixed(0)))
        .await
        .expect("claim1")
        .expect("claimed1");
    let claimed2 = queue
        .claim_next(&ClaimContext {
            available_slots: 2,
            ..claim_context(worker, project, fixed(0))
        })
        .await
        .expect("claim2")
        .expect("claimed2");

    let draining = service
        .set_project_loop_state(
            project,
            ProjectLoopState::Draining,
            None,
            Some(account),
            fixed(1),
        )
        .await
        .expect("drain");
    assert_eq!(draining.state, ProjectLoopState::Draining);
    let events_while_active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("events while active");
    assert_eq!(events_while_active, 0, "drain waits for active leases");
    let wait = service
        .evaluate_project_drain(project, fixed(2))
        .await
        .expect("evaluate");
    assert!(wait.is_none());
    complete_noop(&queue, &claimed1, fixed(2)).await;
    let partial = service
        .evaluate_project_drain(project, fixed(3))
        .await
        .expect("partial");
    assert!(partial.is_none(), "one active lease still blocks drain");
    complete_noop(&queue, &claimed2, fixed(4)).await;
    let completed = service
        .evaluate_project_drain(project, fixed(4))
        .await
        .expect("completed")
        .expect("drained");
    assert_eq!(completed.project_id, project);
    assert_eq!(completed.revision, draining.revision);
    let events_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("events after");
    assert_eq!(events_after, 1);
    let _ = (task1, task2);

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn a_command_writer_cannot_stall_unrelated_projects() {
    check_busy_lane("command").await;
}

#[tokio::test]
async fn a_task_writer_cannot_stall_unrelated_projects() {
    check_busy_lane("task").await;
}

#[tokio::test]
async fn a_project_writer_cannot_stall_unrelated_projects() {
    check_busy_lane("project").await;
}

#[tokio::test]
async fn a_reservation_writer_cannot_stall_unrelated_projects() {
    check_busy_lane("reservation").await;
}

#[tokio::test]
async fn expiry_of_a_different_reservation_cannot_stall_unrelated_projects() {
    check_busy_lane("expired").await;
}

async fn check_busy_lane(locked: &str) {
    let Some(db) = migrated_test_db_or_skip("p301_busy_lane").await else {
        return;
    };
    let pool = db.pool();
    let (_, a) = seed_account_project(pool, "busy-lane-a").await;
    let (_, b) = seed_account_project(pool, "busy-lane-b").await;
    let worker = seed_worker(pool, "busy-worker", 2, 0).await;
    let first = seed_ready_task(pool, a, "Queued before edit", 100, 0).await;
    let service = SupervisorService::with_config(
        pool.clone(),
        atrium_server::supervisor::SupervisorConfig {
            base_project_capacity: Some(1),
            ..Default::default()
        },
    );
    let first_plan = service.tick(fixed(0)).await.unwrap().plan.unwrap();
    let command = first_plan.entries[0].command_id.unwrap();
    let same_project = seed_ready_task(pool, a, "Next task", 50, 1).await;
    let independent = seed_ready_task(pool, b, "Independent task", 0, 1).await;
    let expired = Uuid::now_v7();
    if locked == "expired" {
        sqlx::query(
            "INSERT INTO budget_reservations
                (id,project_id,task_id,reservation_key,cost_micros,tokens,status,expires_at,created_at,updated_at)
             VALUES ($1,$2,$3,'older-estimate',10,0,'active',$4,$5,$5)",
        ).bind(expired).bind(a).bind(same_project).bind(fixed(1)).bind(fixed(0))
            .execute(pool).await.unwrap();
    }
    let mut writer = pool.begin().await.unwrap();
    match locked {
        "command" => {
            sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE").bind(command)
        }
        "task" => sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE").bind(first),
        "project" => sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE").bind(a),
        "reservation" => {
            sqlx::query("SELECT id FROM budget_reservations WHERE task_id=$1 FOR UPDATE")
                .bind(first)
        }
        "expired" => {
            sqlx::query("SELECT id FROM budget_reservations WHERE id=$1 FOR UPDATE").bind(expired)
        }
        _ => unreachable!(),
    }
    .fetch_one(writer.as_mut())
    .await
    .unwrap();
    let tick = tokio::time::timeout(StdDuration::from_secs(3), service.tick(fixed(2)))
        .await
        .unwrap_or_else(|_| panic!("supervisor waited on the {locked} writer"))
        .unwrap();
    let plan = tick.plan.unwrap();
    assert!(
        plan.entries
            .iter()
            .any(|e| e.task_id == independent && e.command_id.is_some()),
        "{plan:?}"
    );
    assert!(
        plan.entries
            .iter()
            .all(|e| e.task_id != same_project || e.command_id.is_none()),
        "{plan:?}"
    );
    let queue = QueueService::new(pool.clone());
    let claim = queue
        .claim_next(&claim_context(worker, b, fixed(3)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claim.command.task_id, Some(independent));
    writer.rollback().await.unwrap();
    service.tick(fixed(4)).await.unwrap();
    let next = queue
        .claim_next(&claim_context(worker, a, fixed(5)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(next.command.id, command);
    assert_eq!(next.command.task_id, Some(first));
    let reserved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations WHERE project_id=$1 AND status='active'",
    )
    .bind(a)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(reserved, 1, "funded command holds its single slot");
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_claim_in_progress_cannot_publish_an_empty_intermediate_plan() {
    let Some(db) = migrated_test_db_or_skip("p301_price_snapshot").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "price-snapshot").await;
    let _worker = seed_worker(pool, "claim-in-progress", 1, 0).await;
    let task = seed_ready_task(pool, project, "Taking the first slot", 5, 0).await;
    let _other = seed_ready_task(pool, project, "Waiting for a slot", 0, 0).await;
    let service = SupervisorService::new(pool.clone());
    let first = service.tick(fixed(0)).await.unwrap().plan.unwrap();
    assert_eq!(first.entries.len(), 2);
    let mut claiming = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM worker_commands WHERE task_id=$1 FOR UPDATE")
        .bind(task)
        .fetch_one(claiming.as_mut())
        .await
        .unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE")
        .bind(project)
        .fetch_one(claiming.as_mut())
        .await
        .unwrap();
    let concurrent = tokio::time::timeout(StdDuration::from_secs(3), service.tick(fixed(1)))
        .await
        .expect("a temporary claim must not block planning")
        .unwrap();
    assert!(
        !concurrent.published,
        "published an incomplete plan: {:?}",
        concurrent.plan
    );
    assert_eq!(concurrent.plan.as_ref(), Some(&first));
    claiming.rollback().await.unwrap();
    let next = service.tick(fixed(2)).await.unwrap();
    assert!(!next.published);
    assert_eq!(next.plan, Some(first));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_worker_can_claim_another_project_while_a_price_or_task_edit_is_open() {
    check_busy_claim(&["price", "task", "reservation", "agent capacity"]).await;
}

#[tokio::test]
async fn a_shared_worker_skips_an_agent_edit_without_changing_the_assignment() {
    check_busy_claim(&["agent"]).await;
}

#[tokio::test]
async fn a_shared_worker_skips_a_busy_model_pause_without_partially_claiming() {
    check_busy_claim(&["model pause"]).await;
}

#[tokio::test]
async fn a_shared_worker_skips_a_blocked_notification_and_records_the_pause_once() {
    check_busy_claim(&["notification"]).await;
}

async fn check_busy_claim(edits: &[&str]) {
    let Some(db) = migrated_test_db_or_skip("p301_busy_claim").await else {
        return;
    };
    let pool = db.pool();
    let (owner, a) = seed_account_project(pool, "busy-claim-a").await;
    let (_, b) = seed_account_project(pool, "busy-claim-b").await;
    let worker = seed_worker(pool, "busy-claim-worker", 3, 0).await;
    let first = seed_ready_task(pool, a, "Being edited", 100, 0).await;
    sqlx::query("UPDATE tasks SET role_key='programmer' WHERE id=$1")
        .bind(first)
        .execute(pool)
        .await
        .unwrap();
    let queue = QueueService::new(pool.clone());
    let enqueue = async |task_id| {
        queue
            .queue_task(&QueueTaskRequest {
                task_id,
                expected_revision: None,
                payload: None,
                priority: None,
                actor: QueueActor::System,
                now: fixed(0),
            })
            .await
            .unwrap()
            .command
            .id
    };
    let first_command = enqueue(first).await;
    let request = ClaimContext {
        allowed_project_ids: vec![a, b],
        ..claim_context(worker, a, fixed(1))
    };
    for &edit in edits {
        let task = seed_ready_task(pool, b, edit, 0, 1).await;
        let other = enqueue(task).await;
        if edit == "model pause" {
            sqlx::query("INSERT INTO model_availability_pauses
                (id, project_id, task_id, command_id, worker_id, worker_name, role_key, role_name, reason)
                VALUES ($1,$2,$3,$4,$5,'P301 Worker','programmer','Programmer','agent_model_missing')")
                .bind(Uuid::now_v7()).bind(a).bind(first).bind(first_command).bind(worker)
                .execute(pool).await.unwrap();
        }
        if edit == "notification" {
            sqlx::query("UPDATE accounts SET global_role='owner' WHERE id=$1")
                .bind(owner)
                .execute(pool)
                .await
                .unwrap();
            sqlx::query("UPDATE agent_instances SET model='test/unavailable' WHERE project_id=$1 AND role_key='programmer'")
                .bind(a).execute(pool).await.unwrap();
            sqlx::query("UPDATE workers SET capabilities=jsonb_build_object('opencode',jsonb_build_object('models',
                (SELECT jsonb_agg(model) FROM instance_role_model_defaults))) WHERE id=$1")
                .bind(worker).execute(pool).await.unwrap();
        }
        let mut writer = pool.begin().await.unwrap();
        if edit == "notification" {
            sqlx::query("LOCK TABLE notifications IN SHARE MODE")
                .execute(writer.as_mut())
                .await
                .unwrap();
        } else {
            match edit {
            "price" => sqlx::query("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE").bind(a),
            "task" => sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE").bind(first),
            "reservation" => {
                sqlx::query("SELECT id FROM budget_reservations WHERE task_id=$1 FOR UPDATE")
                    .bind(first)
            }
            "agent capacity" => {
                sqlx::query("SELECT pg_advisory_xact_lock(hashtext('atrium-agent-capacity:' || $1::uuid::text))")
                    .bind(a)
            }
            "agent" => sqlx::query("SELECT id FROM agent_instances WHERE project_id=$1 AND role_key='programmer' FOR UPDATE")
                .bind(a),
            "model pause" => sqlx::query("SELECT id FROM model_availability_pauses WHERE command_id=$1 FOR UPDATE")
                .bind(first_command),
            _ => unreachable!(),
        }
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
        }
        let claim = tokio::time::timeout(StdDuration::from_secs(3), queue.claim_next(&request))
            .await
            .expect("unrelated claim stalled")
            .unwrap()
            .unwrap();
        assert_eq!(claim.command.id, other, "worker raced the {edit} editor");
        let unchanged: bool = sqlx::query_scalar(
            "SELECT c.status='queued' AND c.attempt=0 AND c.lease_id IS NULL
                 AND t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0
                 AND NOT EXISTS(SELECT FROM runs r WHERE r.task_id=t.id)
                 AND (SELECT count(*) FROM budget_reservations b
                      WHERE b.task_id=t.id AND b.status='active' AND b.run_id IS NULL)=1
             FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1",
        )
        .bind(first_command)
        .fetch_one(writer.as_mut())
        .await
        .unwrap();
        assert!(unchanged, "the {edit} conflict leaked a partial claim");
        writer.rollback().await.unwrap();
        complete_noop(&queue, &claim, fixed(2)).await;
        if edit == "notification" {
            let counts = async || {
                sqlx::query_as::<_, (i64,i64,i64)>(
                "SELECT (SELECT count(*) FROM model_availability_pauses WHERE command_id=$1),
                        (SELECT count(*) FROM notifications WHERE task_id=$2),
                        (SELECT count(*) FROM audit_events WHERE action='model.availability.paused')")
                .bind(first_command).bind(first).fetch_one(pool).await.unwrap()
            };
            assert_eq!(counts().await, (0, 0, 0));
            for _ in 0..2 {
                assert!(queue.claim_next(&request).await.unwrap().is_none());
                assert_eq!(counts().await, (1, 1, 1));
            }
            sqlx::query("UPDATE workers SET capabilities='{}' WHERE id=$1")
                .bind(worker)
                .execute(pool)
                .await
                .unwrap();
        }
    }
    let last = queue
        .claim_next(&claim_context(worker, a, fixed(3)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(last.command.id, first_command);
    let active_pauses: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM model_availability_pauses WHERE command_id=$1 AND status='active'",
    )
    .bind(first_command)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(active_pauses, 0);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn a_new_estimate_does_not_break_planning_or_double_reserve() {
    let Some(db) = migrated_test_db_or_skip("p301_update_estimate").await else {
        return;
    };
    let pool = db.pool();
    let (_, project) = seed_account_project(pool, "update-estimate").await;
    let (_, second) = seed_account_project(pool, "other-project").await;
    let worker = seed_worker(pool, "reprice-worker", 2, 0).await;
    let task = seed_ready_task(pool, project, "Update estimate", 0, 0).await;
    let service = SupervisorService::new(pool.clone());
    let command = service.tick(fixed(0)).await.unwrap().plan.unwrap().entries[0]
        .command_id
        .unwrap();
    let other = seed_ready_task(pool, second, "Independent", 0, 1).await;
    // A project settings edit changes both the estimated token count and cost
    // completeness while an unclaimed whole-run estimate exists.
    sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget}',$2) WHERE id=$1")
        .bind(project).bind(json!({
            "agent_input_tokens":40,"agent_output_tokens":20,"reviewer_input_tokens":20,"reviewer_output_tokens":10,
            "pricing":{"input_micros_per_million_tokens":1_000_000,"output_micros_per_million_tokens":1_000_000}
        })).execute(pool).await.unwrap();
    for now in [1, 2] {
        let plan = service
            .tick(fixed(now))
            .await
            .expect("repriced tick")
            .plan
            .unwrap();
        assert!(
            plan.entries
                .iter()
                .any(|e| e.task_id == task && e.command_id == Some(command))
        );
        assert!(
            plan.entries
                .iter()
                .any(|e| e.task_id == other && e.command_id.is_some())
        );
    }
    let reserved: (i64, i64, bool) = sqlx::query_as(
        "SELECT count(*) FILTER(WHERE status='released'),count(*) FILTER(WHERE status='active'),
           bool_and(tokens=90 AND cost_micros=90 AND cost_known) FILTER(WHERE status='active')
         FROM budget_reservations WHERE task_id=$1 AND run_id IS NULL",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(reserved, (1, 1, true));
    // An unaffordable estimate cannot leave the old admission in place.
    BudgetLimitService::new(pool.clone())
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::new(None, Some(90)),
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: Vec::new(),
                expected_revision: None,
                if_match: None,
            },
            fixed(3),
            None,
            &BudgetActor::system(),
        )
        .await
        .unwrap();
    sqlx::query("UPDATE projects SET settings=jsonb_set(settings,'{ai_budget,agent_input_tokens}','41') WHERE id=$1")
        .bind(project).execute(pool).await.unwrap();
    let plan = service.tick(fixed(4)).await.unwrap().plan.unwrap();
    assert!(
        plan.entries
            .iter()
            .any(|e| e.task_id == task && e.decision == PlanDecision::BudgetWait)
    );
    let waiting:bool=sqlx::query_scalar(
        "SELECT c.status='cancelled' AND c.finished_at IS NOT NULL AND t.status='ready' AND t.attempts_used=0
         AND NOT EXISTS(SELECT FROM budget_reservations WHERE task_id=t.id AND status='active')
         AND EXISTS(SELECT FROM budget_waits WHERE task_id=t.id AND cleared_at IS NULL)
         FROM worker_commands c JOIN tasks t ON t.id=c.task_id WHERE c.id=$1")
        .bind(command).fetch_one(pool).await.unwrap();
    assert!(waiting);
    let queue = QueueService::new(pool.clone());
    assert!(
        queue
            .claim_next(&claim_context(worker, project, fixed(5)))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        queue
            .claim_next(&claim_context(worker, second, fixed(6)))
            .await
            .unwrap()
            .unwrap()
            .command
            .task_id,
        Some(other)
    );
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn budget_wait_keeps_task_ready_cancels_queued_command_and_clears_on_raise() {
    let Some(db) = migrated_test_db_or_skip(
        "budget_wait_keeps_task_ready_cancels_queued_command_and_clears_on_raise",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "p301-budget").await;
    seed_worker(pool, "p301-budget-worker", 1, 0).await;
    let task = seed_ready_task(pool, project, "B1", 0, 1).await;
    let queue = QueueService::new(pool.clone());
    let queued = queue
        .queue_task(&QueueTaskRequest {
            task_id: task,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(0),
        })
        .await
        .expect("prequeue");
    let limits = BudgetLimitService::new(pool.clone());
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
            fixed(0),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("limits");
    // A temporary active reservation keeps the task in budget *wait* (recorded spend is zero, so
    // the durable budget hard-stop gate does not stop the loop).
    sqlx::query(
        "INSERT INTO budget_reservations \
         (id, project_id, task_id, reservation_key, cost_micros, tokens, status, expires_at, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 10, 0, 'active', $5, $6, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(project)
    .bind(task)
    .bind(format!("p301-wait-{task}"))
    .bind(fixed(3_600))
    .bind(fixed(0))
    .execute(pool)
    .await
    .expect("reservation");

    let service = SupervisorService::new(pool.clone());
    let waited = service.tick(fixed(1)).await.expect("wait tick");
    assert!(waited.published);
    let plan = waited.plan.expect("plan");
    let entry = plan
        .entries
        .iter()
        .find(|entry| entry.task_id == task)
        .expect("task entry");
    assert_eq!(entry.decision, PlanDecision::BudgetWait);
    assert!(entry.reason.starts_with("budget_wait:"));
    assert!(entry.command_id.is_none());
    let task_state: (String, i32) =
        sqlx::query_as("SELECT status, attempts_used FROM tasks WHERE id = $1")
            .bind(task)
            .fetch_one(pool)
            .await
            .expect("task state");
    assert_eq!(
        task_state,
        ("ready".to_owned(), 0),
        "budget wait consumes no attempt and stays Ready"
    );
    let queued_now: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued','claimed','running')",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("queued now");
    assert_eq!(queued_now, 0, "queued command cancelled for budget wait");
    let command_status: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(queued.command.id)
            .fetch_one(pool)
            .await
            .expect("command status");
    assert_eq!(command_status, "cancelled");
    let wait_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.wait_started'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("wait events");
    assert_eq!(wait_events, 1);
    let cancel_audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'supervisor.command_cancelled'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("cancel audits");
    assert_eq!(cancel_audits, 1);
    // Re-tick does not duplicate wait/cancel events or publish a new version.
    let again = service.tick(fixed(2)).await.expect("wait again");
    assert!(!again.published);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.wait_started'",
        )
        .bind(project)
        .fetch_one(pool)
        .await
        .expect("wait events after"),
        1
    );

    // Raising the project budget clears the wait and schedules the task in the same gate tx.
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
            fixed(3),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("raise limits");
    let cleared = service.tick(fixed(3)).await.expect("cleared tick");
    assert!(cleared.published);
    let cleared_plan = cleared.plan.expect("cleared plan");
    let cleared_entry = cleared_plan
        .entries
        .iter()
        .find(|entry| entry.task_id == task)
        .expect("cleared entry");
    assert_eq!(cleared_entry.decision, PlanDecision::Scheduled);
    assert!(cleared_entry.command_id.is_some());
    let cleared_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.wait_cleared'",
    )
    .bind(project)
    .fetch_one(pool)
    .await
    .expect("cleared events");
    assert_eq!(cleared_events, 1);
    let attempts: i32 = sqlx::query_scalar("SELECT attempts_used FROM tasks WHERE id = $1")
        .bind(task)
        .fetch_one(pool)
        .await
        .expect("attempts");
    assert_eq!(attempts, 0);
    let queued_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status = 'queued'",
    )
    .bind(task)
    .fetch_one(pool)
    .await
    .expect("queued after");
    assert_eq!(queued_after, 1);

    // Task-level cap blocks for attention through the same gate. Queue the task while it is
    // still admissible (every new queue admission now reserves capacity before the command
    // exists), then apply the task cap and spend so the supervisor gates the queued task.
    let task2 = seed_ready_task(pool, project, "B2", 0, 4).await;
    queue
        .queue_task(&QueueTaskRequest {
            task_id: task2,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account),
            now: fixed(4),
        })
        .await
        .expect("prequeue task2");
    limits
        .replace_limits(
            project,
            &ReplaceBudgetLimitsInput {
                project_limit: BudgetLimit::UNLIMITED,
                daily_limit: BudgetLimit::UNLIMITED,
                task_limits: vec![atrium_server::budgets::TaskBudgetLimitRecord {
                    task_id: task2,
                    limit: BudgetLimit::new(Some(0), None),
                }],
                expected_revision: None,
                if_match: None,
            },
            fixed(4),
            None,
            &BudgetActor::system(),
        )
        .await
        .expect("task cap");
    let mut tx = pool.begin().await.expect("tx2");
    append_spend_entry_in_tx(
        &mut tx,
        &NewSpendEntry {
            project_id: project,
            task_id: Some(task2),
            design_generation_job_id: None,
            run_id: None,
            attempt: None,
            source: "test_adjustment".to_owned(),
            idempotency_key: format!("p301-spend-{task2}"),
            cost_micros: 5,
            tokens_in: 0,
            tokens_out: 0,
            cost_known: true,
            tokens_known: true,
            occurred_at: fixed(4),
            created_at: fixed(4),
        },
    )
    .await
    .expect("spend2");
    tx.commit().await.expect("commit spend2");
    // Let the supervisor gate the queued task to Blocked.
    let blocked = service.tick(fixed(5)).await.expect("block tick");
    let blocked_plan = blocked.plan.expect("blocked plan");
    let blocked_entry = blocked_plan
        .entries
        .iter()
        .find(|entry| entry.task_id == task2)
        .expect("blocked entry");
    assert_eq!(blocked_entry.decision, PlanDecision::BudgetBlocked);
    assert!(blocked_entry.reason.starts_with("budget_blocked:"));
    let blocked_state: (String, Option<String>) =
        sqlx::query_as("SELECT status, needs_attention_reason FROM tasks WHERE id = $1")
            .bind(task2)
            .fetch_one(pool)
            .await
            .expect("blocked state");
    assert_eq!(blocked_state.0, "blocked");
    assert_eq!(blocked_state.1.as_deref(), Some("budget_exhausted"));

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn boost_feeds_fair_share_capacity_and_expiry_releases_it() {
    let Some(db) =
        migrated_test_db_or_skip("boost_feeds_fair_share_capacity_and_expiry_releases_it").await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project_a) = seed_account_project(pool, "p301-boost-a").await;
    let (_account_b, project_b) = seed_account_project(pool, "p301-boost-b").await;
    seed_worker(pool, "p301-boost-worker", 3, 0).await;
    sqlx::query(
        "UPDATE projects SET settings = '{\"supervisor_base_slots\": 1}'::jsonb WHERE id = ANY($1)",
    )
    .bind(vec![project_a, project_b])
    .execute(pool)
    .await
    .expect("base slots settings");
    let _a1 = seed_ready_task(pool, project_a, "BA1", 5, 1).await;
    let _a2 = seed_ready_task(pool, project_a, "BA2", 4, 2).await;
    let _b1 = seed_ready_task(pool, project_b, "BB1", 5, 1).await;
    let _b2 = seed_ready_task(pool, project_b, "BB2", 4, 2).await;
    let boosts = BoostService::new(pool.clone());
    let grant = GrantBoostInput {
        project_id: project_a,
        kind: WireBoostKind::CapacitySlots,
        slots: 2,
        starts_at: fixed(0),
        expires_at: fixed(0) + Duration::seconds(60),
        reason: Some("Capacity crunch".to_owned()),
        created_by: Some(account),
        now: fixed(0),
        actor: BudgetActor::user(account, None, None),
    };
    let boost = boosts.grant_boost(&grant).await.expect("grant boost");
    let service = SupervisorService::new(pool.clone());
    let boosted = service.tick(fixed(0)).await.expect("boosted tick");
    assert!(boosted.published);
    let plan = boosted.plan.expect("plan");
    let a_entries: Vec<_> = plan
        .entries
        .iter()
        .filter(|entry| entry.project_id == project_a)
        .collect();
    let b_entries: Vec<_> = plan
        .entries
        .iter()
        .filter(|entry| entry.project_id == project_b)
        .collect();
    assert_eq!(
        a_entries
            .iter()
            .filter(|entry| entry.decision == PlanDecision::Scheduled)
            .count(),
        2
    );
    assert_eq!(
        b_entries
            .iter()
            .filter(|entry| entry.decision == PlanDecision::Scheduled)
            .count(),
        1
    );
    assert_eq!(a_entries[0].boost_slots, 2);
    assert_eq!(a_entries[0].boost_active_count, 1);
    assert_eq!(a_entries[0].project_cap, 3);
    assert_eq!(b_entries[0].boost_slots, 0);
    assert_eq!(b_entries[0].project_cap, 1);

    let after_expiry = service.tick(fixed(120)).await.expect("expiry tick");
    assert!(after_expiry.published);
    let expired_plan = after_expiry.plan.expect("expired plan");
    let expired_a = expired_plan
        .entries
        .iter()
        .find(|entry| entry.project_id == project_a)
        .expect("project a entry");
    assert_eq!(expired_a.boost_slots, 0);
    assert_eq!(expired_a.project_cap, 1);
    let released: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT released_at FROM temporary_boosts WHERE id = $1")
            .bind(boost.id)
            .fetch_one(pool)
            .await
            .expect("released boost");
    assert!(released.is_some());
    let expiry_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'budget.boost_expired'",
    )
    .bind(project_a)
    .fetch_one(pool)
    .await
    .expect("expiry events");
    assert_eq!(expiry_events, 1);

    drop(service);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn deploy_drain_stops_scheduling_reports_bounded_wait_and_resumes_idempotently() {
    let Some(db) = migrated_test_db_or_skip(
        "deploy_drain_stops_scheduling_reports_bounded_wait_and_resumes_idempotently",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, project) = seed_account_project(pool, "p301-deploy").await;
    let worker = seed_worker(pool, "p301-deploy-worker", 2, 0).await;
    let task1 = seed_ready_task(pool, project, "DD1", 5, 1).await;
    let service = SupervisorService::new(pool.clone());
    let queue = QueueService::new(pool.clone());
    let _ = service.tick(fixed(0)).await.expect("tick");
    let claimed = queue
        .claim_next(&claim_context(worker, project, fixed(0)))
        .await
        .expect("claim")
        .expect("claimed");
    let secret = "atr_pat_TEST_p301_deploy_secret_value";
    let status = service
        .start_deploy_drain(
            fixed(1),
            Some(60_000),
            Some(&format!("deploy for token={secret}")),
            Some(account),
        )
        .await
        .expect("start drain");
    let task2 = seed_ready_task(pool, project, "DD2", 4, 2).await;
    assert!(status.active);
    assert!(!status.drained);
    assert_eq!(status.active_leases, 1);
    assert_eq!(status.revision, 2);
    let reason = status.reason.clone().expect("reason");
    assert!(!reason.contains(secret), "deploy reason must be redacted");
    assert!(reason.contains("[REDACTED]"));
    // Idempotent start emits no duplicate start event/revision bump.
    let second_start = service
        .start_deploy_drain(fixed(1), Some(60_000), Some("again"), Some(account))
        .await
        .expect("start again");
    assert_eq!(second_start.revision, status.revision);
    let started_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.deploy_drain_started'",
    )
    .fetch_one(pool)
    .await
    .expect("started events");
    assert_eq!(started_events, 1);

    // Tick while deploy draining does not enqueue new work (task2 stays without command).
    let draining_tick = service.tick(fixed(2)).await.expect("drain tick");
    assert!(draining_tick.deploy_drain.active);
    let draining_plan = draining_tick.plan.expect("plan");
    assert!(draining_plan.entries.iter().all(|entry| {
        entry.decision == PlanDecision::DeployDraining || entry.decision == PlanDecision::NoCapacity
    }));
    let task2_queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task' \
         AND status IN ('queued','claimed','running')",
    )
    .bind(task2)
    .fetch_one(pool)
    .await
    .expect("task2 queued");
    assert_eq!(task2_queued, 0);

    // Bounded wait: active lease blocks drain until completion; timeout is reported once.
    let before_completion = service
        .evaluate_deploy_drain(fixed(3))
        .await
        .expect("evaluate");
    assert!(!before_completion.drained);
    complete_noop(&queue, &claimed, fixed(3)).await;
    let drained = service
        .evaluate_deploy_drain(fixed(4))
        .await
        .expect("drained");
    assert!(drained.active);
    assert!(drained.drained);
    assert_eq!(drained.active_leases, 0);
    let drained_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.deploy_drain_drained'",
    )
    .fetch_one(pool)
    .await
    .expect("drained events");
    assert_eq!(drained_events, 1);
    let drained_again = service
        .evaluate_deploy_drain(fixed(5))
        .await
        .expect("drained again");
    assert!(drained_again.drained);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE type = 'supervisor.deploy_drain_drained'",
        )
        .fetch_one(pool)
        .await
        .expect("drained events again"),
        1
    );

    // Resume is idempotent and restores scheduling/claiming.
    let resumed = service
        .resume_deploy_drain(fixed(6), Some(account))
        .await
        .expect("resume");
    assert!(!resumed.active);
    assert_eq!(resumed.revision, 3);
    let resumed_again = service
        .resume_deploy_drain(fixed(6), Some(account))
        .await
        .expect("resume again");
    assert_eq!(resumed_again.revision, resumed.revision);
    let resumed_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.deploy_drain_resumed'",
    )
    .fetch_one(pool)
    .await
    .expect("resumed events");
    assert_eq!(resumed_events, 1);
    let after_resume = service.tick(fixed(7)).await.expect("tick resumed");
    assert_eq!(after_resume.queue_state, SupervisorQueueState::Running);
    let claimed_after = queue
        .claim_next(&claim_context(worker, project, fixed(7)))
        .await
        .expect("claim after resume")
        .expect("resumed deploy drain allows claims again");

    // Timeout path: an active lease past the bounded timeout reports timed_out once.
    let timed = service
        .start_deploy_drain(fixed(100), Some(1_000), None, Some(account))
        .await
        .expect("start timeout drain");
    assert!(!timed.timed_out);
    assert_eq!(timed.active_leases, 1);
    let timeout_status = service
        .evaluate_deploy_drain(fixed(103))
        .await
        .expect("timeout eval");
    assert!(timeout_status.timed_out);
    assert!(!timeout_status.drained);
    let timeout_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'supervisor.deploy_drain_timed_out'",
    )
    .fetch_one(pool)
    .await
    .expect("timeout events");
    assert_eq!(timeout_events, 1);
    let timeout_again = service
        .evaluate_deploy_drain(fixed(104))
        .await
        .expect("timeout again");
    assert!(timeout_again.timed_out);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM events WHERE type = 'supervisor.deploy_drain_timed_out'",
        )
        .fetch_one(pool)
        .await
        .expect("timeout events again"),
        1
    );
    complete_noop(&queue, &claimed_after, fixed(105)).await;
    let drained_after_timeout = service
        .evaluate_deploy_drain(fixed(105))
        .await
        .expect("drained after timeout");
    assert!(drained_after_timeout.drained);
    let _ = service.resume_deploy_drain(fixed(106), Some(account)).await;
    let _ = (task1, task2);

    // No fixture secret or task title ever appears in events/audit payloads.
    let event_text: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM events")
        .fetch_all(pool)
        .await
        .expect("event payloads");
    let audit_text: Vec<String> = sqlx::query_scalar("SELECT metadata::text FROM audit_events")
        .fetch_all(pool)
        .await
        .expect("audit metadata");
    for text in event_text.into_iter().chain(audit_text) {
        assert!(
            !text.contains(secret),
            "secret leaked into audit/event: {text}"
        );
        assert!(!text.contains("DD1"), "task title leaked into audit/event");
        assert!(!text.contains("DD2"), "task title leaked into audit/event");
    }

    drop(service);
    drop(queue);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn archived_projects_excluded_and_pure_planner_matches_db_plan_order() {
    let Some(db) = migrated_test_db_or_skip(
        "archived_projects_excluded_and_pure_planner_matches_db_plan_order",
    )
    .await
    else {
        return;
    };
    let pool = db.pool();
    let (account, active_project) = seed_account_project(pool, "p301-active").await;
    let (_archived_account, archived_project) = seed_account_project(pool, "p301-archived").await;
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(archived_project)
        .execute(pool)
        .await
        .expect("archive");
    seed_worker(pool, "p301-active-worker", 1, 0).await;
    let active_task = seed_ready_task(
        pool,
        active_project,
        "Secret title atr_pat_TEST_title",
        5,
        1,
    )
    .await;
    let archived_task = seed_ready_task(pool, archived_project, "Archived task", 9, 1).await;
    let service = SupervisorService::new(pool.clone());
    let outcome = service.tick(fixed(0)).await.expect("tick");
    let plan = outcome.plan.expect("plan");
    assert_eq!(plan.entries.len(), 1);
    assert_eq!(plan.entries[0].project_id, active_project);
    assert_eq!(plan.entries[0].task_id, active_task);
    let archived_commands: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id = $1")
            .bind(archived_task)
            .fetch_one(pool)
            .await
            .expect("archived commands");
    assert_eq!(
        archived_commands, 0,
        "archived project tasks never scheduled"
    );
    let archived_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(archived_task)
        .fetch_one(pool)
        .await
        .expect("archived task status");
    assert_eq!(archived_status, "ready");
    let events_text: Vec<String> =
        sqlx::query_scalar("SELECT payload::text FROM events WHERE type LIKE 'supervisor.%'")
            .fetch_all(pool)
            .await
            .expect("supervisor events");
    for text in &events_text {
        assert!(!text.contains("atr_pat_TEST_title"));
        assert!(!text.contains("Secret title"));
    }

    // The pure planner produces the same ordered task ids for the same snapshot.
    let pure = compute_plan(&PlannerInput {
        now_unix_millis: BASE_UNIX * 1_000,
        pool_capacity: 1,
        rotation_offset: 0,
        deploy_draining: false,
        projects: vec![PlannerProject {
            team_boosts: BTreeMap::new(),
            team_in_flight: BTreeMap::new(),
            agent_total_capacity: 0,
            agent_total_in_flight: 0,
            role_capacities: BTreeMap::new(),
            role_in_flight: BTreeMap::new(),
            project_id: active_project,
            loop_state: ProjectLoopState::Active,
            base_capacity: 1,
            boosts: Vec::new(),
        }],
        tasks: vec![PlannerTask {
            team_id: None,
            role_key: None,
            task_id: active_task,
            project_id: active_project,
            priority: 5,
            created_at: fixed(1),
            kind: TaskKind::Implementation,
            existing_command_id: None,
            exclusion: None,
            exclusion_reason: None,
        }],
        in_flight_by_project: BTreeMap::new(),
    });
    assert_eq!(
        pure.entries
            .iter()
            .map(|entry| entry.task_id)
            .collect::<Vec<_>>(),
        vec![active_task]
    );
    let _ = account;

    drop(service);
    db.cleanup().await.expect("cleanup");
}
