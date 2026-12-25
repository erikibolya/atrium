//! P2-01 real-PostgreSQL worker event ingestion and idempotent command completion tests:
//! sequence/dedupe/ordering, redaction/size bounds, lease-loss rejection, transactional completion
//! hooks, duplicate result replay, conflict handling and rollback safety.

#![allow(clippy::too_many_lines)]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use atrium_core::{RunStateMachine, RunStatus, TaskKind, TaskStatus};
use atrium_server::queue::{
    AppendWorkerEventsRequest, CancelTaskRequest, ClaimContext, CommandCompletionHook,
    CommandCompletionStatus, CommandKind, CompleteCommandRequest, CompletionContext,
    CompletionHookFuture, CreateTaskInput, EventQuery, MAX_EVENT_BATCH_SIZE, MAX_PAYLOAD_BYTES,
    MAX_RESULT_BYTES, QueueActor, QueueConfig, QueueError, QueueService, QueueTaskRequest,
    RunTransitionInput, TaskTransitionInput, WorkerEventInput, append_event_in_tx, lock_run_in_tx,
    lock_task_in_tx, transition_run_in_tx, transition_task_in_tx,
};
use sqlx::{PgPool, Postgres, Transaction};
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
        "INSERT INTO accounts (id, email, display_name) VALUES ($1, $2, 'Event Test User')",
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
         VALUES ($1, $2, 'Event Test Worker', 'idle', $3)",
    )
    .bind(worker)
    .bind(key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    worker
}

async fn create_ready_task(
    service: &QueueService,
    project: Uuid,
    account: Uuid,
    title: &str,
    now: OffsetDateTime,
) -> (Uuid, Uuid) {
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: title.to_owned(),
            description: None,
            kind: TaskKind::Implementation,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(serde_json::json!({"prompt": "work"})),
            priority: None,
            actor: QueueActor::User(account),
            now,
        })
        .await
        .expect("queue task");
    (task.id, queued.command.id)
}

fn kinds() -> Vec<CommandKind> {
    vec![CommandKind::RunTask, CommandKind::MergeRun]
}

fn ctx(worker: Uuid, project: Uuid, now: OffsetDateTime) -> ClaimContext {
    ClaimContext {
        worker_id: worker,
        allowed_project_ids: vec![project],
        supported_kinds: kinds(),
        available_slots: 1,
        now,
    }
}

struct Hook {
    calls: Arc<AtomicUsize>,
    fail: bool,
}

impl Hook {
    fn new(calls: Arc<AtomicUsize>) -> Self {
        Self { calls, fail: false }
    }

    fn failing(calls: Arc<AtomicUsize>) -> Self {
        Self { calls, fail: true }
    }
}

impl CommandCompletionHook for Hook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                return Err(QueueError::Conflict("hook failure TEST_HookSecret"));
            }
            if let Some(run_id) = context.run_id {
                let run = lock_run_in_tx(tx, run_id)
                    .await?
                    .ok_or(QueueError::Conflict("run missing"))?;
                if run.status == RunStatus::Starting {
                    transition_run_in_tx(
                        tx,
                        &RunTransitionInput {
                            run_id,
                            expected_status: Some(RunStatus::Starting),
                            expected_revision: Some(run.revision),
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
                let run = lock_run_in_tx(tx, run_id)
                    .await?
                    .ok_or(QueueError::Conflict("run missing"))?;
                if run.status == RunStatus::Running
                    && RunStateMachine::can_transition(run.status, RunStatus::Succeeded)
                {
                    transition_run_in_tx(
                        tx,
                        &RunTransitionInput {
                            run_id,
                            expected_status: Some(RunStatus::Running),
                            expected_revision: Some(run.revision),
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
            let task = lock_task_in_tx(tx, context.task_id)
                .await?
                .ok_or(QueueError::Conflict("task missing"))?;
            if task.status == TaskStatus::Running {
                transition_task_in_tx(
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
            let event = atrium_server::queue::NewEvent::new(
                "run.event",
                Some(context.project_id),
                QueueActor::Worker(context.worker_id.unwrap()),
                serde_json::json!({
                    "run_id": context.run_id,
                    "event_type": "run.finished",
                    "summary": "hook completed",
                }),
                context.recorded_at,
            )
            .with_links(Some(context.task_id), context.run_id, context.worker_id);
            append_event_in_tx(tx, &event).await?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn worker_events_ingest_dedupe_order_bound_redact_and_reject_lost_lease() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_events_ingest_dedupe_order_bound_redact_and_reject_lost_lease",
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
    let (account, project) = seed_project(&pool, "worker-events").await;
    let (task_id, _) = create_ready_task(&service, project, account, "Event task", at(0)).await;
    let worker1 = insert_worker(&pool, "events-worker-1", at(0)).await;
    let claimed = service
        .claim_next(&ctx(worker1, project, at(1)))
        .await
        .expect("claim")
        .expect("command");
    let run1 = claimed.run.clone().expect("run");
    let request = AppendWorkerEventsRequest {
        command_id: claimed.command.id,
        worker_id: worker1,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        events: vec![
            WorkerEventInput {
                worker_seq: 1,
                event_type: "run.started".to_owned(),
                occurred_at: at(2),
                payload: serde_json::json!({
                    "phase": "start",
                    "password": "TEST_EventSecretPassword",
                    "note": "Authorization: Bearer TEST_EventBearerValue"
                }),
            },
            WorkerEventInput {
                worker_seq: 2,
                event_type: "run.log".to_owned(),
                occurred_at: at(3),
                payload: serde_json::json!({
                    "line": "hello world",
                    "api_key": "TEST_EventApiKey",
                    "token": "atr_agt_TEST_EventTokenValue"
                }),
            },
        ],
        now: at(4),
    };
    let ack = service
        .append_worker_events(&request)
        .await
        .expect("append events");
    assert_eq!(ack.accepted_up_to, 2);
    assert_eq!(ack.appended, 2);
    let run_events = service
        .fetch_events(&EventQuery {
            run_id: Some(run1.id),
            ..EventQuery::default()
        })
        .await
        .expect("fetch run events");
    assert!(run_events.len() >= 3, "run.created + 2 worker events");
    let seqs: Vec<u64> = run_events.iter().map(|event| event.seq).collect();
    assert!(seqs.windows(2).all(|pair| pair[0] < pair[1]));
    let started = run_events
        .iter()
        .find(|event| event.event_type == "run.started")
        .expect("run.started event");
    let log = run_events
        .iter()
        .find(|event| event.event_type == "run.log")
        .expect("run.log event");
    assert!(started.seq < log.seq);
    assert_eq!(started.project_id, Some(project));
    assert_eq!(started.task_id, Some(task_id));
    assert_eq!(started.run_id, Some(run1.id));
    assert_eq!(started.worker_id, Some(worker1));
    assert_eq!(started.command_id, Some(claimed.command.id));
    assert_eq!(started.worker_seq, Some(1));
    assert_eq!(started.actor_type, "worker");
    assert_eq!(started.payload["password"], "[REDACTED]");
    assert_eq!(log.payload["api_key"], "[REDACTED]");
    assert_eq!(log.payload["token"], "[REDACTED]");
    assert_eq!(log.payload["line"], "hello world");
    let serialized = run_events
        .iter()
        .map(|event| format!("{} {}", event.event_type, event.payload))
        .collect::<Vec<_>>()
        .join("\n");
    for secret in [
        "TEST_EventSecretPassword",
        "TEST_EventBearerValue",
        "TEST_EventApiKey",
        "atr_agt_TEST_EventTokenValue",
    ] {
        assert!(!serialized.contains(secret), "event leaked {secret}");
    }
    let event_count: i64 = sqlx::query_scalar("SELECT count(*) FROM events WHERE run_id = $1")
        .bind(run1.id)
        .fetch_one(&pool)
        .await
        .expect("count events");

    // Identical replay is idempotent and does not insert duplicates.
    let replay = service
        .append_worker_events(&request)
        .await
        .expect("replay events");
    assert_eq!(replay.accepted_up_to, 2);
    assert_eq!(replay.appended, 0);
    let event_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE run_id = $1")
            .bind(run1.id)
            .fetch_one(&pool)
            .await
            .expect("count events again");
    assert_eq!(event_count_after, event_count);

    // Conflicting reused worker sequence returns typed conflict.
    let mut conflicting = request.clone();
    conflicting.events[0].payload = serde_json::json!({"phase": "changed"});
    assert!(matches!(
        service
            .append_worker_events(&conflicting)
            .await
            .expect_err("conflicting duplicate seq"),
        QueueError::IdempotencyConflict(_)
    ));

    // Gaps, invalid sequences, empty/oversized batches and payload caps.
    let mut gap = request.clone();
    gap.events = vec![WorkerEventInput {
        worker_seq: 4,
        event_type: "run.progress".to_owned(),
        occurred_at: at(5),
        payload: serde_json::json!({"percent": 50}),
    }];
    assert!(matches!(
        service
            .append_worker_events(&gap)
            .await
            .expect_err("sequence gap"),
        QueueError::Validation(_)
    ));
    let mut non_increasing = request.clone();
    non_increasing.events = vec![
        WorkerEventInput {
            worker_seq: 3,
            event_type: "run.progress".to_owned(),
            occurred_at: at(5),
            payload: serde_json::json!({}),
        },
        WorkerEventInput {
            worker_seq: 3,
            event_type: "run.progress".to_owned(),
            occurred_at: at(5),
            payload: serde_json::json!({}),
        },
    ];
    assert!(matches!(
        service
            .append_worker_events(&non_increasing)
            .await
            .expect_err("non increasing batch"),
        QueueError::Validation(_)
    ));
    let mut zero_seq = request.clone();
    zero_seq.events[0].worker_seq = 0;
    assert!(matches!(
        service
            .append_worker_events(&zero_seq)
            .await
            .expect_err("zero sequence"),
        QueueError::Validation(_)
    ));
    let mut empty = request.clone();
    empty.events.clear();
    assert!(matches!(
        service
            .append_worker_events(&empty)
            .await
            .expect_err("empty batch"),
        QueueError::Validation(_)
    ));
    let mut too_many = request.clone();
    too_many.events = (1..=u64::try_from(MAX_EVENT_BATCH_SIZE + 1).unwrap())
        .map(|seq| WorkerEventInput {
            worker_seq: seq,
            event_type: "run.progress".to_owned(),
            occurred_at: at(5),
            payload: serde_json::json!({}),
        })
        .collect();
    assert!(matches!(
        service
            .append_worker_events(&too_many)
            .await
            .expect_err("too many events"),
        QueueError::Validation(_)
    ));
    let mut oversized = request.clone();
    oversized.events = vec![WorkerEventInput {
        worker_seq: 3,
        event_type: "run.log".to_owned(),
        occurred_at: at(5),
        payload: serde_json::json!({"blob": "x".repeat(MAX_PAYLOAD_BYTES + 10)}),
    }];
    assert!(matches!(
        service
            .append_worker_events(&oversized)
            .await
            .expect_err("oversized payload"),
        QueueError::PayloadTooLarge { max_bytes } if max_bytes == MAX_PAYLOAD_BYTES
    ));

    // New sequence continues cleanly; replaying an earlier prefix is ignored.
    let progress = AppendWorkerEventsRequest {
        events: vec![WorkerEventInput {
            worker_seq: 3,
            event_type: "run.progress".to_owned(),
            occurred_at: at(6),
            payload: serde_json::json!({"percent": 50}),
        }],
        now: at(6),
        ..request.clone()
    };
    let ack3 = service
        .append_worker_events(&progress)
        .await
        .expect("append seq 3");
    assert_eq!(ack3.accepted_up_to, 3);
    assert_eq!(ack3.appended, 1);
    let old_prefix = service
        .append_worker_events(&request)
        .await
        .expect("old prefix replay");
    assert_eq!(old_prefix.accepted_up_to, 3);
    assert_eq!(old_prefix.appended, 0);

    // Ownership and expiry checks.
    let mut wrong_worker = request.clone();
    wrong_worker.worker_id = insert_worker(&pool, "events-worker-wrong", at(0)).await;
    assert!(matches!(
        service
            .append_worker_events(&wrong_worker)
            .await
            .expect_err("wrong worker"),
        QueueError::LeaseLost
    ));
    let mut wrong_token = request.clone();
    wrong_token.lease_token = "wrong".to_owned();
    assert!(matches!(
        service
            .append_worker_events(&wrong_token)
            .await
            .expect_err("wrong token"),
        QueueError::LeaseLost
    ));
    let mut wrong_lease = request.clone();
    wrong_lease.lease_id = new_id();
    assert!(matches!(
        service
            .append_worker_events(&wrong_lease)
            .await
            .expect_err("wrong lease"),
        QueueError::LeaseLost
    ));
    let mut expired = request.clone();
    expired.events = vec![WorkerEventInput {
        worker_seq: 4,
        event_type: "run.progress".to_owned(),
        occurred_at: at(100),
        payload: serde_json::json!({}),
    }];
    expired.now = at(100);
    assert!(matches!(
        service
            .append_worker_events(&expired)
            .await
            .expect_err("expired lease"),
        QueueError::LeaseLost
    ));
    // Recover expired lease, then old lease can never append.
    let recovered = service.recover_expired(at(100)).await.expect("recover");
    assert_eq!(recovered.recovered_commands.len(), 1);
    assert!(matches!(
        service
            .append_worker_events(&expired)
            .await
            .expect_err("lost lease"),
        QueueError::LeaseLost
    ));
    // Replacement command/run accepts fresh sequences, leaving old run events intact.
    let worker2 = insert_worker(&pool, "events-worker-2", at(100)).await;
    let claimed2 = service
        .claim_next(&ctx(worker2, project, at(101)))
        .await
        .expect("claim replacement")
        .expect("replacement command");
    let run2 = claimed2.run.clone().expect("run 2");
    assert_eq!(run2.attempt_number, 2);
    let new_event_ack = service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id: claimed2.command.id,
            worker_id: worker2,
            lease_id: claimed2.lease_id,
            lease_token: claimed2.lease_token.clone(),
            events: vec![WorkerEventInput {
                worker_seq: 1,
                event_type: "run.started".to_owned(),
                occurred_at: at(102),
                payload: serde_json::json!({"phase": "restart"}),
            }],
            now: at(102),
        })
        .await
        .expect("new command event");
    assert_eq!(new_event_ack.accepted_up_to, 1);
    assert_eq!(new_event_ack.appended, 1);

    // Fetch/replay filters and validation.
    let all_project_events = service
        .fetch_events(&EventQuery {
            project_id: Some(project),
            ..EventQuery::default()
        })
        .await
        .expect("project events");
    assert!(
        all_project_events
            .windows(2)
            .all(|pair| pair[0].seq < pair[1].seq)
    );
    let after_seq = all_project_events[all_project_events.len() - 2].seq;
    let replay_after = service
        .fetch_events(&EventQuery {
            project_id: Some(project),
            after_seq: Some(after_seq),
            ..EventQuery::default()
        })
        .await
        .expect("events after seq");
    assert_eq!(replay_after.len(), 1);
    assert_eq!(replay_after[0].seq, all_project_events.last().unwrap().seq);
    let filtered_type = service
        .fetch_events(&EventQuery {
            run_id: Some(run1.id),
            event_type: Some("run.log".to_owned()),
            ..EventQuery::default()
        })
        .await
        .expect("filter by type");
    assert_eq!(filtered_type.len(), 1);
    assert_eq!(filtered_type[0].event_type, "run.log");
    let filtered_worker = service
        .fetch_events(&EventQuery {
            worker_id: Some(worker1),
            ..EventQuery::default()
        })
        .await
        .expect("filter by worker");
    assert_ne!(filtered_worker.len(), 0);
    assert!(
        filtered_worker
            .iter()
            .all(|event| event.worker_id == Some(worker1))
    );
    let latest = service
        .latest_event_seq(None, None, Some(run2.id))
        .await
        .expect("latest run2 event")
        .expect("run2 has events");
    assert_eq!(latest, replay_after[0].seq);
    assert!(matches!(
        service
            .fetch_events(&EventQuery {
                limit: Some(0),
                ..EventQuery::default()
            })
            .await
            .expect_err("invalid limit"),
        QueueError::Validation(_)
    ));
    assert!(matches!(
        service
            .fetch_events(&EventQuery {
                event_type: Some("BadType".to_owned()),
                ..EventQuery::default()
            })
            .await
            .expect_err("invalid event type"),
        QueueError::Validation(_)
    ));

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn complete_command_idempotency_conflict_hook_rollback_and_cancel() {
    let Some(db) =
        migrated_test_db_or_skip("complete_command_idempotency_conflict_hook_rollback_and_cancel")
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
    let (account, project) = seed_project(&pool, "complete-command").await;
    let (task_id, _) = create_ready_task(&service, project, account, "Complete task", at(0)).await;
    let worker = insert_worker(&pool, "complete-worker", at(0)).await;
    let claimed = service
        .claim_next(&ctx(worker, project, at(1)))
        .await
        .expect("claim")
        .expect("command");
    let run = claimed.run.clone().expect("run");
    let calls = Arc::new(AtomicUsize::new(0));
    let hook = Hook::new(calls.clone());
    let request = CompleteCommandRequest {
        command_id: claimed.command.id,
        worker_id: worker,
        lease_id: claimed.lease_id,
        lease_token: claimed.lease_token.clone(),
        idempotency_key: Some("result-key-1".to_owned()),
        status: CommandCompletionStatus::Succeeded,
        result: Some(serde_json::json!({
            "summary": "done",
            "password": "TEST_ResultPassword",
            "headers": {"Authorization": "Bearer TEST_ResultBearer"}
        })),
        error: None,
        usage: Some(serde_json::json!({"input_tokens": 10, "output_tokens": 5, "cost_micros": 12})),
        artifacts: vec![serde_json::json!({"kind": "log", "path": "verify.log"})],
        started_at: Some(at(1)),
        finished_at: Some(at(2)),
        now: at(3),
    };

    // Validation failures happen before mutating anything.
    let mut missing_result = request.clone();
    missing_result.status = CommandCompletionStatus::Succeeded;
    missing_result.result = None;
    assert!(matches!(
        service
            .complete_command(&missing_result, &hook)
            .await
            .expect_err("missing result"),
        QueueError::Validation(_)
    ));
    let mut missing_error = request.clone();
    missing_error.status = CommandCompletionStatus::Failed;
    missing_error.result = None;
    missing_error.error = None;
    assert!(matches!(
        service
            .complete_command(&missing_error, &hook)
            .await
            .expect_err("missing error"),
        QueueError::Validation(_)
    ));
    let mut non_object = request.clone();
    non_object.result = Some(serde_json::json!("not an object"));
    assert!(matches!(
        service
            .complete_command(&non_object, &hook)
            .await
            .expect_err("non object result"),
        QueueError::Validation(_)
    ));
    let mut bad_times = request.clone();
    bad_times.finished_at = Some(at(0));
    bad_times.started_at = Some(at(2));
    assert!(matches!(
        service
            .complete_command(&bad_times, &hook)
            .await
            .expect_err("finished before started"),
        QueueError::Validation(_)
    ));
    let mut oversized = request.clone();
    oversized.result = Some(serde_json::json!({"blob": "x".repeat(MAX_RESULT_BYTES + 10)}));
    assert!(matches!(
        service
            .complete_command(&oversized, &hook)
            .await
            .expect_err("oversized result"),
        QueueError::PayloadTooLarge { max_bytes } if max_bytes == MAX_RESULT_BYTES
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Successful completion runs the hook once inside the result transaction.
    let outcome = service
        .complete_command(&request, &hook)
        .await
        .expect("complete command");
    assert!(!outcome.replayed);
    assert_eq!(outcome.status, CommandCompletionStatus::Succeeded);
    assert_eq!(outcome.recorded_at, at(3));
    assert_eq!(outcome.run_id, Some(run.id));
    assert_eq!(outcome.stored_result["result"]["password"], "[REDACTED]");
    assert_eq!(
        outcome.stored_result["result"]["headers"]["Authorization"],
        "[REDACTED]"
    );
    let serialized = serde_json::to_string(&outcome.stored_result).expect("serialize result");
    for secret in ["TEST_ResultPassword", "TEST_ResultBearer"] {
        assert!(!serialized.contains(secret));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let run_row: (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT status, failure_class, failure_reason FROM runs WHERE id = $1")
            .bind(run.id)
            .fetch_one(&pool)
            .await
            .expect("run row");
    assert_eq!(run_row, ("succeeded".to_owned(), None, None));
    let task_row: (String, i32, i32) =
        sqlx::query_as("SELECT status, attempts_used, infra_attempts FROM tasks WHERE id = $1")
            .bind(task_id)
            .fetch_one(&pool)
            .await
            .expect("task row");
    assert_eq!(task_row, ("review".to_owned(), 1, 0));
    let command_row: (String, Option<serde_json::Value>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(claimed.command.id)
            .fetch_one(&pool)
            .await
            .expect("command row");
    assert_eq!(command_row.0, "completed");
    assert!(command_row.1.is_some());
    let event_count: i64 = sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
        .bind(project)
        .fetch_one(&pool)
        .await
        .expect("event count");
    let audit_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("audit count");
    let completed_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'queue.command_completed' AND target_id = $1",
    )
    .bind(claimed.command.id)
    .fetch_one(&pool)
    .await
    .expect("completed audit");
    assert_eq!(completed_audit, 1);

    // Identical duplicate submission returns the original outcome without hook/events/audit.
    let replay = service
        .complete_command(&request, &hook)
        .await
        .expect("duplicate completion");
    assert!(replay.replayed);
    assert_eq!(replay.recorded_at, at(3));
    assert_eq!(replay.stored_result, outcome.stored_result);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let event_count_after_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("event count after replay");
    let audit_count_after_replay: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE project_id = $1")
            .bind(project)
            .fetch_one(&pool)
            .await
            .expect("audit count after replay");
    assert_eq!(event_count_after_replay, event_count);
    assert_eq!(audit_count_after_replay, audit_count);

    // Conflicting content after terminal state returns typed conflict; no state change.
    let mut conflict = request.clone();
    conflict.now = at(4);
    conflict.result = Some(serde_json::json!({"summary": "different"}));
    assert!(matches!(
        service
            .complete_command(&conflict, &hook)
            .await
            .expect_err("conflicting terminal result"),
        QueueError::Conflict(_)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let mut wrong_token = request.clone();
    wrong_token.lease_token = "wrong".to_owned();
    assert!(matches!(
        service
            .complete_command(&wrong_token, &hook)
            .await
            .expect_err("duplicate wrong token"),
        QueueError::LeaseLost
    ));
    let mut wrong_worker = request.clone();
    wrong_worker.worker_id = insert_worker(&pool, "complete-worker-wrong", at(0)).await;
    assert!(matches!(
        service
            .complete_command(&wrong_worker, &hook)
            .await
            .expect_err("duplicate wrong worker"),
        QueueError::LeaseLost
    ));
    let mut wrong_lease = request.clone();
    wrong_lease.lease_id = new_id();
    assert!(matches!(
        service
            .complete_command(&wrong_lease, &hook)
            .await
            .expect_err("duplicate wrong lease"),
        QueueError::LeaseLost
    ));
    let unknown = CompleteCommandRequest {
        command_id: new_id(),
        ..request.clone()
    };
    assert!(matches!(
        service
            .complete_command(&unknown, &hook)
            .await
            .expect_err("unknown command"),
        QueueError::LeaseLost
    ));

    // Hook failure rolls back result/command/run/task/event changes atomically; retry can succeed.
    let (rollback_task_id, _) =
        create_ready_task(&service, project, account, "Hook rollback task", at(5)).await;
    let worker2 = insert_worker(&pool, "complete-worker-2", at(0)).await;
    let claimed2 = service
        .claim_next(&ctx(worker2, project, at(6)))
        .await
        .expect("claim 2")
        .expect("command 2");
    let run2 = claimed2.run.clone().expect("run 2");
    let failing_calls = Arc::new(AtomicUsize::new(0));
    let failing_hook = Hook::failing(failing_calls.clone());
    let request2 = CompleteCommandRequest {
        command_id: claimed2.command.id,
        worker_id: worker2,
        lease_id: claimed2.lease_id,
        lease_token: claimed2.lease_token.clone(),
        idempotency_key: None,
        status: CommandCompletionStatus::Succeeded,
        result: Some(serde_json::json!({"summary": "retry"})),
        error: None,
        usage: None,
        artifacts: Vec::new(),
        started_at: Some(at(6)),
        finished_at: Some(at(7)),
        now: at(8),
    };
    let error = service
        .complete_command(&request2, &failing_hook)
        .await
        .expect_err("hook error rolls back");
    assert!(matches!(error, QueueError::Conflict(_)));
    assert_eq!(failing_calls.load(Ordering::SeqCst), 1);
    let rolled_back: (String, Option<serde_json::Value>, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT status, result, finished_at FROM worker_commands WHERE id = $1")
            .bind(claimed2.command.id)
            .fetch_one(&pool)
            .await
            .expect("rolled back command");
    assert_eq!(rolled_back.0, "running");
    assert!(rolled_back.1.is_none());
    assert!(rolled_back.2.is_none());
    let run2_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run2.id)
        .fetch_one(&pool)
        .await
        .expect("run2 status");
    assert_eq!(run2_status, "starting");
    let task2_status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = $1")
        .bind(rollback_task_id)
        .fetch_one(&pool)
        .await
        .expect("task2 status");
    assert_eq!(task2_status, "running");
    let rolled_back_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'queue.command_completed' AND target_id = $1",
    )
    .bind(claimed2.command.id)
    .fetch_one(&pool)
    .await
    .expect("rolled back audit");
    assert_eq!(rolled_back_audit, 0);
    let success_calls = Arc::new(AtomicUsize::new(0));
    let success_hook = Hook::new(success_calls.clone());
    let retried = service
        .complete_command(&request2, &success_hook)
        .await
        .expect("retry completion after rollback");
    assert!(!retried.replayed);
    assert_eq!(success_calls.load(Ordering::SeqCst), 1);
    let run2_after: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run2.id)
        .fetch_one(&pool)
        .await
        .expect("run2 after");
    assert_eq!(run2_after, "succeeded");

    // Cancelled command/run reject stale worker results and events with lease_lost.
    let (cancelled_task_id, _) =
        create_ready_task(&service, project, account, "Cancelled task", at(9)).await;
    let worker3 = insert_worker(&pool, "complete-worker-3", at(0)).await;
    let claimed3 = service
        .claim_next(&ctx(worker3, project, at(10)))
        .await
        .expect("claim 3")
        .expect("command 3");
    let run3 = claimed3.run.clone().expect("run 3");
    let cancelled = service
        .cancel_task(&CancelTaskRequest {
            task_id: cancelled_task_id,
            expected_revision: None,
            reason: None,
            actor: QueueActor::User(account),
            now: at(11),
        })
        .await
        .expect("cancel task 3");
    assert_eq!(cancelled.task.status, TaskStatus::Cancelled);
    let run3_status: String = sqlx::query_scalar("SELECT status FROM runs WHERE id = $1")
        .bind(run3.id)
        .fetch_one(&pool)
        .await
        .expect("run3 status");
    assert_eq!(run3_status, "cancelled");
    assert!(matches!(
        service
            .complete_command_noop(&CompleteCommandRequest {
                command_id: claimed3.command.id,
                worker_id: worker3,
                lease_id: claimed3.lease_id,
                lease_token: claimed3.lease_token.clone(),
                idempotency_key: None,
                status: CommandCompletionStatus::Cancelled,
                result: None,
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: None,
                finished_at: None,
                now: at(12),
            })
            .await
            .expect_err("cancelled command result rejected"),
        QueueError::LeaseLost
    ));
    assert!(matches!(
        service
            .append_worker_events(&AppendWorkerEventsRequest {
                command_id: claimed3.command.id,
                worker_id: worker3,
                lease_id: claimed3.lease_id,
                lease_token: claimed3.lease_token.clone(),
                events: vec![WorkerEventInput {
                    worker_seq: 1,
                    event_type: "run.log".to_owned(),
                    occurred_at: at(12),
                    payload: serde_json::json!({}),
                }],
                now: at(12),
            })
            .await
            .expect_err("cancelled command events rejected"),
        QueueError::LeaseLost
    ));

    db.cleanup().await.expect("cleanup");
}
