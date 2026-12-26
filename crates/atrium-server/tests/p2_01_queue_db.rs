//! P2-01 real-PostgreSQL queue/lease tests: enqueue idempotency, transactional concurrent claims,
//! allowlist/loop/capacity gating, stale-command handling, lease renewal/release/expiry recovery,
//! worker restart safety, heartbeat/status updates and stale worker reconciliation.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use atrium_core::{FailureReason, RunStatus, TaskKind, TaskStatus};
use atrium_server::queue::{
    CancelCommandRequest, CancelTaskRequest, ClaimContext, CommandCompletionHook,
    CommandCompletionStatus, CommandKind, CompleteCommandRequest, CompletionContext,
    CompletionHookFuture, CreateTaskInput, EnqueueMergeRunRequest, EnqueueRunTaskRequest,
    EventQuery, NoopCompletionHook, ProjectLoopState, QueueActor, QueueConfig, QueueError,
    QueueService, QueueTaskRequest, RecoveredCommand, ReleaseLeaseRequest, RenewLeaseRequest,
    SetProjectLoopStateRequest, TaskTransitionInput, WorkerHeartbeatUpdate, WorkerStatus,
};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use support::db::migrated_test_db_or_skip;

const BASE_UNIX: i64 = 1_800_000_000;

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(BASE_UNIX + seconds).expect("fixed timestamp")
}

fn new_id() -> Uuid {
    Uuid::now_v7()
}

async fn seed_project(pool: &PgPool, slug: &str) -> (Uuid, Uuid) {
    let account = new_id();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Queue Test User')",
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

async fn insert_worker(pool: &PgPool, key: &str, now: OffsetDateTime) -> Uuid {
    let worker = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, last_heartbeat_at) \
         VALUES ($1, $2, 'Queue Test Worker', 'idle', $3)",
    )
    .bind(worker)
    .bind(key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    worker
}

async fn insert_worker_with_capacity(
    pool: &PgPool,
    key: &str,
    now: OffsetDateTime,
    slots: i32,
) -> Uuid {
    let worker = new_id();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, status, capacity_slots, last_heartbeat_at) \
         VALUES ($1, $2, 'Queue Test Worker', 'idle', $3, $4)",
    )
    .bind(worker)
    .bind(key)
    .bind(slots)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    worker
}

async fn create_task(
    service: &QueueService,
    project: Uuid,
    account: Uuid,
    title: &str,
    priority: i32,
    now: OffsetDateTime,
) -> atrium_server::queue::TaskRecord {
    service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: Some("Queue test task".to_owned()),
            kind: TaskKind::Implementation,
            priority,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("create task")
}

async fn queue_task(
    service: &QueueService,
    task_id: Uuid,
    account: Uuid,
    priority: Option<i32>,
    payload: serde_json::Value,
    now: OffsetDateTime,
) -> atrium_server::queue::QueueTaskOutcome {
    service
        .queue_task(&QueueTaskRequest {
            task_id,
            expected_revision: None,
            payload: Some(payload),
            priority,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("queue task")
}

fn run_kinds() -> Vec<CommandKind> {
    vec![CommandKind::RunTask, CommandKind::MergeRun]
}

fn claim_context(
    worker: Uuid,
    projects: &[Uuid],
    kinds: Vec<CommandKind>,
    slots: u32,
    now: OffsetDateTime,
) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: projects.to_vec(),
        supported_kinds: kinds,
        available_slots: slots,
        now,
    }
}

struct StubHook {
    calls: Arc<AtomicUsize>,
    fail: bool,
    update_task_to_review: bool,
}

impl StubHook {
    fn new(calls: Arc<AtomicUsize>) -> Self {
        Self {
            calls,
            fail: false,
            update_task_to_review: true,
        }
    }
}

impl CommandCompletionHook for StubHook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err(QueueError::Conflict("stub hook failure"));
            }
            if let Some(run_id) = context.run_id {
                let current = atrium_server::queue::lock_run_in_tx(tx, run_id)
                    .await?
                    .ok_or(QueueError::Conflict("run missing"))?;
                if current.status == RunStatus::Starting {
                    atrium_server::queue::transition_run_in_tx(
                        tx,
                        &atrium_server::queue::RunTransitionInput {
                            run_id,
                            expected_status: Some(RunStatus::Starting),
                            expected_revision: Some(current.revision),
                            to: RunStatus::Running,
                            failure_reason: None,
                            failure_feedback: None,
                            failure_message: None,
                            actor: QueueActor::Worker(context.worker_id.unwrap()),
                            now: context.recorded_at,
                        },
                    )
                    .await?;
                }
                let current = atrium_server::queue::lock_run_in_tx(tx, run_id)
                    .await?
                    .ok_or(QueueError::Conflict("run missing"))?;
                if current.status == RunStatus::Running
                    && atrium_core::RunStateMachine::can_transition(
                        current.status,
                        RunStatus::Succeeded,
                    )
                {
                    atrium_server::queue::transition_run_in_tx(
                        tx,
                        &atrium_server::queue::RunTransitionInput {
                            run_id,
                            expected_status: Some(RunStatus::Running),
                            expected_revision: Some(current.revision),
                            to: RunStatus::Succeeded,
                            failure_reason: None,
                            failure_feedback: None,
                            failure_message: None,
                            actor: QueueActor::Worker(context.worker_id.unwrap()),
                            now: context.recorded_at,
                        },
                    )
                    .await?;
                }
            }
            if self.update_task_to_review {
                let task = atrium_server::queue::lock_task_in_tx(tx, context.task_id)
                    .await?
                    .ok_or(QueueError::Conflict("task missing"))?;
                if task.status == TaskStatus::Running {
                    atrium_server::queue::transition_task_in_tx(
                        tx,
                        &TaskTransitionInput {
                            task_id: task.id,
                            expected_status: Some(TaskStatus::Running),
                            expected_revision: Some(task.revision),
                            to: TaskStatus::Review,
                            reason: Some("completed".to_owned()),
                            attempt_budget: None,
                            actor: QueueActor::Worker(context.worker_id.unwrap()),
                            now: context.recorded_at,
                        },
                    )
                    .await?;
                }
            }
            let event = atrium_server::queue::NewEvent::new(
                "run.event",
                Some(context.project_id),
                QueueActor::Worker(context.worker_id.unwrap()),
                serde_json::json!({
                    "run_id": context.run_id,
                    "event_type": "run.finished",
                    "summary": "stub completion",
                }),
                context.recorded_at,
            )
            .with_links(Some(context.task_id), context.run_id, context.worker_id);
            atrium_server::queue::append_event_in_tx(tx, &event).await?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn queue_task_enqueue_idempotency_redaction_and_cancel() {
    let Some(db) =
        migrated_test_db_or_skip("queue_task_enqueue_idempotency_redaction_and_cancel").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "enqueue-idempotency").await;
    let task = create_task(&service, project, account, "Implement queue", 5, at(0)).await;
    assert_eq!(task.status, TaskStatus::Backlog);
    assert_eq!(task.revision, 1);
    assert_eq!(task.queue_epoch, 0);

    let payload = serde_json::json!({
        "prompt": "do the work",
        "password": "TEST_QueueSecretValue",
        "api_key": "TEST_QueueApiKey",
        "nested": {"Authorization": "Bearer TEST_QueueBearer"}
    });
    let outcome = queue_task(&service, task.id, account, Some(5), payload.clone(), at(1)).await;
    assert!(!outcome.replayed);
    assert_eq!(outcome.task.status, TaskStatus::Ready);
    assert_eq!(outcome.task.revision, 2);
    assert_eq!(outcome.task.queue_epoch, 1);
    assert_eq!(outcome.command.kind, CommandKind::RunTask);
    assert_eq!(outcome.command.status.as_str(), "queued");
    assert_eq!(outcome.command.priority, 5);
    assert_eq!(
        outcome.command.idempotency_key,
        format!("run_task:{}:1", task.id)
    );
    let serialized = serde_json::to_string(&outcome.command.payload).expect("serialize payload");
    for secret in [
        "TEST_QueueSecretValue",
        "TEST_QueueApiKey",
        "TEST_QueueBearer",
    ] {
        assert!(!serialized.contains(secret), "payload leaked {secret}");
    }
    assert_eq!(outcome.command.payload["password"], "[REDACTED]");
    assert_eq!(
        outcome.command.payload["nested"]["Authorization"],
        "[REDACTED]"
    );
    assert_eq!(outcome.command.payload["prompt"], "do the work");

    let event_count_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("count events");
    let audit_count_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("count audit");
    let replay = queue_task(&service, task.id, account, Some(5), payload, at(2)).await;
    assert!(replay.replayed);
    assert_eq!(replay.command.id, outcome.command.id);
    let command_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM worker_commands WHERE task_id = $1")
            .bind(task.id)
            .fetch_one(&pool)
            .await
            .expect("count commands");
    assert_eq!(command_count, 1);
    let event_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("count events again");
    let audit_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("count audit again");
    assert_eq!(event_count_after, event_count_before);
    assert_eq!(audit_count_after, audit_count_before);

    // Merge-run enqueue keyed by run.
    let run_id = new_id();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, 'succeeded')",
    )
    .bind(run_id)
    .bind(task.id)
    .execute(&pool)
    .await
    .expect("insert run");
    let merge_request = EnqueueMergeRunRequest {
        run_id,
        idempotency_key: None,
        payload: serde_json::json!({"target_branch": "dev"}),
        priority: Some(7),
        actor: QueueActor::User(account),
        now: at(3),
    };
    let merge_one = service
        .enqueue_merge_run(&merge_request)
        .await
        .expect("enqueue merge");
    assert!(!merge_one.replayed);
    assert_eq!(merge_one.command.kind, CommandKind::MergeRun);
    assert_eq!(
        merge_one.command.idempotency_key,
        format!("merge_run:{run_id}")
    );
    assert_eq!(merge_one.command.run_id, Some(run_id));
    let merge_replay = service
        .enqueue_merge_run(&merge_request)
        .await
        .expect("replay merge enqueue");
    assert!(merge_replay.replayed);
    assert_eq!(merge_replay.command.id, merge_one.command.id);
    // A worker already owns the command and may need this task. A replay
    // must release its locks without waiting in the opposite direction.
    let mut claiming = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM worker_commands WHERE id=$1 FOR UPDATE")
        .bind(merge_one.command.id)
        .fetch_one(claiming.as_mut())
        .await
        .unwrap();
    for key in [
        None,
        Some(merge_one.command.idempotency_key.clone()),
        Some("other:merge".to_string()),
    ] {
        let mut concurrent = merge_request.clone();
        concurrent.idempotency_key = key;
        let conflict = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            service.enqueue_merge_run(&concurrent),
        )
        .await
        .expect("merge replay waited on the command");
        assert!(matches!(conflict, Err(QueueError::Conflict(_))));
    }
    claiming.rollback().await.unwrap();
    let mut conflict_request = merge_request.clone();
    conflict_request.payload = serde_json::json!({"target_branch": "main"});
    let conflict = service
        .enqueue_merge_run(&conflict_request)
        .await
        .expect_err("conflicting merge payload");
    assert!(matches!(conflict, QueueError::IdempotencyConflict(_)));

    // Task cancellation cancels active commands/runs idempotently.
    let cancelled = service
        .cancel_task(&CancelTaskRequest {
            task_id: task.id,
            expected_revision: Some(2),
            reason: Some("not needed TEST_CancelSecret".to_owned()),
            actor: QueueActor::User(account),
            now: at(4),
        })
        .await
        .expect("cancel task");
    assert!(!cancelled.replayed);
    assert_eq!(cancelled.task.status, TaskStatus::Cancelled);
    assert_eq!(cancelled.task.revision, 3);
    assert_eq!(cancelled.cancelled_commands.len(), 2);
    assert!(
        cancelled
            .cancelled_commands
            .iter()
            .all(|command| command.status.as_str() == "cancelled")
    );
    let cancelled_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'task.status_changed'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("count status events");
    let audit_before_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("count audit before replay");
    let replay_cancel = service
        .cancel_task(&CancelTaskRequest {
            task_id: task.id,
            expected_revision: None,
            reason: None,
            actor: QueueActor::User(account),
            now: at(5),
        })
        .await
        .expect("replay cancel");
    assert!(replay_cancel.replayed);
    assert_eq!(
        replay_cancel.cancelled_commands,
        Vec::<atrium_server::queue::WorkerCommandRecord>::new()
    );
    let cancelled_events_after: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'task.status_changed'",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("count status events after replay");
    assert_eq!(cancelled_events_after, cancelled_events);
    let audit_after_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("count audit after replay");
    assert_eq!(audit_after_replay, audit_before_replay);
    let stale_revision = service
        .cancel_task(&CancelTaskRequest {
            task_id: task.id,
            expected_revision: Some(1),
            reason: None,
            actor: QueueActor::User(account),
            now: at(6),
        })
        .await
        .expect_err("stale revision cancel");
    assert!(matches!(
        stale_revision,
        QueueError::RevisionConflict { current: 3 }
    ));

    // Idempotent command cancellation.
    let command_cancel = service
        .cancel_command(&CancelCommandRequest {
            command_id: outcome.command.id,
            reason: None,
            actor: QueueActor::User(account),
            now: at(7),
        })
        .await
        .expect("idempotent cancel command");
    assert!(command_cancel.replayed);
    assert_eq!(command_cancel.command.status.as_str(), "cancelled");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn enqueue_run_task_explicit_key_validation_and_active_guard() {
    let Some(db) =
        migrated_test_db_or_skip("enqueue_run_task_explicit_key_validation_and_active_guard").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "enqueue-explicit-key").await;
    let task = create_task(&service, project, account, "Explicit key task", 0, at(0)).await;
    let ready = service
        .transition_task(&TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Backlog),
            expected_revision: Some(1),
            to: TaskStatus::Ready,
            reason: None,
            attempt_budget: None,
            actor: QueueActor::User(account),
            now: at(1),
        })
        .await
        .expect("transition ready");
    assert_eq!(ready.status, TaskStatus::Ready);

    let request = EnqueueRunTaskRequest {
        task_id: task.id,
        idempotency_key: Some("custom-run-key".to_owned()),
        payload: serde_json::json!({"foo": "bar", "secret": "TEST_ExplicitSecret"}),
        priority: Some(3),
        actor: QueueActor::User(account),
        now: at(2),
    };
    let created = service
        .enqueue_run_task(&request)
        .await
        .expect("enqueue run");
    assert!(!created.replayed);
    assert_eq!(created.command.idempotency_key, "custom-run-key");
    assert_eq!(created.command.payload["secret"], "[REDACTED]");
    let replay = service
        .enqueue_run_task(&request)
        .await
        .expect("replay run");
    assert!(replay.replayed);
    assert_eq!(replay.command.id, created.command.id);

    let mut conflicting = request.clone();
    conflicting.payload = serde_json::json!({"foo": "changed"});
    let conflict = service
        .enqueue_run_task(&conflicting)
        .await
        .expect_err("different payload same key");
    assert!(matches!(conflict, QueueError::IdempotencyConflict(_)));

    // A different key while one run_task is active returns the active command (no duplicate).
    let mut other_key = request.clone();
    other_key.idempotency_key = Some("another-key".to_owned());
    other_key.payload = serde_json::json!({"foo": "bar"});
    let active = service
        .enqueue_run_task(&other_key)
        .await
        .expect("active guard");
    assert!(active.replayed);
    assert_eq!(active.command.id, created.command.id);
    let active_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status IN ('queued','claimed','running')",
    )
    .bind(task.id)
    .fetch_one(&pool)
    .await
    .expect("count active commands");
    assert_eq!(active_count, 1);

    // Queueing an already-ready task is idempotent too.
    let outcome = queue_task(
        &service,
        task.id,
        account,
        None,
        serde_json::json!({"other": "payload"}),
        at(3),
    )
    .await;
    assert!(outcome.replayed);
    assert_eq!(outcome.command.id, created.command.id);
    assert_eq!(outcome.task.status, TaskStatus::Ready);

    // Invalid requests fail validation before persistence.
    assert!(matches!(
        service
            .create_task(&CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: project,
                parent_id: None,
                title: "  ".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 0,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(4),
            })
            .await
            .expect_err("blank title"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .create_task(&CreateTaskInput {
                required_capabilities: Vec::new(),
                team_id: None,
                project_id: project,
                parent_id: None,
                title: "Bad priority".to_owned(),
                description: None,
                kind: TaskKind::Implementation,
                priority: 2_000_000,
                role_key: None,
                acceptance_criteria: None,
                retry_guidance: None,
                actor: QueueActor::User(account),
                now: at(4),
            })
            .await
            .expect_err("priority out of range"),
        QueueError::Validation(_)
    ));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn concurrent_claims_never_double_claim_and_order_by_priority_created() {
    let Some(db) = migrated_test_db_or_skip(
        "concurrent_claims_never_double_claim_and_order_by_priority_created",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let config = QueueConfig {
        lease_ttl: Duration::seconds(60),
        ..QueueConfig::default()
    };
    let service = QueueService::with_config(pool.clone(), config);
    let (account, project) = seed_project(&pool, "claim-order").await;
    support::provision_programmers(&pool, project, 4).await;

    // Deterministic ordering: priority DESC, created_at ASC.
    let t_low = create_task(&service, project, account, "Low", 1, at(0)).await;
    let t_high = create_task(&service, project, account, "High", 10, at(0)).await;
    let t_tie_new = create_task(&service, project, account, "Tie new", 5, at(0)).await;
    let t_tie_old = create_task(&service, project, account, "Tie old", 5, at(0)).await;
    queue_task(
        &service,
        t_low.id,
        account,
        Some(1),
        serde_json::json!({"n": 1}),
        at(4),
    )
    .await;
    queue_task(
        &service,
        t_high.id,
        account,
        Some(10),
        serde_json::json!({"n": 2}),
        at(9),
    )
    .await;
    queue_task(
        &service,
        t_tie_new.id,
        account,
        Some(5),
        serde_json::json!({"n": 3}),
        at(8),
    )
    .await;
    queue_task(
        &service,
        t_tie_old.id,
        account,
        Some(5),
        serde_json::json!({"n": 4}),
        at(2),
    )
    .await;

    let mut order = Vec::new();
    for index in 0..4 {
        let worker = insert_worker(&pool, &format!("order-worker-{index}"), at(100)).await;
        let claimed = service
            .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(100)))
            .await
            .expect("claim ordered")
            .expect("command available");
        order.push(claimed.command.task_id.expect("task id"));
    }
    assert_eq!(
        order,
        vec![t_high.id, t_tie_old.id, t_tie_new.id, t_low.id],
        "claims must be priority DESC then created_at ASC"
    );
    let none = service
        .claim_next(&claim_context(
            insert_worker(&pool, "order-empty-worker", at(100)).await,
            &[project],
            run_kinds(),
            1,
            at(100),
        ))
        .await
        .expect("empty claim");
    assert!(none.is_none());

    // Concurrent claims over a fresh project: 16 workers race for 8 commands.
    let (_, concurrent_project) = seed_project(&pool, "claim-concurrency").await;
    support::provision_programmers(&pool, concurrent_project, 8).await;
    let mut task_ids = Vec::new();
    for index in 0..8 {
        let task = create_task(
            &service,
            concurrent_project,
            account,
            &format!("Concurrent {index}"),
            index,
            at(10),
        )
        .await;
        queue_task(
            &service,
            task.id,
            account,
            Some(index),
            serde_json::json!({"index": index}),
            at(20),
        )
        .await;
        task_ids.push(task.id);
    }
    let mut workers = Vec::new();
    for index in 0..16 {
        workers.push(insert_worker(&pool, &format!("concurrent-worker-{index}"), at(100)).await);
    }
    let clock = at(100);
    let mut handles = Vec::new();
    for worker in workers {
        let service = service.clone();
        handles.push(tokio::spawn(async move {
            service
                .claim_next(&claim_context(
                    worker,
                    &[concurrent_project],
                    run_kinds(),
                    1,
                    clock,
                ))
                .await
                .expect("concurrent claim")
        }));
    }
    let mut claimed = Vec::new();
    for handle in handles {
        if let Some(command) = handle.await.expect("join claim") {
            claimed.push(command);
        }
    }
    assert_eq!(
        claimed.len(),
        8,
        "each command must be claimed exactly once"
    );
    let claimed_command_ids: BTreeSet<Uuid> = claimed.iter().map(|c| c.command.id).collect();
    assert_eq!(claimed_command_ids.len(), 8);
    let claimed_task_ids: BTreeSet<Uuid> = claimed
        .iter()
        .map(|c| c.command.task_id.expect("task id"))
        .collect();
    assert_eq!(claimed_task_ids.len(), 8);
    assert!(claimed_task_ids.is_subset(&task_ids.iter().copied().collect()));
    for claimed_command in &claimed {
        assert_eq!(claimed_command.command.status.as_str(), "running");
        assert_eq!(
            claimed_command.command.worker_id,
            Some(claimed_command.command.worker_id.unwrap())
        );
        assert_eq!(claimed_command.attempt, 1);
        assert!(claimed_command.run.is_some());
        assert_ne!(claimed_command.lease_token, "");
    }
    let persisted_running: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE project_id = $1 AND status = 'running'",
    )
    .bind(concurrent_project)
    .fetch_one(&pool)
    .await
    .expect("count running");
    assert_eq!(persisted_running, 8);
    let runs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM runs r JOIN tasks t ON t.id = r.task_id WHERE t.project_id = $1",
    )
    .bind(concurrent_project)
    .fetch_one(&pool)
    .await
    .expect("count runs");
    assert_eq!(runs, 8);
    let agents: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT r.agent_id) FROM runs r JOIN tasks t ON t.id = r.task_id WHERE t.project_id = $1",
    )
    .bind(concurrent_project)
    .fetch_one(&pool)
    .await
    .expect("count assigned agents");
    assert_eq!(agents, 8, "one active worker command per roster agent");
    let ready_or_running: Vec<(String, i32, i32)> = sqlx::query_as(
        "SELECT status, attempts_used, infra_attempts FROM tasks WHERE project_id = $1",
    )
    .bind(concurrent_project)
    .fetch_all(&pool)
    .await
    .expect("read tasks");
    assert!(
        ready_or_running
            .iter()
            .all(|(status, attempts, infra)| status == "running" && *attempts == 1 && *infra == 0)
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn claim_respects_allowlist_loop_state_worker_capacity_and_revocation() {
    let Some(db) = migrated_test_db_or_skip(
        "claim_respects_allowlist_loop_state_worker_capacity_and_revocation",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project_a) = seed_project(&pool, "gate-a").await;
    let (_, project_b) = seed_project(&pool, "gate-b").await;
    let (_, project_c) = seed_project(&pool, "gate-c").await;
    let (_, project_d) = seed_project(&pool, "gate-d").await;
    for (project, title) in [
        (project_a, "Task A"),
        (project_b, "Task B"),
        (project_c, "Task C"),
        (project_d, "Task D"),
    ] {
        let task = create_task(&service, project, account, title, 0, at(0)).await;
        queue_task(
            &service,
            task.id,
            account,
            None,
            serde_json::json!({}),
            at(1),
        )
        .await;
    }
    service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project_b,
            state: ProjectLoopState::Paused,
            expected_revision: None,
            actor_account_id: Some(account),
            now: at(2),
        })
        .await
        .expect("pause project b");
    service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project_c,
            state: ProjectLoopState::Draining,
            expected_revision: None,
            actor_account_id: Some(account),
            now: at(2),
        })
        .await
        .expect("drain project c");

    let worker = insert_worker_with_capacity(&pool, "gating-worker", at(100), 2).await;
    let allowed = [project_a, project_b, project_c, project_d];
    let first = service
        .claim_next(&claim_context(
            worker,
            &[project_a, project_b, project_c],
            run_kinds(),
            2,
            at(100),
        ))
        .await
        .expect("claim first")
        .expect("project A queued");
    assert_eq!(first.command.project_id, project_a);
    // D is outside the token allowlist; B paused and C draining are ineligible.
    let second = service
        .claim_next(&claim_context(
            worker,
            &[project_b, project_c],
            run_kinds(),
            2,
            at(100),
        ))
        .await
        .expect("claim gated");
    assert!(second.is_none());
    let cross = service
        .claim_next(&claim_context(
            worker,
            &[project_a],
            run_kinds(),
            2,
            at(100),
        ))
        .await
        .expect("claim cross");
    assert!(cross.is_none());

    service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project_b,
            state: ProjectLoopState::Active,
            expected_revision: Some(2),
            actor_account_id: Some(account),
            now: at(3),
        })
        .await
        .expect("resume project b");
    let resumed = service
        .claim_next(&claim_context(
            worker,
            &[project_b],
            run_kinds(),
            2,
            at(100),
        ))
        .await
        .expect("claim resumed");
    assert_eq!(resumed.expect("B claimable").command.project_id, project_b);

    // Both capacity slots of the worker are now in use.
    let full = service
        .claim_next(&claim_context(worker, &allowed, run_kinds(), 2, at(100)))
        .await
        .expect("claim at capacity");
    assert!(full.is_none());

    // Completing a lease frees capacity; C becomes claimable after activation.
    service
        .complete_command_noop(&CompleteCommandRequest {
            command_id: first.command.id,
            worker_id: worker,
            lease_id: first.lease_id,
            lease_token: first.lease_token.clone(),
            idempotency_key: None,
            status: CommandCompletionStatus::Succeeded,
            result: Some(serde_json::json!({"ok": true})),
            error: None,
            usage: None,
            artifacts: Vec::new(),
            started_at: None,
            finished_at: None,
            now: at(101),
        })
        .await
        .expect("complete first");
    service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project_c,
            state: ProjectLoopState::Active,
            expected_revision: Some(2),
            actor_account_id: Some(account),
            now: at(3),
        })
        .await
        .expect("resume project c");
    let after_free = service
        .claim_next(&claim_context(worker, &allowed, run_kinds(), 1, at(102)))
        .await
        .expect("claim after capacity free")
        .expect("command available");
    assert_eq!(after_free.command.project_id, project_c);

    // Revoked/unknown worker rejections.
    sqlx::query("UPDATE workers SET revoked_at = $1 WHERE id = $2")
        .bind(at(102))
        .bind(worker)
        .execute(&pool)
        .await
        .expect("revoke worker");
    assert!(matches!(
        service
            .claim_next(&claim_context(worker, &allowed, run_kinds(), 1, at(103)))
            .await
            .expect_err("revoked worker"),
        QueueError::WorkerRevoked
    ));
    let unknown = new_id();
    assert!(matches!(
        service
            .claim_next(&claim_context(unknown, &allowed, run_kinds(), 1, at(103)))
            .await
            .expect_err("unknown worker"),
        QueueError::NotFound(_)
    ));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn stale_commands_are_cancelled_and_claim_scans_next_candidate() {
    let Some(db) =
        migrated_test_db_or_skip("stale_commands_are_cancelled_and_claim_scans_next_candidate")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "stale-command").await;
    support::provision_programmers(&pool, project, 2).await;
    let stale_task = create_task(&service, project, account, "Stale task", 10, at(0)).await;
    let stale = queue_task(
        &service,
        stale_task.id,
        account,
        Some(10),
        serde_json::json!({"stale": true}),
        at(1),
    )
    .await;
    // Simulate the task leaving Ready without cancelling the queued command.
    sqlx::query("UPDATE tasks SET status = 'running' WHERE id = $1")
        .bind(stale_task.id)
        .execute(&pool)
        .await
        .expect("force stale task state");
    let valid_task = create_task(&service, project, account, "Valid task", 1, at(0)).await;
    let valid = queue_task(
        &service,
        valid_task.id,
        account,
        Some(1),
        serde_json::json!({"stale": false}),
        at(2),
    )
    .await;

    let worker = insert_worker(&pool, "stale-worker", at(100)).await;
    let claimed = service
        .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(100)))
        .await
        .expect("claim scans next")
        .expect("valid command");
    assert_eq!(claimed.command.id, valid.command.id);
    let stale_row: (String, Option<serde_json::Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(stale.command.id)
            .fetch_one(&pool)
            .await
            .expect("read stale command");
    assert_eq!(stale_row.0, "cancelled");
    assert!(stale_row.1.is_none());
    let stale_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'queue.stale_command_cancelled' AND target_id = $1",
    )
    .bind(stale.command.id)
    .fetch_one(&pool)
    .await
    .expect("count stale audit");
    assert_eq!(stale_audit, 1);

    // Ready task with exhausted attempts is blocked via core rules and claim scans next.
    let exhausted_task = create_task(&service, project, account, "Exhausted task", 20, at(0)).await;
    let exhausted = queue_task(
        &service,
        exhausted_task.id,
        account,
        Some(20),
        serde_json::json!({"exhausted": true}),
        at(3),
    )
    .await;
    sqlx::query("UPDATE tasks SET attempts_used = max_attempts WHERE id = $1")
        .bind(exhausted_task.id)
        .execute(&pool)
        .await
        .expect("exhaust attempts");
    let next_task = create_task(&service, project, account, "Next task", 1, at(0)).await;
    let next_queued = queue_task(
        &service,
        next_task.id,
        account,
        Some(1),
        serde_json::json!({"next": true}),
        at(4),
    )
    .await;
    let worker2 = insert_worker(&pool, "stale-worker-2", at(100)).await;
    let claimed_next = service
        .claim_next(&claim_context(worker2, &[project], run_kinds(), 1, at(100)))
        .await
        .expect("claim after exhausted")
        .expect("next valid command");
    assert_eq!(claimed_next.command.id, next_queued.command.id);
    let exhausted_task_row: (String, Option<String>, i32) = sqlx::query_as(
        "SELECT status, needs_attention_reason, attempts_used FROM tasks WHERE id = $1",
    )
    .bind(exhausted_task.id)
    .fetch_one(&pool)
    .await
    .expect("read exhausted task");
    assert_eq!(exhausted_task_row.0, "blocked");
    assert_eq!(exhausted_task_row.1.as_deref(), Some("max_attempts"));
    assert_eq!(exhausted_task_row.2, 5);
    let exhausted_command: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(exhausted.command.id)
            .fetch_one(&pool)
            .await
            .expect("read exhausted command");
    assert_eq!(exhausted_command, "cancelled");
    let exhausted_runs: i64 = sqlx::query_scalar("SELECT count(*) FROM runs WHERE task_id = $1")
        .bind(exhausted_task.id)
        .fetch_one(&pool)
        .await
        .expect("count exhausted runs");
    assert_eq!(exhausted_runs, 0);
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM budget_reservations
         WHERE task_id=ANY($1) AND phase='run' AND run_id IS NULL AND status='active'",
    )
    .bind([exhausted_task.id, stale.command.task_id.unwrap()].as_slice())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        active, 0,
        "stale and exhausted commands must release their estimates"
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn busy_expired_leases_do_not_stall_a_claim_or_duplicate_recovery() {
    let Some(db) = migrated_test_db_or_skip("busy_lease_recovery").await else {
        return;
    };
    let pool = db.pool();
    let service = QueueService::new(pool.clone());
    let (owner, project) = seed_project(pool, "recover-multiple").await;
    let (other, second) = seed_project(pool, "recover-other").await;
    support::provision_programmers(pool, project, 2).await;
    support::provision_programmers(pool, second, 2).await;
    let shared = insert_worker_with_capacity(pool, "shared-recovery", at(0), 5).await;
    let mut leases = Vec::new();
    for (who, scope) in [(owner, project), (owner, project), (other, second)] {
        let task = create_task(&service, scope, who, "Lost lease", 0, at(0)).await;
        queue_task(&service, task.id, who, None, serde_json::json!({}), at(1)).await;
        let claimed = service
            .claim_next(&claim_context(shared, &[scope], run_kinds(), 1, at(2)))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(claimed.command.task_id, Some(task.id));
        leases.push((task.id, claimed.command.id, claimed.command.run_id.unwrap()));
    }
    let next = create_task(&service, second, other, "Available", 10, at(3)).await;
    let queued = queue_task(&service, next.id, other, None, serde_json::json!({}), at(4)).await;
    let mut editor = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR SHARE")
        .bind(project)
        .fetch_one(editor.as_mut())
        .await
        .unwrap();
    let context = claim_context(shared, &[second], run_kinds(), 1, at(123));
    let claim = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        service.claim_next(&context),
    )
    .await
    .expect("an unrelated pricing edit blocked the worker during its expiry sweep")
    .unwrap()
    .unwrap();
    assert_eq!(claim.command.id, queued.command.id);
    let statuses = async || {
        sqlx::query_as::<_, (String,i32,i32,i64,i64)>(
            "SELECT c.status,t.attempts_used,t.infra_attempts,
                (SELECT count(*) FROM worker_commands WHERE task_id=t.id AND status='queued'),
                (SELECT count(*) FROM audit_events WHERE action='queue.lease_expired' AND target_id=c.id)
             FROM tasks t JOIN worker_commands c ON c.task_id=t.id
             WHERE c.id=ANY($1) ORDER BY array_position($1,c.id)"
        ).bind(leases.iter().map(|l|l.1).collect::<Vec<_>>()).fetch_all(pool).await.unwrap()
    };
    let active = ("running".to_string(), 1, 0, 0, 0);
    let recovered = ("failed".to_string(), 0, 1, 1, 1);
    assert_eq!(
        statuses().await,
        [active.clone(), active.clone(), recovered.clone()]
    );
    editor.commit().await.unwrap();
    let mut editing = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE")
        .bind(leases[0].0)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    sqlx::query("SELECT id FROM runs WHERE id=$1 FOR UPDATE")
        .bind(leases[1].2)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let sweep = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        service.recover_expired(at(124)),
    )
    .await
    .expect("a locked task or run stalled lease recovery")
    .unwrap();
    assert_eq!(sweep.recovered_commands, Vec::<RecoveredCommand>::new());
    assert_eq!(
        statuses().await,
        [active.clone(), active.clone(), recovered.clone()]
    );
    editing.commit().await.unwrap();
    // The audit comes after state changes. Lock contention at this point
    // must roll them all back, including events, refunds and retry commands.
    let mut audit = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_events IN SHARE MODE")
        .execute(audit.as_mut())
        .await
        .unwrap();
    let delayed = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        service.recover_expired(at(124)),
    )
    .await
    .expect("recovery waited on the audit log")
    .expect("busy audit must defer these leases");
    assert_eq!(delayed.recovered_commands, Vec::<RecoveredCommand>::new());
    assert_eq!(
        statuses().await,
        [active.clone(), active.clone(), recovered.clone()]
    );
    audit.commit().await.unwrap();
    // A real storage failure must reach the caller. Only lock contention
    // qualifies for deferral. No event, retry or refund may leak out.
    sqlx::query(
        "ALTER TABLE audit_events ADD CONSTRAINT reject_expiry_audit
           CHECK (action<>'queue.lease_expired') NOT VALID",
    )
    .execute(pool)
    .await
    .unwrap();
    let error = service.recover_expired(at(124)).await.unwrap_err();
    assert!(
        matches!(&error, QueueError::Database(sqlx::Error::Database(db)) if db.code().as_deref()==Some("23514")),
        "unexpected recovery error: {error}"
    );
    assert_eq!(
        statuses().await,
        [active.clone(), active, recovered.clone()]
    );
    sqlx::query("ALTER TABLE audit_events DROP CONSTRAINT reject_expiry_audit")
        .execute(pool)
        .await
        .unwrap();
    support::db::assert_busy_expiry_deferred(
        pool,
        leases[0].1,
        at(124),
        &["SELECT id FROM budget_reservations WHERE run_id IN
            (SELECT r.id FROM runs r JOIN tasks t ON t.id=r.task_id
             WHERE t.project_id=(SELECT project_id FROM worker_commands WHERE id=$1)) FOR UPDATE"],
    )
    .await;
    let (a, b) = tokio::join!(
        service.recover_expired(at(125)),
        service.recover_expired(at(125))
    );
    let mut ids = a.unwrap().recovered_commands;
    ids.extend(b.unwrap().recovered_commands);
    assert_eq!(ids.len(), 2);
    assert_eq!(statuses().await, vec![recovered; 3]);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn expired_archived_run_does_not_block_another_projects_claim() {
    let Some(db) = migrated_test_db_or_skip("archived_lease_recovery").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::with_config(
        pool.clone(),
        QueueConfig {
            lease_ttl: Duration::seconds(60),
            recover_expired_before_claim: true,
            ..QueueConfig::default()
        },
    );
    let worker = insert_worker(&pool, "archived-recovery-worker", at(0)).await;
    let (owner, project) = seed_project(&pool, "archived-recovery").await;
    let task = create_task(&service, project, owner, "Lost lease", 0, at(0)).await;
    queue_task(&service, task.id, owner, None, serde_json::json!({}), at(1)).await;
    let claimed = service
        .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(2)))
        .await
        .unwrap()
        .unwrap();
    sqlx::query("UPDATE projects SET status='archived', archived_at=$2 WHERE id=$1")
        .bind(project)
        .bind(at(3))
        .execute(&pool)
        .await
        .unwrap();

    let (other, active) = seed_project(&pool, "unrelated-active").await;
    let next = create_task(&service, active, other, "Available", 0, at(4)).await;
    let queued = queue_task(&service, next.id, other, None, serde_json::json!({}), at(5)).await;
    let replacement = service
        .claim_next(&claim_context(worker, &[active], run_kinds(), 1, at(63)))
        .await
        .expect("an archived project must not poison global lease recovery")
        .unwrap();
    assert_eq!(replacement.command.id, queued.command.id);
    let row: (String, i32, i32, String, String, i64, i64) = sqlx::query_as(
        "SELECT t.status,t.attempts_used,t.infra_attempts,c.status,r.status,
            (SELECT count(*) FROM worker_commands WHERE task_id=t.id),
            (SELECT count(*) FROM budget_reservations WHERE task_id=t.id AND status='active')
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN runs r ON r.id=c.run_id
         WHERE c.id=$1",
    )
    .bind(claimed.command.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        ("ready".into(), 0, 1, "failed".into(), "failed".into(), 1, 0)
    );
    assert_eq!(
        service
            .recover_expired(at(64))
            .await
            .unwrap()
            .recovered_commands,
        [] as [atrium_server::queue::RecoveredCommand; 0]
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn lease_renewal_ownership_expiry_release_and_restart_recovery() {
    let Some(db) =
        migrated_test_db_or_skip("lease_renewal_ownership_expiry_release_and_restart_recovery")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let config = QueueConfig {
        lease_ttl: Duration::seconds(60),
        recover_expired_before_claim: false,
        ..QueueConfig::default()
    };
    let service = QueueService::with_config(pool.clone(), config);
    let (account, project) = seed_project(&pool, "lease-renewal").await;
    let task = create_task(&service, project, account, "Lease task", 0, at(0)).await;
    let queued = queue_task(
        &service,
        task.id,
        account,
        None,
        serde_json::json!({}),
        at(1),
    )
    .await;
    let worker1 = insert_worker(&pool, "lease-worker-1", at(0)).await;
    let worker2 = insert_worker(&pool, "lease-worker-2", at(0)).await;
    let claimed = service
        .claim_next(&claim_context(worker1, &[project], run_kinds(), 1, at(10)))
        .await
        .expect("claim")
        .expect("command");
    assert_eq!(claimed.lease_expires_at, at(70));
    assert_eq!(claimed.attempt, 1);
    let stored_token_hash: Option<String> =
        sqlx::query_scalar("SELECT lease_token_hash FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(&pool)
            .await
            .expect("read lease token hash");
    let stored_token_hash = stored_token_hash.expect("lease hash stored");
    assert_eq!(stored_token_hash.len(), 64);
    assert_ne!(stored_token_hash, claimed.lease_token);
    assert!(!stored_token_hash.contains(&claimed.lease_token));
    let run = claimed.run.clone().expect("run created");
    assert_eq!(run.status, RunStatus::Starting);
    assert_eq!(run.attempt_number, 1);
    let task_row: (String, i32, i32) =
        sqlx::query_as("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task.id)
            .fetch_one(&pool)
            .await
            .expect("read task after claim");
    assert_eq!(task_row, ("running".to_owned(), 1, 0));

    // Owner renews: sliding expiry from the server clock (now + extend), never additive drift.
    let renewal = service
        .renew_lease(&RenewLeaseRequest {
            command_id: claimed.command.id,
            worker_id: worker1,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            extend_ms: Some(30_000),
            now: at(20),
        })
        .await
        .expect("renew owner");
    assert_eq!(renewal.expires_at, at(50));
    // Non-owner / wrong token / wrong lease are rejected.
    assert!(matches!(
        service
            .renew_lease(&RenewLeaseRequest {
                command_id: claimed.command.id,
                worker_id: worker2,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                extend_ms: None,
                now: at(21),
            })
            .await
            .expect_err("non-owner renew"),
        QueueError::LeaseLost
    ));
    assert!(matches!(
        service
            .renew_lease(&RenewLeaseRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: claimed.lease_id,
                lease_token: "wrong-token".to_owned(),
                extend_ms: None,
                now: at(21),
            })
            .await
            .expect_err("bad token renew"),
        QueueError::LeaseLost
    ));
    assert!(matches!(
        service
            .renew_lease(&RenewLeaseRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: new_id(),
                lease_token: claimed.lease_token.clone(),
                extend_ms: None,
                now: at(21),
            })
            .await
            .expect_err("bad lease renew"),
        QueueError::LeaseLost
    ));
    assert!(matches!(
        service
            .renew_lease(&RenewLeaseRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                extend_ms: Some(999_999_999),
                now: at(21),
            })
            .await
            .expect_err("too large extend"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .renew_lease(&RenewLeaseRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                extend_ms: None,
                now: at(101),
            })
            .await
            .expect_err("expired renew"),
        QueueError::LeaseLost
    ));

    // Owner releases voluntarily: infrastructure lease_lost, no task attempt consumed, new command.
    let release = service
        .release_lease(&ReleaseLeaseRequest {
            command_id: claimed.command.id,
            worker_id: worker1,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            now: at(30),
        })
        .await
        .expect("release lease");
    assert_eq!(release.recovered_commands.len(), 1);
    let recovered = &release.recovered_commands[0];
    assert_eq!(recovered.failure_reason, FailureReason::LeaseLost);
    assert_eq!(recovered.task_status, Some(TaskStatus::Ready));
    assert_eq!(recovered.run_status, Some(RunStatus::Failed));
    let new_command_id = recovered.new_command_id.expect("replacement command");
    assert_ne!(new_command_id, queued.command.id);

    let failed_command: (String, Option<serde_json::Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(&pool)
            .await
            .expect("read released command");
    assert_eq!(failed_command.0, "failed");
    let failure_result = failed_command.1.expect("failure result");
    assert_eq!(failure_result["failure_class"], "infrastructure");
    assert_eq!(failure_result["failure_reason"], "lease_lost");
    let run_row: (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run.id)
            .fetch_one(&pool)
            .await
            .expect("read failed run");
    assert_eq!(
        run_row,
        (
            "failed".to_owned(),
            Some("infrastructure".to_owned()),
            Some("lease_lost".to_owned())
        )
    );
    let task_row: (String, i32, i32) =
        sqlx::query_as("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task.id)
            .fetch_one(&pool)
            .await
            .expect("read task after release");
    assert_eq!(task_row, ("ready".to_owned(), 0, 1));
    let replacement_key: (String, String) =
        sqlx::query_as("SELECT status, idempotency_key FROM worker_commands WHERE id = $1")
            .bind(new_command_id)
            .fetch_one(&pool)
            .await
            .expect("read replacement command");
    assert_eq!(replacement_key.0, "queued");
    assert_eq!(replacement_key.1, format!("run_task:{}:2", task.id));

    // Old lease is stale for events/result/renew after release.
    assert!(matches!(
        service
            .renew_lease(&RenewLeaseRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                extend_ms: None,
                now: at(31),
            })
            .await
            .expect_err("old lease renew"),
        QueueError::LeaseLost
    ));
    assert!(matches!(
        service
            .complete_command_noop(&CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: None,
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::json!({"stale": true})),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: None,
                finished_at: None,
                now: at(31),
            })
            .await
            .expect_err("old lease result"),
        QueueError::LeaseLost
    ));
    assert!(matches!(
        service
            .append_worker_events(&atrium_server::queue::AppendWorkerEventsRequest {
                command_id: claimed.command.id,
                worker_id: worker1,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                events: vec![atrium_server::queue::WorkerEventInput {
                    worker_seq: 1,
                    event_type: "run.log".to_owned(),
                    occurred_at: at(31),
                    payload: serde_json::json!({"line": "stale"}),
                }],
                now: at(31),
            })
            .await
            .expect_err("old lease events"),
        QueueError::LeaseLost
    ));

    // Restart simulation: new worker claims replacement command, creates run attempt 2, succeeds.
    let claimed2 = service
        .claim_next(&claim_context(worker2, &[project], run_kinds(), 1, at(32)))
        .await
        .expect("claim replacement")
        .expect("replacement command");
    assert_eq!(claimed2.command.id, new_command_id);
    assert_eq!(claimed2.attempt, 1);
    let run2 = claimed2.run.clone().expect("run 2");
    assert_eq!(run2.attempt_number, 2);
    assert_eq!(run2.status, RunStatus::Starting);
    let calls = Arc::new(AtomicUsize::new(0));
    let hook = StubHook::new(calls.clone());
    let outcome = service
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed2.command.id,
                worker_id: worker2,
                lease_id: claimed2.lease_id,
                lease_token: claimed2.lease_token.clone(),
                idempotency_key: None,
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::json!({"summary": "restart succeeded"})),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: Some(at(32)),
                finished_at: Some(at(33)),
                now: at(33),
            },
            &hook,
        )
        .await
        .expect("complete replacement");
    assert!(!outcome.replayed);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let run2_after: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run2.id)
        .fetch_one(&pool)
        .await
        .expect("run 2 status");
    assert_eq!(run2_after, "succeeded");
    let task_after: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(task.id)
        .fetch_one(&pool)
        .await
        .expect("task status");
    assert_eq!(task_after, "review");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn live_worker_loses_only_the_unrenewed_command_despite_recent_events() {
    let Some(db) = migrated_test_db_or_skip("live_worker_lost_command").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let worker = insert_worker_with_capacity(&pool, "multi-worker", at(10), 2).await;
    let mut claims = Vec::new();
    for slug in ["lost-lease", "healthy-lease"] {
        let (account, project) = seed_project(&pool, slug).await;
        let task = create_task(&service, project, account, slug, 0, at(0)).await;
        queue_task(
            &service,
            task.id,
            account,
            None,
            serde_json::json!({}),
            at(1),
        )
        .await;
        claims.push(
            service
                .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(10)))
                .await
                .unwrap()
                .expect("claimed"),
        );
    }
    let lost = &claims[0];
    let live = &claims[1];
    let renewal = |index: usize, now| RenewLeaseRequest {
        command_id: claims[index].command.id,
        worker_id: worker,
        lease_id: claims[index].lease_id,
        lease_token: claims[index].lease_token.clone(),
        extend_ms: None,
        now: at(now),
    };
    for i in 0..2 {
        service.renew_lease(&renewal(i, 70)).await.unwrap();
    }
    // Both rows have legacy deadlines. Only the second command keeps renewing.
    sqlx::query("UPDATE worker_commands SET lease_expires_at=$2 WHERE worker_id=$1")
        .bind(worker)
        .bind(at(5410))
        .execute(&pool)
        .await
        .unwrap();
    service.renew_lease(&renewal(1, 130)).await.unwrap();
    service
        .heartbeat_worker(&WorkerHeartbeatUpdate {
            worker_id: worker,
            status: WorkerStatus::Busy,
            version: "0.2.0".into(),
            build_commit: "abc1234".into(),
            capabilities: None,
            now: at(189),
        })
        .await
        .unwrap();
    // An in-flight batch updates updated_at, but cannot renew ownership.
    service
        .append_worker_events(&atrium_server::queue::AppendWorkerEventsRequest {
            command_id: lost.command.id,
            worker_id: worker,
            lease_id: lost.lease_id,
            lease_token: lost.lease_token.clone(),
            events: vec![atrium_server::queue::WorkerEventInput {
                worker_seq: 1,
                event_type: "run.started".into(),
                occurred_at: at(71),
                payload: serde_json::json!({}),
            }],
            now: at(189),
        })
        .await
        .unwrap();
    assert_eq!(
        service
            .recover_expired(at(189))
            .await
            .unwrap()
            .recovered_commands
            .len(),
        0
    );
    // Before the sweeper runs, no proof may revive the old command at the boundary.
    let renewal_at_boundary = service.renew_lease(&renewal(0, 190)).await;
    let event = service
        .append_worker_events(&atrium_server::queue::AppendWorkerEventsRequest {
            command_id: lost.command.id,
            worker_id: worker,
            lease_id: lost.lease_id,
            lease_token: lost.lease_token.clone(),
            events: vec![atrium_server::queue::WorkerEventInput {
                worker_seq: 2,
                event_type: "run.started".into(),
                occurred_at: at(71),
                payload: serde_json::json!({}),
            }],
            now: at(190),
        })
        .await;
    let result = service
        .complete_command_noop(&CompleteCommandRequest {
            command_id: lost.command.id,
            worker_id: worker,
            lease_id: lost.lease_id,
            lease_token: lost.lease_token.clone(),
            idempotency_key: None,
            status: CommandCompletionStatus::Succeeded,
            result: Some(serde_json::json!({"stale": true})),
            error: None,
            usage: None,
            artifacts: Vec::new(),
            started_at: None,
            finished_at: None,
            now: at(190),
        })
        .await;
    assert!(matches!(event, Err(QueueError::LeaseLost)));
    assert!(matches!(result, Err(QueueError::LeaseLost)));
    assert!(matches!(renewal_at_boundary, Err(QueueError::LeaseLost)));
    let report = service.recover_expired(at(190)).await.unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    let recovered = &report.recovered_commands[0];
    assert_eq!(recovered.command_id, lost.command.id);
    assert_eq!(recovered.failure_reason, FailureReason::LeaseLost);
    let replacement = recovered.new_command_id.expect("replacement");
    let row: (String, i32, i32, String, String, String) = sqlx::query_as(
        "SELECT t.status, t.attempts_used, t.infra_attempts, r.failure_class, r.failure_reason, c.status \
         FROM tasks t JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.task_id=t.id \
         WHERE t.id=$1 AND c.id=$2",
    ).bind(lost.command.task_id).bind(replacement).fetch_one(&pool).await.unwrap();
    assert_eq!(
        row,
        (
            "ready".into(),
            0,
            1,
            "infrastructure".into(),
            "lease_lost".into(),
            "queued".into()
        )
    );
    assert!(matches!(
        service.renew_lease(&renewal(0, 191)).await,
        Err(QueueError::LeaseLost)
    ));
    assert_eq!(
        service
            .renew_lease(&renewal(1, 191))
            .await
            .unwrap()
            .expires_at,
        at(311)
    );
    let active: (String, i32, i32, String, String) = sqlx::query_as(
        "SELECT t.status, t.attempts_used, t.infra_attempts, c.status, w.status \
         FROM tasks t JOIN worker_commands c ON c.task_id=t.id JOIN workers w ON w.id=c.worker_id \
         WHERE c.id=$1",
    )
    .bind(live.command.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        active,
        ("running".into(), 1, 0, "running".into(), "busy".into())
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn long_extension_is_capped_and_legacy_deadline_recovers_on_stale_worker() {
    let Some(db) = migrated_test_db_or_skip("legacy_lease").await else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "legacy-lease").await;
    let task = create_task(&service, project, account, "Legacy lease", 0, at(0)).await;
    queue_task(
        &service,
        task.id,
        account,
        None,
        serde_json::json!({}),
        at(1),
    )
    .await;
    let worker = insert_worker(&pool, "legacy-worker", at(10)).await;
    let claim = service
        .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(10)))
        .await
        .unwrap()
        .expect("claimed");
    for now in [70, 130, 190, 250] {
        let renewal = service
            .renew_lease(&RenewLeaseRequest {
                command_id: claim.command.id,
                worker_id: worker,
                lease_id: claim.lease_id,
                lease_token: claim.lease_token.clone(),
                extend_ms: Some(3_600_000),
                now: at(now),
            })
            .await
            .unwrap();
        assert_eq!(renewal.expires_at, at(now + 120));
    }
    // Simulate the persisted lease left behind by a pre-sliding-renewal worker.
    sqlx::query("UPDATE worker_commands SET lease_expires_at=$2 WHERE id=$1")
        .bind(claim.command.id)
        .bind(at(5410))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        service
            .recover_expired(at(310))
            .await
            .unwrap()
            .recovered_commands,
        Vec::<atrium_server::queue::RecoveredCommand>::new()
    );
    // The stale heartbeat alone must not invalidate a recently renewed lease.
    let report = service.recover_expired(at(370)).await.unwrap();
    assert_eq!(report.recovered_commands.len(), 1);
    let lost = &report.recovered_commands[0];
    assert_eq!(lost.failure_reason, FailureReason::LeaseLost);
    let replacement = lost.new_command_id.expect("replacement");
    let persisted: (String, i32, i32, String, String, String) = sqlx::query_as(
        "SELECT t.status, t.attempts_used, t.infra_attempts, r.failure_class, r.failure_reason, c.status \
         FROM tasks t JOIN runs r ON r.task_id=t.id JOIN worker_commands c ON c.task_id=t.id \
         WHERE t.id=$1 AND c.id=$2",
    ).bind(task.id).bind(replacement).fetch_one(&pool).await.unwrap();
    assert_eq!(
        persisted,
        (
            "ready".into(),
            0,
            1,
            "infrastructure".into(),
            "lease_lost".into(),
            "queued".into()
        )
    );
    assert_eq!(
        service
            .recover_expired(at(371))
            .await
            .unwrap()
            .recovered_commands,
        Vec::<atrium_server::queue::RecoveredCommand>::new()
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn recover_expired_is_idempotent_concurrent_and_bounded_by_infra_budget() {
    let Some(db) = migrated_test_db_or_skip(
        "recover_expired_is_idempotent_concurrent_and_bounded_by_infra_budget",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::with_config(
        pool.clone(),
        QueueConfig {
            lease_ttl: Duration::seconds(60),
            recover_expired_before_claim: false,
            ..QueueConfig::default()
        },
    );
    let (account, project) = seed_project(&pool, "recover-expired").await;
    let task = create_task(&service, project, account, "Recover task", 0, at(0)).await;
    queue_task(
        &service,
        task.id,
        account,
        None,
        serde_json::json!({"prompt": "retry me"}),
        at(1),
    )
    .await;
    let worker = insert_worker(&pool, "recover-worker", at(0)).await;
    let claimed = service
        .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(10)))
        .await
        .expect("claim")
        .expect("command");
    let run = claimed.run.clone().expect("run");

    // Not yet expired.
    let early = service
        .recover_expired(at(69))
        .await
        .expect("early recover");
    assert_eq!(
        early.recovered_commands,
        Vec::<atrium_server::queue::RecoveredCommand>::new()
    );

    let report = service
        .recover_expired(at(70))
        .await
        .expect("recover expired");
    assert_eq!(report.recovered_commands.len(), 1);
    let recovered = &report.recovered_commands[0];
    assert_eq!(recovered.command_id, claimed.command.id);
    assert_eq!(recovered.failure_reason, FailureReason::LeaseExpired);
    assert_eq!(recovered.run_status, Some(RunStatus::Failed));
    assert_eq!(recovered.task_status, Some(TaskStatus::Ready));
    let replacement = recovered.new_command_id.expect("replacement command");

    let command_row: (String, Option<serde_json::Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(&pool)
            .await
            .expect("read expired command");
    assert_eq!(command_row.0, "failed");
    let result = command_row.1.expect("failure result");
    assert_eq!(result["failure_class"], "infrastructure");
    assert_eq!(result["failure_reason"], "lease_expired");
    let run_row: (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run.id)
            .fetch_one(&pool)
            .await
            .expect("read failed run");
    assert_eq!(
        run_row,
        (
            "failed".to_owned(),
            Some("infrastructure".to_owned()),
            Some("lease_expired".to_owned())
        )
    );
    let task_row: (String, i32, i32) =
        sqlx::query_as("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task.id)
            .fetch_one(&pool)
            .await
            .expect("read recovered task");
    assert_eq!(task_row, ("ready".to_owned(), 0, 1));
    let replacement_row: (String, String) =
        sqlx::query_as("SELECT status, idempotency_key FROM worker_commands WHERE id = $1")
            .bind(replacement)
            .fetch_one(&pool)
            .await
            .expect("replacement row");
    assert_eq!(replacement_row.0, "queued");
    assert_eq!(replacement_row.1, format!("run_task:{}:2", task.id));

    // Repeated sweep is idempotent.
    let repeated = service
        .recover_expired(at(70))
        .await
        .expect("repeat recover");
    assert_eq!(
        repeated.recovered_commands,
        Vec::<atrium_server::queue::RecoveredCommand>::new()
    );

    // Old lease events/result rejected after expiry.
    assert!(matches!(
        service
            .complete_command_noop(&CompleteCommandRequest {
                command_id: claimed.command.id,
                worker_id: worker,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                idempotency_key: None,
                status: CommandCompletionStatus::Failed,
                result: None,
                error: Some(serde_json::json!({"code": "timeout"})),
                usage: None,
                artifacts: Vec::new(),
                started_at: None,
                finished_at: None,
                now: at(71),
            })
            .await
            .expect_err("stale result after expiry"),
        QueueError::LeaseLost
    ));

    // Concurrent sweeps never duplicate transitions/events for a second expired command.
    let task2 = create_task(&service, project, account, "Concurrent recover", 0, at(0)).await;
    queue_task(
        &service,
        task2.id,
        account,
        None,
        serde_json::json!({}),
        at(1),
    )
    .await;
    let worker2 = insert_worker(&pool, "recover-worker-2", at(0)).await;
    let claimed2 = service
        .claim_next(&claim_context(worker2, &[project], run_kinds(), 1, at(10)))
        .await
        .expect("claim 2")
        .expect("command 2");
    let run2 = claimed2.run.clone().expect("run 2");
    let service_a = service.clone();
    let service_b = service.clone();
    let (report_a, report_b) = tokio::join!(
        service_a.recover_expired(at(71)),
        service_b.recover_expired(at(71))
    );
    let report_a = report_a.expect("sweep a");
    let report_b = report_b.expect("sweep b");
    let recovered_for_command: Vec<&atrium_server::queue::RecoveredCommand> = report_a
        .recovered_commands
        .iter()
        .chain(report_b.recovered_commands.iter())
        .filter(|item| item.command_id == claimed2.command.id)
        .collect();
    assert_eq!(recovered_for_command.len(), 1);
    let run_status_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'run.status_changed' AND run_id = $1 AND payload->>'to_status' = 'failed'",
    )
    .bind(run2.id)
    .fetch_one(&pool)
    .await
    .expect("count run failed events");
    assert_eq!(run_status_events, 1);
    let task_status_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.status_changed' AND task_id = $1 AND payload->>'to_status' = 'ready' AND payload->>'from_status' = 'running'",
    )
    .bind(task2.id)
    .fetch_one(&pool)
    .await
    .expect("count task requeue events");
    assert_eq!(task_status_events, 1);
    let lease_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'queue.lease_expired' AND target_id = $1",
    )
    .bind(claimed2.command.id)
    .fetch_one(&pool)
    .await
    .expect("count lease audit");
    assert_eq!(lease_audit, 1);
    let active_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND status IN ('queued','claimed','running')",
    )
    .bind(task2.id)
    .fetch_one(&pool)
    .await
    .expect("count active commands");
    assert_eq!(active_commands, 1);

    // Infrastructure budget exhaustion blocks without consuming a task attempt.
    let task3 = create_task(&service, project, account, "Infra budget task", 0, at(0)).await;
    sqlx::query("UPDATE tasks SET max_infra_attempts = 1 WHERE id = $1")
        .bind(task3.id)
        .execute(&pool)
        .await
        .expect("set infra budget");
    queue_task(
        &service,
        task3.id,
        account,
        None,
        serde_json::json!({}),
        at(1),
    )
    .await;
    let worker3 = insert_worker(&pool, "recover-worker-3", at(0)).await;
    let claimed3 = service
        .claim_next(&claim_context(worker3, &[project], run_kinds(), 1, at(80)))
        .await
        .expect("claim 3")
        .expect("command 3");
    let report3 = service.recover_expired(at(141)).await.expect("recover 3");
    let recovered3 = report3
        .recovered_commands
        .iter()
        .find(|item| item.command_id == claimed3.command.id)
        .expect("recovered 3");
    assert_eq!(recovered3.task_status, Some(TaskStatus::Blocked));
    assert!(recovered3.new_command_id.is_none());
    let task3_state: (String, i32, i32, Option<String>) = sqlx::query_as(
        "SELECT status, attempts_used, infra_attempts, needs_attention_reason FROM tasks WHERE id = $1",
    )
    .bind(task3.id)
    .fetch_one(&pool)
    .await
    .expect("task 3 row");
    assert_eq!(task3_state.0, "blocked");
    assert_eq!(task3_state.1, 0);
    assert_eq!(task3_state.2, 1);
    assert_eq!(task3_state.3.as_deref(), Some("infrastructure_exhausted"));
    let task3_commands: Vec<(String, String)> = sqlx::query_as(
        "SELECT id::text, status FROM worker_commands WHERE task_id = $1 ORDER BY created_at",
    )
    .bind(task3.id)
    .fetch_all(&pool)
    .await
    .expect("task 3 commands");
    assert_eq!(task3_commands.len(), 1);
    assert_eq!(task3_commands[0].1, "failed");

    // Stale workers are marked offline without duplicate events across sweeps.
    let stale_worker = insert_worker(&pool, "stale-offline-worker", at(0)).await;
    let offline_report = service
        .recover_expired(at(1_000))
        .await
        .expect("offline sweep");
    assert!(
        offline_report
            .workers_marked_offline
            .contains(&stale_worker)
    );
    let offline_report_again = service
        .recover_expired(at(1_000))
        .await
        .expect("repeat offline");
    assert!(
        !offline_report_again
            .workers_marked_offline
            .contains(&stale_worker)
    );
    let status: String = sqlx::query_scalar("SELECT status FROM workers WHERE id = $1")
        .bind(stale_worker)
        .fetch_one(&pool)
        .await
        .expect("worker status");
    assert_eq!(status, "offline");
    let worker_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'worker.status_changed' AND worker_id = $1",
    )
    .bind(stale_worker)
    .fetch_one(&pool)
    .await
    .expect("worker offline events");
    assert_eq!(worker_events, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn heartbeat_worker_updates_presence_capabilities_and_rejects_revoked() {
    let Some(db) = migrated_test_db_or_skip(
        "heartbeat_worker_updates_presence_capabilities_and_rejects_revoked",
    )
    .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (_, project) = seed_project(&pool, "heartbeat").await;
    let worker = insert_worker(&pool, "heartbeat-worker", at(0)).await;
    let updated = service
        .heartbeat_worker(&WorkerHeartbeatUpdate {
            worker_id: worker,
            status: WorkerStatus::Busy,
            version: "0.2.0".to_owned(),
            build_commit: "abc1234".to_owned(),
            capabilities: Some(serde_json::json!({
                "command_kinds": ["opencode"],
                "secret": "TEST_HeartbeatSecret"
            })),
            now: at(5),
        })
        .await
        .expect("heartbeat");
    assert_eq!(updated.status, WorkerStatus::Busy);
    assert_eq!(updated.version, "0.2.0");
    assert_eq!(updated.build_commit, "abc1234");
    assert_eq!(updated.last_heartbeat_at, Some(at(5)));
    assert_eq!(updated.capabilities["secret"], "[REDACTED]");
    let serialized = serde_json::to_string(&updated.capabilities).expect("serialize capabilities");
    assert!(!serialized.contains("TEST_HeartbeatSecret"));
    assert!(matches!(
        service
            .heartbeat_worker(&WorkerHeartbeatUpdate {
                worker_id: worker,
                status: WorkerStatus::Offline,
                version: String::new(),
                build_commit: String::new(),
                capabilities: None,
                now: at(6),
            })
            .await
            .expect_err("offline heartbeat rejected"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .heartbeat_worker(&WorkerHeartbeatUpdate {
                worker_id: new_id(),
                status: WorkerStatus::Idle,
                version: String::new(),
                build_commit: String::new(),
                capabilities: None,
                now: at(6),
            })
            .await
            .expect_err("unknown worker"),
        QueueError::NotFound(_)
    ));
    // Mark stale offline and verify revoked worker rejects heartbeat.
    let stale = insert_worker(&pool, "heartbeat-stale", at(0)).await;
    let mut heartbeat = pool.begin().await.unwrap();
    sqlx::query("UPDATE workers SET last_heartbeat_at=$2 WHERE id=$1")
        .bind(worker)
        .bind(at(599))
        .execute(heartbeat.as_mut())
        .await
        .unwrap();
    let sweep = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        service.recover_expired(at(600)),
    )
    .await
    .expect("a heartbeat in flight must not stall unrelated worker claims")
    .unwrap();
    assert_eq!(sweep.workers_marked_offline, [stale]);
    heartbeat.commit().await.unwrap();
    assert_eq!(
        service
            .mark_stale_workers_offline(at(601), at(301))
            .await
            .unwrap(),
        Vec::<Uuid>::new()
    );
    let stale_audits: Vec<Uuid> =
        sqlx::query_scalar("SELECT target_id FROM audit_events WHERE action='worker.offline'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(stale_audits, [stale]);
    sqlx::query("UPDATE workers SET revoked_at = $1 WHERE id = $2")
        .bind(at(7))
        .bind(worker)
        .execute(&pool)
        .await
        .expect("revoke worker");
    assert!(matches!(
        service
            .heartbeat_worker(&WorkerHeartbeatUpdate {
                worker_id: worker,
                status: WorkerStatus::Idle,
                version: String::new(),
                build_commit: String::new(),
                capabilities: None,
                now: at(8),
            })
            .await
            .expect_err("revoked heartbeat"),
        QueueError::WorkerRevoked
    ));

    // Loop state transitions are revision-guarded, audited and eventful.
    let loop_initial = service
        .get_project_loop(project)
        .await
        .expect("get loop")
        .expect("loop seeded");
    assert_eq!(loop_initial.state, ProjectLoopState::Active);
    assert_eq!(loop_initial.revision, 1);
    let paused = service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project,
            state: ProjectLoopState::Paused,
            expected_revision: Some(1),
            actor_account_id: None,
            now: at(9),
        })
        .await
        .expect("pause loop");
    assert_eq!(paused.state, ProjectLoopState::Paused);
    assert_eq!(paused.revision, 2);
    assert!(matches!(
        service
            .set_project_loop_state(&SetProjectLoopStateRequest {
                project_id: project,
                state: ProjectLoopState::Draining,
                expected_revision: Some(1),
                actor_account_id: None,
                now: at(10),
            })
            .await
            .expect_err("stale loop revision"),
        QueueError::RevisionConflict { current: 2 }
    ));
    let loop_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'loop.updated' AND project_id = $1",
    )
    .bind(project)
    .fetch_one(&pool)
    .await
    .expect("loop events");
    assert_eq!(loop_events, 1);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn claim_lease_and_event_query_types_compile_against_core() {
    // Small integration sanity check for core enum alignment and Noop hook default.
    let _ = NoopCompletionHook;
    let Some(db) =
        migrated_test_db_or_skip("claim_lease_and_event_query_types_compile_against_core").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let service = QueueService::new(pool.clone());
    let (account, project) = seed_project(&pool, "alignment").await;
    let task = create_task(&service, project, account, "Alignment task", 0, at(0)).await;
    let queued = queue_task(
        &service,
        task.id,
        account,
        None,
        serde_json::json!({}),
        at(1),
    )
    .await;
    let worker = insert_worker(&pool, "alignment-worker", at(100)).await;
    let claimed = service
        .claim_next(&claim_context(worker, &[project], run_kinds(), 1, at(100)))
        .await
        .expect("claim")
        .expect("command");
    let events = service
        .fetch_events(&EventQuery {
            task_id: Some(task.id),
            ..EventQuery::default()
        })
        .await
        .expect("fetch events");
    let types: Vec<&str> = events
        .iter()
        .map(|event| event.event_type.as_str())
        .collect();
    assert!(types.contains(&"task.created"));
    assert!(types.contains(&"task.status_changed"));
    assert!(types.contains(&"run.created"));
    let seqs: Vec<u64> = events.iter().map(|event| event.seq).collect();
    let mut sorted = seqs.clone();
    sorted.sort_unstable();
    assert_eq!(seqs, sorted);
    let max_seq = service
        .latest_event_seq(Some(project), None, None)
        .await
        .expect("latest seq")
        .expect("seq exists");
    assert_eq!(max_seq, *seqs.last().unwrap());
    let after = service
        .fetch_events(&EventQuery {
            project_id: Some(project),
            after_seq: Some(seqs[seqs.len() - 2]),
            ..EventQuery::default()
        })
        .await
        .expect("fetch after seq");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].seq, max_seq);
    assert_eq!(claimed.command.id, queued.command.id);

    db.cleanup().await.expect("cleanup");
}

// Keep imports of Json/Row exercised by sqlx type inference in this test binary.
#[allow(dead_code)]
fn _sqlx_type_anchor(_value: Json<serde_json::Value>) {}
#[allow(dead_code)]
fn _row_anchor(row: &sqlx::postgres::PgRow) -> Option<Uuid> {
    row.try_get("id").ok()
}
