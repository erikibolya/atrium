//! Durable queue, lease, event and state-persistence service.
//!
//! `QueueService` is the P2-01 integration surface for P2-02 worker routes, P2-06 run/review
//! services and P2-07 HTTP/SSE handlers. It owns:
//!
//! - idempotent `run_task`/`merge_run` enqueue and task queue/cancel flows;
//! - transactional `SKIP LOCKED` claims with project allowlist, loop gating, worker capacity,
//!   deterministic priority/created ordering and stale-command cancellation;
//! - lease renewal, release, expiry recovery and stale worker reconciliation;
//! - idempotent worker event ingestion with per-command sequence/dedupe and redaction/bounds;
//! - idempotent command result persistence with a pluggable transactional completion hook;
//! - guarded task/run transition and evidence helpers reusing `atrium-core` rules.
//!
//! All timestamps are explicit `OffsetDateTime` values supplied by callers/tests so expiry and
//! recovery tests never sleep; in production callers pass the server clock.

use std::collections::BTreeMap;

use atrium_core::{BlockReason, FailureReason, RunStateMachine, RunStatus, TaskStatus};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::auth::{generate_session_token, hash_secret, verify_hashed_secret};
use crate::queue::agents::{CANDIDATE_AGENT_CAPACITY_SQL, assign_agent_for_task_in_tx};
use crate::queue::dependencies::hydrate_task_dependencies;
use crate::queue::error::QueueError;
use crate::queue::model::{
    AppendWorkerEventsRequest, CancelCommandRequest, CancelTaskRequest, ClaimContext,
    ClaimedCommand, CommandCancelOutcome, CommandCompletionHook, CommandCompletionStatus,
    CommandKind, CompleteCommandRequest, CompletionContext, CompletionOutcome, CreateTaskInput,
    DEFAULT_EVENT_FETCH_LIMIT, EnqueueMergeRunRequest, EnqueueOutcome, EnqueueRunTaskRequest,
    EventBatchAck, EventQuery, EventRecord, InsertReviewDecisionInput, LeaseRenewal,
    MAX_EVENT_BATCH_SIZE, MAX_EVENT_FETCH_LIMIT, MAX_PAYLOAD_BYTES, MAX_RESULT_BYTES,
    NoopCompletionHook, ProjectLoopRecord, QueueActor, QueueTaskOutcome, QueueTaskRequest,
    RecoveredCommand, RecoveryReport, ReleaseLeaseRequest, RenewLeaseRequest, ReviewDecisionRecord,
    RunRecord, RunRecoveryOutcome, RunTransitionInput, SetProjectLoopStateRequest,
    TaskCancelOutcome, TaskListFilter, TaskRecord, TaskReviewStateInput, TaskTransitionInput,
    UpdateRunInput, UpdateTaskInput, WorkerCommandRecord, WorkerHeartbeatUpdate, WorkerRecord,
    WorkerRevocationOutcome, WorkerStatus, normalize_json_value, normalize_object_payload,
    unix_millis, validate_event_type,
};
use crate::queue::rows::{
    COMMAND_COLUMNS, EVENT_COLUMNS, LOOP_COLUMNS, RUN_COLUMNS, TASK_COLUMNS, WORKER_COLUMNS,
    map_command_row, map_event_row, map_loop_row, map_run_row, map_task_row, map_worker_row,
};
use crate::queue::tx::{
    LockedCommand, NewEvent, append_event_in_tx, cancel_command_in_tx, cancel_task_in_tx,
    create_task_in_tx, enqueue_merge_run_in_tx, enqueue_run_task_in_tx, ensure_project_loop_in_tx,
    fetch_project_loop_in_tx, insert_review_decision_in_tx, load_run_in_tx, load_task_in_tx,
    lock_command_in_tx, lock_run_in_tx, lock_task_in_tx, record_audit_in_tx,
    set_project_loop_state_in_tx, transition_run_in_tx, transition_task_in_tx, update_run_in_tx,
    update_task_in_tx, update_task_review_state_in_tx,
};

/// Default lease TTL (2 minutes), aligned with worker protocol defaults.
pub const DEFAULT_LEASE_TTL: Duration = Duration::seconds(120);
/// Maximum lease extension accepted by [`QueueService::renew_lease`] (1 hour).
pub const MAX_LEASE_EXTEND: Duration = Duration::seconds(3_600);
/// Default worker staleness threshold for offline reconciliation (5 minutes).
pub const DEFAULT_WORKER_OFFLINE_AFTER: Duration = Duration::seconds(300);
/// Maximum expired commands processed in one recovery transaction batch.
const RECOVERY_BATCH_SIZE: i64 = 100;

/// Computes the capacity limit enforced on claims from the worker's last reported effective
/// capacity and the persisted desired override. A lowered override takes effect immediately
/// (even before the next heartbeat reports it), while a raised override never exceeds the
/// capacity the worker actually reported.
#[must_use]
pub fn effective_capacity_limit(reported_capacity_slots: u32, override_slots: Option<u32>) -> u32 {
    match override_slots {
        Some(override_slots) => reported_capacity_slots.min(override_slots),
        None => reported_capacity_slots,
    }
}

/// Configuration for queue claims, leases and recovery.
#[derive(Debug, Clone)]
pub struct QueueConfig {
    /// Lease TTL applied on claim and default extension.
    pub lease_ttl: Duration,
    /// Maximum extension allowed for a single renewal.
    pub max_lease_extend: Duration,
    /// Workers without heartbeat longer than this are marked offline by recovery.
    pub worker_offline_after: Duration,
    /// Run the idempotent expiry recovery sweep before each claim.
    pub recover_expired_before_claim: bool,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            lease_ttl: DEFAULT_LEASE_TTL,
            max_lease_extend: MAX_LEASE_EXTEND,
            worker_offline_after: DEFAULT_WORKER_OFFLINE_AFTER,
            recover_expired_before_claim: true,
        }
    }
}

/// PostgreSQL-backed durable queue/lease/event service.
#[derive(Debug, Clone)]
pub struct QueueService {
    pool: PgPool,
    config: QueueConfig,
}

#[derive(Debug)]
enum ClaimAttempt {
    Claimed(Box<ClaimedCommand>),
    Stale,
    Empty,
}

impl QueueService {
    /// Creates a service with default lease/recovery settings.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            config: QueueConfig::default(),
        }
    }

    /// Creates a service with explicit configuration.
    #[must_use]
    pub fn with_config(pool: PgPool, config: QueueConfig) -> Self {
        Self { pool, config }
    }

    /// Returns the underlying PostgreSQL pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the queue configuration.
    #[must_use]
    pub const fn config(&self) -> &QueueConfig {
        &self.config
    }

    /// Moves a `Backlog`/`Blocked` task to `Ready` and enqueues its `run_task` command, or returns
    /// the active command for an already-`Ready` task idempotently.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/revision/conflict errors or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn queue_task(
        &self,
        request: &QueueTaskRequest,
    ) -> Result<QueueTaskOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = lock_task_in_tx(&mut tx, request.task_id)
            .await?
            .ok_or(QueueError::NotFound("task"))?;
        if let Some(expected) = request.expected_revision
            && expected != task.revision
        {
            return Err(QueueError::RevisionConflict {
                current: task.revision,
            });
        }
        let project_status: Option<String> =
            sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL")
                .bind(task.project_id)
                .fetch_optional(tx.as_mut())
                .await?;
        if project_status.is_none() {
            return Err(QueueError::NotFound("project"));
        }
        if project_status.as_deref() == Some("archived") {
            return Err(QueueError::Conflict("Project is archived and read-only."));
        }
        let payload = match &request.payload {
            Some(payload) => normalize_object_payload(payload, MAX_PAYLOAD_BYTES)?,
            None => json!({}),
        };
        if task.status == TaskStatus::Ready {
            let enqueue = EnqueueRunTaskRequest {
                task_id: task.id,
                idempotency_key: None,
                payload,
                priority: request.priority,
                actor: request.actor,
                now: request.now,
            };
            let outcome = enqueue_run_task_in_tx(&mut tx, &enqueue).await?;
            let refreshed = load_task_in_tx(&mut tx, task.id)
                .await?
                .ok_or(QueueError::Internal("task reload"))?;
            tx.commit().await?;
            return Ok(QueueTaskOutcome {
                task: refreshed,
                command: outcome.command,
                replayed: outcome.replayed,
            });
        }
        if !matches!(task.status, TaskStatus::Backlog | TaskStatus::Blocked) {
            return Err(QueueError::Conflict(
                "Task cannot be queued from its current status.",
            ));
        }
        let transition = TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(task.status),
            expected_revision: Some(task.revision),
            to: TaskStatus::Ready,
            reason: Some("queued".to_owned()),
            attempt_budget: None,
            actor: request.actor,
            now: request.now,
        };
        let _updated = transition_task_in_tx(&mut tx, &transition).await?;
        let enqueue = EnqueueRunTaskRequest {
            task_id: task.id,
            idempotency_key: None,
            payload,
            priority: request.priority,
            actor: request.actor,
            now: request.now,
        };
        let outcome = enqueue_run_task_in_tx(&mut tx, &enqueue).await?;
        let refreshed = load_task_in_tx(&mut tx, task.id)
            .await?
            .ok_or(QueueError::Internal("task reload"))?;
        tx.commit().await?;
        Ok(QueueTaskOutcome {
            task: refreshed,
            command: outcome.command,
            replayed: outcome.replayed,
        })
    }

    /// Enqueues a `run_task` command for a task that is already `Ready`.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/idempotency errors or database errors.
    pub async fn enqueue_run_task(
        &self,
        request: &EnqueueRunTaskRequest,
    ) -> Result<EnqueueOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let outcome = enqueue_run_task_in_tx(&mut tx, request).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Enqueues a `merge_run` command idempotently by run.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict/idempotency errors or database errors.
    pub async fn enqueue_merge_run(
        &self,
        request: &EnqueueMergeRunRequest,
    ) -> Result<EnqueueOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let outcome = enqueue_merge_run_in_tx(&mut tx, request).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Cancels a task and its active commands/runs idempotently.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/revision/conflict errors or database errors.
    pub async fn cancel_task(
        &self,
        request: &CancelTaskRequest,
    ) -> Result<TaskCancelOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let outcome = cancel_task_in_tx(&mut tx, request).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Cancels one command idempotently.
    ///
    /// # Errors
    ///
    /// Returns not-found/conflict errors or database errors.
    pub async fn cancel_command(
        &self,
        request: &CancelCommandRequest,
    ) -> Result<CommandCancelOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let outcome =
            cancel_command_in_tx(&mut tx, request.command_id, request.actor, request.now).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Claims the next queued command for the worker context using `FOR UPDATE SKIP LOCKED`.
    ///
    /// Filters queued commands by the allowed project list, supported kinds, active project status
    /// and active project loop state; enforces the worker's capacity; cancels stale queued
    /// commands whose task is no longer `Ready`; creates the run row and moves task `Ready ->
    /// Running` with a spent core attempt; and returns a fresh lease credential once.
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::NotFound`] for an unknown worker, [`QueueError::WorkerRevoked`] for a
    /// revoked worker, or database/internal errors.
    pub async fn claim_next(
        &self,
        context: &ClaimContext,
    ) -> Result<Option<ClaimedCommand>, QueueError> {
        self.claim_next_with_team_allowlist(context, None).await
    }

    /// Claims the next queued command while applying an optional token team allowlist and the
    /// worker's advertised capability tags (task + role + reviewer requirements).
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::NotFound`] for an unknown worker, [`QueueError::WorkerRevoked`] for a
    /// revoked worker, or database/internal errors.
    pub async fn claim_next_with_team_allowlist(
        &self,
        context: &ClaimContext,
        allowed_team_ids: Option<&[Uuid]>,
    ) -> Result<Option<ClaimedCommand>, QueueError> {
        if self.config.recover_expired_before_claim {
            self.recover_expired(context.now).await?;
        }
        if context.available_slots == 0
            || context.allowed_project_ids.is_empty()
            || context.supported_kinds.is_empty()
        {
            return Ok(None);
        }
        // Each stale cancellation commits in its own attempt loop; bounded to avoid spinning.
        for _ in 0..10_000 {
            match self.claim_once(context, allowed_team_ids).await? {
                ClaimAttempt::Claimed(claimed) => return Ok(Some(*claimed)),
                ClaimAttempt::Empty => return Ok(None),
                ClaimAttempt::Stale => {}
            }
        }
        Err(QueueError::Internal("claim loop exceeded bound"))
    }

    #[allow(clippy::too_many_lines)]
    async fn claim_once(
        &self,
        context: &ClaimContext,
        allowed_team_ids: Option<&[Uuid]>,
    ) -> Result<ClaimAttempt, QueueError> {
        let allowed_projects = context.allowed_project_ids.clone();
        let allowed_teams: Option<Vec<Uuid>> = allowed_team_ids.map(<[Uuid]>::to_vec);
        let supported_kinds: Vec<String> = context
            .supported_kinds
            .iter()
            .map(|kind| kind.as_str().to_owned())
            .collect();
        let mut tx = self.pool.begin().await?;

        let worker_row = sqlx::query(
            "SELECT id, capacity_slots, capacity_override, capability_tags, revoked_at \
             FROM workers WHERE id = $1 FOR UPDATE",
        )
        .bind(context.worker_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(worker_row) = worker_row else {
            return Err(QueueError::NotFound("worker"));
        };
        let revoked_at: Option<OffsetDateTime> = worker_row.try_get("revoked_at")?;
        if revoked_at.is_some() {
            return Err(QueueError::WorkerRevoked);
        }
        let capacity_slots: i32 = worker_row.try_get("capacity_slots")?;
        let capacity_override: Option<i32> = worker_row.try_get("capacity_override")?;
        let worker_capability_tags: Vec<String> = worker_row.try_get("capability_tags")?;
        let capacity_limit = effective_capacity_limit(
            u32::try_from(capacity_slots).unwrap_or(0),
            capacity_override.and_then(|value| u32::try_from(value).ok()),
        );
        if capacity_limit == 0 || context.available_slots == 0 {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        }
        let active_leases: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM worker_commands \
             WHERE worker_id = $1 AND status IN ('claimed', 'running') AND lease_expires_at > $2",
        )
        .bind(context.worker_id)
        .bind(context.now)
        .fetch_one(tx.as_mut())
        .await?;
        if active_leases >= i64::from(capacity_limit) {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        }

        let candidate_base = concat!(
            "SELECT c.id FROM worker_commands c ",
            "JOIN tasks t ON t.id = c.task_id AND t.deleted_at IS NULL ",
            "WHERE c.status = 'queued' ",
            "AND c.project_id = ANY($1) ",
            "AND c.kind = ANY($2) ",
            "AND ($4::uuid[] IS NULL OR t.team_id = ANY($4)) ",
            "AND EXISTS (SELECT 1 FROM projects p WHERE p.id = c.project_id AND p.status = 'active' AND p.deleted_at IS NULL) ",
            "AND COALESCE((SELECT pl.state FROM project_loops pl WHERE pl.project_id = c.project_id), 'active') = 'active' ",
            "AND NOT EXISTS (SELECT 1 FROM project_schedules ps WHERE ps.project_id = c.project_id AND ps.enabled AND NOT atrium_schedule_open(ps.timezone, ps.windows, ps.manual_override_until, $3)) ",
            // Task dependencies: every dependency must resolve to a non-deleted `done` task.
            // Missing, soft-deleted, cancelled, blocked or otherwise non-done prerequisites hold
            // the dependent task back (old AgentAtrium claim predicate semantics).
            "AND NOT EXISTS (SELECT 1 FROM task_dependencies td LEFT JOIN tasks dep ON dep.id = td.depends_on_task_id AND dep.deleted_at IS NULL WHERE td.task_id = c.task_id AND (dep.id IS NULL OR dep.status <> 'done')) ",
            // Capability routing: run_task requires every effective tag from the task, its role
            // and the team reviewer role to be advertised by the worker. Merge/cleanup commands
            // stay runnable anywhere the token allows.
            "AND (c.kind <> 'run_task' OR NOT EXISTS (",
            "  SELECT 1 FROM unnest(",
            "    COALESCE(t.required_capabilities, '{}'::text[])",
            "    || COALESCE((SELECT r.required_capabilities FROM roles r ",
            "      LEFT JOIN teams rt ON rt.id = r.team_id ",
            "      WHERE r.project_id = t.project_id AND r.key = t.role_key AND r.status = 'active' ",
            "        AND (r.team_id = t.team_id OR r.team_id IS NULL OR rt.is_default) ",
            "      ORDER BY CASE WHEN r.team_id = t.team_id THEN 0 WHEN r.team_id IS NULL THEN 1 ELSE 2 END, ",
            "               r.id ASC LIMIT 1), '{}'::text[])",
            "    || COALESCE((SELECT r.required_capabilities FROM roles r ",
            "      LEFT JOIN teams rt ON rt.id = r.team_id ",
            "      WHERE r.project_id = t.project_id AND r.key = 'reviewer' AND r.status = 'active' ",
            "        AND (r.team_id = t.team_id OR r.team_id IS NULL OR rt.is_default) ",
            "      ORDER BY CASE WHEN r.team_id = t.team_id THEN 0 WHEN r.team_id IS NULL THEN 1 ELSE 2 END, ",
            "               r.id ASC LIMIT 1), '{}'::text[])",
            "  ) AS required(tag) WHERE NOT (required.tag = ANY($5::text[]))",
            ")) "
        );
        let candidate_sql = format!(
            "{candidate_base} {CANDIDATE_AGENT_CAPACITY_SQL} \
             ORDER BY c.priority DESC, c.created_at ASC, c.id ASC \
             FOR UPDATE OF c SKIP LOCKED LIMIT 1"
        );
        let candidate: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(candidate_sql))
            .bind(&allowed_projects)
            .bind(&supported_kinds)
            .bind(context.now)
            .bind(allowed_teams)
            .bind(&worker_capability_tags)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(command_id) = candidate else {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        };
        let locked = lock_command_in_tx(&mut tx, command_id)
            .await?
            .ok_or(QueueError::Internal("command reload"))?;
        let Some(task) = lock_task_in_tx(&mut tx, locked.record.task_id).await? else {
            cancel_stale_queued_command(&mut tx, command_id, "task_missing", context.now).await?;
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        };
        let gating_row = sqlx::query(
            "SELECT p.status, pl.state FROM projects p \
             LEFT JOIN project_loops pl ON pl.project_id = p.id \
             WHERE p.id = $1 AND p.deleted_at IS NULL",
        )
        .bind(locked.record.project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some(row) = gating_row {
            let project_status: String = row.try_get("status")?;
            let loop_state: Option<String> = row.try_get("state")?;
            if project_status != "active"
                || loop_state.as_deref().is_some_and(|state| state != "active")
            {
                tx.rollback().await?;
                return Ok(ClaimAttempt::Empty);
            }
        } else {
            cancel_stale_queued_command(&mut tx, command_id, "project_missing", context.now)
                .await?;
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        }
        if task.project_id != locked.record.project_id {
            cancel_stale_queued_command(&mut tx, command_id, "project_mismatch", context.now)
                .await?;
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        }
        if crate::schedule::schedule_closed_at(tx.as_mut(), locked.record.project_id, context.now)
            .await
            .map_err(|_| QueueError::Internal("schedule gate evaluation"))?
        {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        }
        if !crate::queue::dependencies::task_dependencies_satisfied(tx.as_mut(), task.id).await? {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        }

        let lease_id = Uuid::now_v7();
        let lease_token = generate_session_token()?;
        let lease_token_hash = hash_secret(&lease_token);
        let lease_expires_at = context
            .now
            .checked_add(self.config.lease_ttl)
            .ok_or(QueueError::Internal("lease expiry"))?;

        match locked.record.kind {
            CommandKind::RunTask => {
                if task.status != TaskStatus::Ready {
                    cancel_stale_queued_command(&mut tx, command_id, "task_not_ready", context.now)
                        .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                }
                let budget = task.attempt_budget();
                let Ok(claimed_budget) = budget.claim() else {
                    let transition = TaskTransitionInput {
                        task_id: task.id,
                        expected_status: Some(TaskStatus::Ready),
                        expected_revision: Some(task.revision),
                        to: TaskStatus::Blocked,
                        reason: Some("max_attempts".to_owned()),
                        attempt_budget: None,
                        actor: QueueActor::System,
                        now: context.now,
                    };
                    transition_task_in_tx(&mut tx, &transition).await?;
                    cancel_stale_queued_command(
                        &mut tx,
                        command_id,
                        "attempts_exhausted",
                        context.now,
                    )
                    .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                };
                let transition = TaskTransitionInput {
                    task_id: task.id,
                    expected_status: Some(TaskStatus::Ready),
                    expected_revision: Some(task.revision),
                    to: TaskStatus::Running,
                    reason: Some("claimed".to_owned()),
                    attempt_budget: Some(claimed_budget),
                    actor: QueueActor::Worker(context.worker_id),
                    now: context.now,
                };
                let _updated_task = transition_task_in_tx(&mut tx, &transition).await?;

                let assignment = assign_agent_for_task_in_tx(&mut tx, &task, context.now).await?;
                let Some((agent_id, temporary_agent_id)) = assignment.columns() else {
                    tx.rollback().await?;
                    return Ok(ClaimAttempt::Empty);
                };

                let attempt_number: i32 = sqlx::query_scalar(
                    "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM runs WHERE task_id = $1",
                )
                .bind(task.id)
                .fetch_one(tx.as_mut())
                .await?;
                let run_id = Uuid::now_v7();
                let insert_run_sql = format!(
                    "INSERT INTO runs (id, task_id, attempt_number, worker_id, agent_id, \
                     temporary_agent_id, status, started_at, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'starting', $7, $7, $7) \
                     RETURNING {RUN_COLUMNS}"
                );
                let run_row = sqlx::query(sqlx::AssertSqlSafe(insert_run_sql))
                    .bind(run_id)
                    .bind(task.id)
                    .bind(attempt_number)
                    .bind(context.worker_id)
                    .bind(agent_id)
                    .bind(temporary_agent_id)
                    .bind(context.now)
                    .fetch_one(tx.as_mut())
                    .await?;
                let run = map_run_row(&run_row)?;
                let run_event = NewEvent::new(
                    "run.created",
                    Some(task.project_id),
                    QueueActor::Worker(context.worker_id),
                    json!({
                        "task_id": task.id,
                        "attempt_number": run.attempt_number,
                        "status": run.status.as_str(),
                        "agent_id": run.agent_id,
                        "temporary_agent_id": run.temporary_agent_id,
                    }),
                    context.now,
                )
                .with_links(Some(task.id), Some(run.id), Some(context.worker_id))
                .with_resource("run", run.id.to_string(), Some(run.revision));
                append_event_in_tx(&mut tx, &run_event).await?;

                let update_command_sql = format!(
                    "UPDATE worker_commands SET status = 'running', worker_id = $1, lease_id = $2, \
                     lease_token_hash = $3, lease_expires_at = $4, claimed_at = $5, started_at = $5, \
                     run_id = $6, attempt = attempt + 1, updated_at = $5 \
                     WHERE id = $7 AND status = 'queued' \
                     RETURNING {COMMAND_COLUMNS}"
                );
                let Some(command_row) = sqlx::query(sqlx::AssertSqlSafe(update_command_sql))
                    .bind(context.worker_id)
                    .bind(lease_id)
                    .bind(&lease_token_hash)
                    .bind(lease_expires_at)
                    .bind(context.now)
                    .bind(run.id)
                    .bind(command_id)
                    .fetch_optional(tx.as_mut())
                    .await?
                else {
                    return Err(QueueError::Conflict(
                        "Command could not be claimed because its state changed.",
                    ));
                };
                let command = map_command_row(&command_row)?;
                record_audit_in_tx(
                    &mut tx,
                    QueueActor::Worker(context.worker_id),
                    "queue.command_claimed",
                    Some(command.project_id),
                    "worker_command",
                    command.id,
                    json!({
                        "command_id": command.id,
                        "task_id": command.task_id,
                        "run_id": run.id,
                        "worker_id": context.worker_id,
                        "lease_id": lease_id,
                        "kind": command.kind.as_str(),
                        "attempt": command.attempt,
                        "agent_id": run.agent_id,
                        "temporary_agent_id": run.temporary_agent_id,
                    }),
                )
                .await?;
                let attempt = command.attempt;
                tx.commit().await?;
                Ok(ClaimAttempt::Claimed(Box::new(ClaimedCommand {
                    command,
                    lease_id,
                    lease_token,
                    lease_expires_at,
                    attempt,
                    run: Some(run),
                })))
            }
            CommandKind::MergeRun => {
                let Some(run_id) = locked.record.run_id else {
                    cancel_stale_queued_command(
                        &mut tx,
                        command_id,
                        "merge_run_missing_run",
                        context.now,
                    )
                    .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                };
                let Some(run) = lock_run_in_tx(&mut tx, run_id).await? else {
                    cancel_stale_queued_command(&mut tx, command_id, "run_missing", context.now)
                        .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                };
                if run.task_id != task.id {
                    cancel_stale_queued_command(
                        &mut tx,
                        command_id,
                        "run_task_mismatch",
                        context.now,
                    )
                    .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                }
                let update_command_sql = format!(
                    "UPDATE worker_commands SET status = 'running', worker_id = $1, lease_id = $2, \
                     lease_token_hash = $3, lease_expires_at = $4, claimed_at = $5, started_at = $5, \
                     attempt = attempt + 1, updated_at = $5 \
                     WHERE id = $6 AND status = 'queued' \
                     RETURNING {COMMAND_COLUMNS}"
                );
                let Some(command_row) = sqlx::query(sqlx::AssertSqlSafe(update_command_sql))
                    .bind(context.worker_id)
                    .bind(lease_id)
                    .bind(&lease_token_hash)
                    .bind(lease_expires_at)
                    .bind(context.now)
                    .bind(command_id)
                    .fetch_optional(tx.as_mut())
                    .await?
                else {
                    return Err(QueueError::Conflict(
                        "Command could not be claimed because its state changed.",
                    ));
                };
                let command = map_command_row(&command_row)?;
                record_audit_in_tx(
                    &mut tx,
                    QueueActor::Worker(context.worker_id),
                    "queue.command_claimed",
                    Some(command.project_id),
                    "worker_command",
                    command.id,
                    json!({
                        "command_id": command.id,
                        "task_id": command.task_id,
                        "run_id": run.id,
                        "worker_id": context.worker_id,
                        "lease_id": lease_id,
                        "kind": command.kind.as_str(),
                        "attempt": command.attempt,
                    }),
                )
                .await?;
                let attempt = command.attempt;
                tx.commit().await?;
                Ok(ClaimAttempt::Claimed(Box::new(ClaimedCommand {
                    command,
                    lease_id,
                    lease_token,
                    lease_expires_at,
                    attempt,
                    run: Some(run),
                })))
            }
        }
    }

    /// Renews an active lease owned by the worker; expired/mismatched leases return
    /// [`QueueError::LeaseLost`].
    ///
    /// # Errors
    ///
    /// Returns validation/lease-lost or database errors.
    pub async fn renew_lease(
        &self,
        request: &RenewLeaseRequest,
    ) -> Result<LeaseRenewal, QueueError> {
        if request.lease_token.trim().is_empty() {
            return Err(QueueError::LeaseLost);
        }
        let extend_ms = request.extend_ms.unwrap_or_else(|| {
            u64::try_from(self.config.lease_ttl.whole_milliseconds().max(1)).unwrap_or(1)
        });
        let max_ms = u64::try_from(self.config.max_lease_extend.whole_milliseconds().max(1))
            .unwrap_or(u64::MAX);
        if extend_ms == 0 || extend_ms > max_ms {
            return Err(QueueError::Validation(
                "Lease extension is outside the allowed range.",
            ));
        }
        let extend = Duration::milliseconds(
            i64::try_from(extend_ms)
                .map_err(|_| QueueError::Validation("Lease extension is too large."))?,
        );
        let mut tx = self.pool.begin().await?;
        let locked = lock_command_in_tx(&mut tx, request.command_id)
            .await?
            .ok_or(QueueError::LeaseLost)?;
        if !lease_is_valid(
            &locked,
            request.worker_id,
            request.lease_id,
            &request.lease_token,
            request.now,
        ) {
            return Err(QueueError::LeaseLost);
        }
        let current_expiry = locked
            .record
            .lease_expires_at
            .ok_or(QueueError::LeaseLost)?;
        let expires_at = current_expiry
            .max(request.now)
            .checked_add(extend)
            .ok_or(QueueError::Validation("Lease extension is out of range."))?;
        let sql = format!(
            "UPDATE worker_commands SET lease_expires_at = $1, updated_at = $2 \
             WHERE id = $3 AND status IN ('claimed', 'running') AND lease_id = $4 AND worker_id = $5 \
             RETURNING {COMMAND_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(expires_at)
            .bind(request.now)
            .bind(request.command_id)
            .bind(request.lease_id)
            .bind(request.worker_id)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(QueueError::LeaseLost)?;
        let _command = map_command_row(&row)?;
        tx.commit().await?;
        Ok(LeaseRenewal {
            command_id: request.command_id,
            lease_id: request.lease_id,
            expires_at,
        })
    }

    /// Voluntarily releases an active lease, reconciling it as an infrastructure lease loss and
    /// requeueing eligible work without consuming a task attempt.
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::LeaseLost`] for non-owner/stale/expired leases or database errors.
    pub async fn release_lease(
        &self,
        request: &ReleaseLeaseRequest,
    ) -> Result<RecoveryReport, QueueError> {
        if request.lease_token.trim().is_empty() {
            return Err(QueueError::LeaseLost);
        }
        let mut tx = self.pool.begin().await?;
        let locked = lock_command_in_tx(&mut tx, request.command_id)
            .await?
            .ok_or(QueueError::LeaseLost)?;
        if !lease_is_valid(
            &locked,
            request.worker_id,
            request.lease_id,
            &request.lease_token,
            request.now,
        ) {
            return Err(QueueError::LeaseLost);
        }
        let recovered = expire_command_in_tx(
            &mut tx,
            &locked,
            FailureReason::LeaseLost,
            QueueActor::Worker(request.worker_id),
            request.now,
        )
        .await?
        .ok_or(QueueError::LeaseLost)?;
        tx.commit().await?;
        Ok(RecoveryReport {
            recovered_commands: vec![recovered],
            workers_marked_offline: Vec::new(),
        })
    }

    /// Idempotently sweeps expired leases and stale workers.
    ///
    /// Each expired command is locked with `FOR UPDATE SKIP LOCKED`, marked failed with an
    /// infrastructure classification, its run transitioned to `Failed` with
    /// [`FailureReason::LeaseExpired`], the task moved through the core attempt budget (refunding
    /// the claimed agent attempt and spending the infrastructure budget) and a fresh command
    /// enqueued when the task returns to `Ready`. Repeated/concurrent sweeps are safe and never
    /// duplicate transitions or events.
    ///
    /// # Errors
    ///
    /// Returns database/internal errors.
    pub async fn recover_expired(&self, now: OffsetDateTime) -> Result<RecoveryReport, QueueError> {
        let mut report = RecoveryReport::default();
        loop {
            let mut tx = self.pool.begin().await?;
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM worker_commands \
                 WHERE status IN ('claimed', 'running') \
                   AND lease_expires_at IS NOT NULL AND lease_expires_at <= $1 \
                   AND kind <> 'design.render' \
                 ORDER BY lease_expires_at ASC, id ASC \
                 LIMIT $2 FOR UPDATE SKIP LOCKED",
            )
            .bind(now)
            .bind(RECOVERY_BATCH_SIZE)
            .fetch_all(tx.as_mut())
            .await?;
            if ids.is_empty() {
                tx.commit().await?;
                break;
            }
            for command_id in ids {
                let Some(locked) = lock_command_in_tx(&mut tx, command_id).await? else {
                    continue;
                };
                if !locked.record.status.is_active() {
                    continue;
                }
                if let Some(recovered) = expire_command_in_tx(
                    &mut tx,
                    &locked,
                    FailureReason::LeaseExpired,
                    QueueActor::System,
                    now,
                )
                .await?
                {
                    report.recovered_commands.push(recovered);
                }
            }
            tx.commit().await?;
        }

        let stale_after = self
            .config
            .worker_offline_after
            .checked_neg()
            .and_then(|offset| now.checked_add(offset))
            .ok_or(QueueError::Internal("worker offline threshold"))?;
        let offline = self.mark_stale_workers_offline(now, stale_after).await?;
        report.workers_marked_offline = offline;
        Ok(report)
    }

    /// Marks workers whose heartbeat is at or before `threshold` offline and emits
    /// `worker.status_changed` events with audit rows.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn mark_stale_workers_offline(
        &self,
        now: OffsetDateTime,
        threshold: OffsetDateTime,
    ) -> Result<Vec<Uuid>, QueueError> {
        let mut tx = self.pool.begin().await?;
        let update_sql = format!(
            "UPDATE workers SET status = 'offline', updated_at = $1 \
             WHERE status <> 'offline' AND revoked_at IS NULL \
               AND COALESCE(last_heartbeat_at, registered_at) <= $2 \
             RETURNING {WORKER_COLUMNS}"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(now)
            .bind(threshold)
            .fetch_all(tx.as_mut())
            .await?;
        let mut offline = Vec::with_capacity(rows.len());
        for row in &rows {
            let worker = map_worker_row(row)?;
            let event = NewEvent::new(
                "worker.status_changed",
                None,
                QueueActor::System,
                json!({
                    "worker_id": worker.id,
                    "name": worker.name,
                    "version": worker.version,
                    "build_commit": worker.build_commit,
                    "status": worker.status.as_str(),
                }),
                now,
            )
            .with_links(None, None, Some(worker.id))
            .with_resource("worker", worker.id.to_string(), None);
            append_event_in_tx(&mut tx, &event).await?;
            record_audit_in_tx(
                &mut tx,
                QueueActor::System,
                "worker.offline",
                None,
                "worker",
                worker.id,
                json!({ "status": worker.status.as_str() }),
            )
            .await?;
            offline.push(worker.id);
        }
        tx.commit().await?;
        Ok(offline)
    }

    /// Appends a worker event batch idempotently for an active lease, deduplicating by
    /// command+`worker_seq`/dedupe key, redacting/bounding payloads and returning the last
    /// accepted sequence.
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::LeaseLost`] for invalid/expired/non-owner leases,
    /// [`QueueError::IdempotencyConflict`] for a conflicting reused sequence,
    /// validation/payload errors, or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn append_worker_events(
        &self,
        request: &AppendWorkerEventsRequest,
    ) -> Result<EventBatchAck, QueueError> {
        if request.lease_token.trim().is_empty() {
            return Err(QueueError::LeaseLost);
        }
        if request.events.is_empty() || request.events.len() > MAX_EVENT_BATCH_SIZE {
            return Err(QueueError::Validation(
                "Event batch must contain between 1 and 200 events.",
            ));
        }
        let mut normalized = Vec::with_capacity(request.events.len());
        let mut previous_seq = 0_u64;
        for event in &request.events {
            if event.worker_seq == 0 {
                return Err(QueueError::Validation("worker_seq starts at 1."));
            }
            if event.worker_seq <= previous_seq {
                return Err(QueueError::Validation(
                    "worker_seq must strictly increase within a batch.",
                ));
            }
            validate_event_type(&event.event_type)?;
            let payload = normalize_object_payload(&event.payload, MAX_PAYLOAD_BYTES)?;
            normalized.push((
                event.worker_seq,
                event.event_type.as_str(),
                event.occurred_at,
                payload,
            ));
            previous_seq = event.worker_seq;
        }

        let mut tx = self.pool.begin().await?;
        let locked = lock_command_in_tx(&mut tx, request.command_id)
            .await?
            .ok_or(QueueError::LeaseLost)?;
        if !lease_is_valid(
            &locked,
            request.worker_id,
            request.lease_id,
            &request.lease_token,
            request.now,
        ) {
            return Err(QueueError::LeaseLost);
        }
        let existing_sql = format!(
            "SELECT {EVENT_COLUMNS} FROM events \
             WHERE command_id = $1 AND worker_seq IS NOT NULL ORDER BY worker_seq ASC"
        );
        let existing_rows = sqlx::query(sqlx::AssertSqlSafe(existing_sql))
            .bind(request.command_id)
            .fetch_all(tx.as_mut())
            .await?;
        let mut existing: BTreeMap<u64, EventRecord> = BTreeMap::new();
        for row in &existing_rows {
            let record = map_event_row(row)?;
            if let Some(seq) = record.worker_seq {
                existing.insert(seq, record);
            }
        }
        let mut stored_max = existing.keys().copied().max().unwrap_or(0);
        let mut appended = 0_u64;
        let saw_run_started = normalized
            .iter()
            .any(|(_, event_type, _, _)| *event_type == "run.started");
        for (worker_seq, event_type, occurred_at, payload) in normalized {
            if let Some(previous) = existing.get(&worker_seq) {
                if previous.event_type != event_type || previous.payload != payload {
                    return Err(QueueError::IdempotencyConflict(
                        "Worker event sequence was reused with a different payload.",
                    ));
                }
                continue;
            }
            if worker_seq != stored_max.saturating_add(1) {
                return Err(QueueError::Validation(
                    "Worker event sequence must increase without gaps.",
                ));
            }
            let resource = match locked.record.run_id {
                Some(run_id) => ("run".to_owned(), run_id.to_string()),
                None => ("worker_command".to_owned(), locked.record.id.to_string()),
            };
            let event = NewEvent::new(
                event_type,
                Some(locked.record.project_id),
                QueueActor::Worker(request.worker_id),
                payload,
                occurred_at,
            )
            .with_links(
                Some(locked.record.task_id),
                locked.record.run_id,
                Some(request.worker_id),
            )
            .with_worker_command(locked.record.id, worker_seq)
            .with_resource(resource.0, resource.1, None)
            .with_dedupe_key(format!("worker_event:{}:{worker_seq}", locked.record.id));
            append_event_in_tx(&mut tx, &event).await?;
            appended += 1;
            stored_max = worker_seq;
        }
        // Transition `starting -> running` when the worker reports first execution (`run.started`)
        // instead of waiting for the completion transaction. Completion/recovery paths still
        // accept `starting` as a fallback when no start event was delivered.
        if saw_run_started
            && let Some(run_id) = locked.record.run_id
            && let Some(run) = lock_run_in_tx(&mut tx, run_id).await?
            && run.status == RunStatus::Starting
        {
            transition_run_in_tx(
                &mut tx,
                &RunTransitionInput {
                    run_id,
                    expected_status: Some(RunStatus::Starting),
                    expected_revision: Some(run.revision),
                    to: RunStatus::Running,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor: QueueActor::Worker(request.worker_id),
                    now: request.now,
                },
            )
            .await?;
        }
        sqlx::query("UPDATE worker_commands SET updated_at = $1 WHERE id = $2")
            .bind(request.now)
            .bind(request.command_id)
            .execute(tx.as_mut())
            .await?;
        tx.commit().await?;
        Ok(EventBatchAck {
            accepted_up_to: stored_max,
            appended,
        })
    }

    /// Completes a command idempotently, storing the redacted/bounded result once and invoking a
    /// pluggable transactional completion hook in the same transaction.
    ///
    /// Identical duplicate submissions return the original outcome without re-running the hook;
    /// conflicting submissions after a terminal state return [`QueueError::Conflict`]; stale
    /// leases/ownership mismatches return [`QueueError::LeaseLost`].
    ///
    /// # Errors
    ///
    /// Returns validation/lease-lost/conflict errors, hook errors (rolling back the transaction),
    /// or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn complete_command(
        &self,
        request: &CompleteCommandRequest,
        hook: &dyn CommandCompletionHook,
    ) -> Result<CompletionOutcome, QueueError> {
        if request.lease_token.trim().is_empty() {
            return Err(QueueError::LeaseLost);
        }
        if request.status == CommandCompletionStatus::Succeeded && request.result.is_none() {
            return Err(QueueError::Validation(
                "Succeeded results require a result payload.",
            ));
        }
        if request.status == CommandCompletionStatus::Failed && request.error.is_none() {
            return Err(QueueError::Validation(
                "Failed results require an error object.",
            ));
        }
        if request
            .result
            .as_ref()
            .is_some_and(|value| !value.is_object())
        {
            return Err(QueueError::Validation("Result must be a JSON object."));
        }
        if request
            .error
            .as_ref()
            .is_some_and(|value| !value.is_object())
        {
            return Err(QueueError::Validation("Error must be a JSON object."));
        }
        if request
            .usage
            .as_ref()
            .is_some_and(|value| !value.is_object())
        {
            return Err(QueueError::Validation("Usage must be a JSON object."));
        }
        if let Some(key) = request.idempotency_key.as_deref()
            && (key.trim().is_empty() || key.len() > 256)
        {
            return Err(QueueError::Validation(
                "Idempotency key must be 1..=256 characters.",
            ));
        }
        if let (Some(started), Some(finished)) = (request.started_at, request.finished_at)
            && finished < started
        {
            return Err(QueueError::Validation(
                "finished_at must not be before started_at.",
            ));
        }
        let raw_result = json!({
            "lease_id": request.lease_id,
            "worker_id": request.worker_id,
            "idempotency_key": request.idempotency_key,
            "status": request.status.as_str(),
            "started_at_ms": request.started_at.map(unix_millis),
            "finished_at_ms": request.finished_at.map(unix_millis),
            "result": request.result,
            "error": request.error,
            "usage": request.usage,
            "artifacts": request.artifacts,
        });
        let stored_result = normalize_json_value(&raw_result, MAX_RESULT_BYTES)?;

        let mut tx = self.pool.begin().await?;
        let locked = lock_command_in_tx(&mut tx, request.command_id)
            .await?
            .ok_or(QueueError::LeaseLost)?;
        let record = locked.record.clone();
        if record.status.is_terminal() {
            let Some(recorded_result) = record.result.clone() else {
                return Err(QueueError::LeaseLost);
            };
            let hash = locked
                .lease_token_hash
                .as_deref()
                .ok_or(QueueError::LeaseLost)?;
            if record.worker_id != Some(request.worker_id)
                || record.lease_id != Some(request.lease_id)
                || !verify_hashed_secret(&request.lease_token, hash)
            {
                return Err(QueueError::LeaseLost);
            }
            if recorded_result != stored_result {
                return Err(QueueError::Conflict(
                    "Command result conflicts with the stored terminal result.",
                ));
            }
            let status = recorded_result
                .get("status")
                .and_then(Value::as_str)
                .and_then(CommandCompletionStatus::parse)
                .ok_or(QueueError::CorruptRow("command result status"))?;
            let recorded_at = record.finished_at.unwrap_or(request.now);
            return Ok(CompletionOutcome {
                command_id: record.id,
                status,
                recorded_at,
                run_id: record.run_id,
                replayed: true,
                stored_result: recorded_result,
            });
        }
        if !lease_is_valid(
            &locked,
            request.worker_id,
            request.lease_id,
            &request.lease_token,
            request.now,
        ) {
            return Err(QueueError::LeaseLost);
        }
        let target_status = request.status.command_status();
        let update_sql = format!(
            "UPDATE worker_commands SET status = $1, result = $2, finished_at = $3, updated_at = $3 \
             WHERE id = $4 AND status IN ('claimed', 'running') \
               AND lease_id = $5 AND worker_id = $6 \
             RETURNING {COMMAND_COLUMNS}"
        );
        let Some(command_row) = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(target_status.as_str())
            .bind(Json(stored_result.clone()))
            .bind(request.now)
            .bind(request.command_id)
            .bind(request.lease_id)
            .bind(request.worker_id)
            .fetch_optional(tx.as_mut())
            .await?
        else {
            return Err(QueueError::LeaseLost);
        };
        let updated_command = map_command_row(&command_row)?;
        let context = CompletionContext {
            command_id: updated_command.id,
            project_id: updated_command.project_id,
            task_id: updated_command.task_id,
            run_id: updated_command.run_id,
            kind: updated_command.kind,
            status: request.status,
            attempt: updated_command.attempt,
            worker_id: updated_command.worker_id,
            idempotency_key: updated_command.idempotency_key.clone(),
            stored_result: stored_result.clone(),
            recorded_at: request.now,
        };
        hook.on_completed(&context, &mut tx).await?;
        record_audit_in_tx(
            &mut tx,
            QueueActor::Worker(request.worker_id),
            "queue.command_completed",
            Some(updated_command.project_id),
            "worker_command",
            updated_command.id,
            json!({
                "task_id": updated_command.task_id,
                "run_id": updated_command.run_id,
                "kind": updated_command.kind.as_str(),
                "status": request.status.as_str(),
                "attempt": updated_command.attempt,
            }),
        )
        .await?;
        tx.commit().await?;
        Ok(CompletionOutcome {
            command_id: updated_command.id,
            status: request.status,
            recorded_at: request.now,
            run_id: updated_command.run_id,
            replayed: false,
            stored_result,
        })
    }

    /// Convenience wrapper for completion with the no-op hook.
    ///
    /// # Errors
    ///
    /// Same as [`QueueService::complete_command`].
    pub async fn complete_command_noop(
        &self,
        request: &CompleteCommandRequest,
    ) -> Result<CompletionOutcome, QueueError> {
        self.complete_command(request, &NoopCompletionHook).await
    }

    /// Updates worker heartbeat fields (status, version/build, capabilities, last heartbeat).
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::NotFound`], [`QueueError::WorkerRevoked`], validation or database
    /// errors.
    pub async fn heartbeat_worker(
        &self,
        update: &WorkerHeartbeatUpdate,
    ) -> Result<WorkerRecord, QueueError> {
        if update.status == WorkerStatus::Offline {
            return Err(QueueError::Validation(
                "Heartbeat status cannot be offline.",
            ));
        }
        if update.version.chars().count() > 64 || update.build_commit.chars().count() > 128 {
            return Err(QueueError::Validation(
                "Worker version or build commit is too long.",
            ));
        }
        let capabilities = match &update.capabilities {
            Some(value) => Some(normalize_object_payload(value, MAX_PAYLOAD_BYTES)?),
            None => None,
        };
        let mut tx = self.pool.begin().await?;
        let exists_row = sqlx::query("SELECT revoked_at FROM workers WHERE id = $1 FOR UPDATE")
            .bind(update.worker_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(exists_row) = exists_row else {
            return Err(QueueError::NotFound("worker"));
        };
        let revoked_at: Option<OffsetDateTime> = exists_row.try_get("revoked_at")?;
        if revoked_at.is_some() {
            return Err(QueueError::WorkerRevoked);
        }
        let sql = format!(
            "UPDATE workers SET status = $1, \
             version = CASE WHEN $2 <> '' THEN $2 ELSE version END, \
             build_commit = CASE WHEN $3 <> '' THEN $3 ELSE build_commit END, \
             capabilities = COALESCE($4, capabilities), \
             last_heartbeat_at = $5, updated_at = $5 \
             WHERE id = $6 AND revoked_at IS NULL \
             RETURNING {WORKER_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(update.status.as_str())
            .bind(update.version.trim())
            .bind(update.build_commit.trim())
            .bind(capabilities.as_ref().map(Json))
            .bind(update.now)
            .bind(update.worker_id)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(QueueError::LeaseLost)?;
        let worker = map_worker_row(&row)?;
        tx.commit().await?;
        Ok(worker)
    }

    /// Loads a worker registration row.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn find_worker(&self, worker_id: Uuid) -> Result<Option<WorkerRecord>, QueueError> {
        let sql = format!("SELECT {WORKER_COLUMNS} FROM workers WHERE id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(worker_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_worker_row).transpose()
    }

    /// Creates a task through the shared core-aligned persistence helper.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict or database errors.
    pub async fn create_task(&self, input: &CreateTaskInput) -> Result<TaskRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = create_task_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(task)
    }

    /// Creates a task with validated dependency edges in one transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/conflict or database errors.
    pub async fn create_task_with_dependencies(
        &self,
        input: &CreateTaskInput,
        depends_on_task_ids: &[Uuid],
    ) -> Result<TaskRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = crate::queue::tx::create_task_with_dependencies_in_tx(
            &mut tx,
            input,
            depends_on_task_ids,
        )
        .await?;
        tx.commit().await?;
        Ok(task)
    }

    /// Loads one task by id.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn get_task(&self, task_id: Uuid) -> Result<Option<TaskRecord>, QueueError> {
        let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(task_id)
            .fetch_optional(&self.pool)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut tasks = vec![map_task_row(&row)?];
        let mut conn = self.pool.acquire().await?;
        hydrate_task_dependencies(&mut conn, &mut tasks).await?;
        Ok(tasks.pop())
    }

    /// Lists tasks for one project with simple filters (P2-07 read model support).
    ///
    /// # Errors
    ///
    /// Returns validation errors or database errors.
    pub async fn list_tasks(&self, filter: &TaskListFilter) -> Result<Vec<TaskRecord>, QueueError> {
        let limit = filter.limit.unwrap_or(50);
        if limit == 0 || limit > 200 {
            return Err(QueueError::Validation("Limit must be between 1 and 200."));
        }
        let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
        builder.push(TASK_COLUMNS);
        builder.push(" FROM tasks WHERE project_id = ");
        builder.push_bind(filter.project_id);
        builder.push(" AND deleted_at IS NULL");
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.as_str());
        }
        if let Some(kind) = filter.kind {
            builder.push(" AND kind = ").push_bind(kind.as_str());
        }
        if let Some(parent_id) = filter.parent_id {
            builder.push(" AND parent_id = ").push_bind(parent_id);
        }
        if let Some(team_id) = filter.team_id {
            builder.push(" AND team_id = ").push_bind(team_id);
        }
        builder
            .push(" ORDER BY priority DESC, created_at ASC, id ASC LIMIT ")
            .push_bind(i64::from(limit));
        let rows = builder.build().fetch_all(&self.pool).await?;
        let mut tasks = rows
            .iter()
            .map(map_task_row)
            .collect::<Result<Vec<_>, _>>()?;
        let mut conn = self.pool.acquire().await?;
        hydrate_task_dependencies(&mut conn, &mut tasks).await?;
        Ok(tasks)
    }

    /// Updates mutable task fields with validation and revision guard.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/revision/conflict or database errors.
    pub async fn update_task(&self, input: &UpdateTaskInput) -> Result<TaskRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = update_task_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(task)
    }

    /// Updates mutable task fields and optionally replaces dependency edges transactionally.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/revision/conflict or database errors.
    pub async fn update_task_with_dependencies(
        &self,
        input: &UpdateTaskInput,
        depends_on_task_ids: Option<Vec<Uuid>>,
    ) -> Result<TaskRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = crate::queue::tx::update_task_with_dependencies_in_tx(
            &mut tx,
            input,
            depends_on_task_ids,
        )
        .await?;
        tx.commit().await?;
        Ok(task)
    }

    /// Persists a core task transition with optimistic status/revision guards.
    ///
    /// # Errors
    ///
    /// Returns not-found/revision/conflict or database errors.
    pub async fn transition_task(
        &self,
        input: &TaskTransitionInput,
    ) -> Result<TaskRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = transition_task_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(task)
    }

    /// Updates task review-gate state (signature/streak/attention reason/branch/guidance) with a
    /// revision guard and audit/event emission.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/revision or database errors.
    pub async fn update_task_review_state(
        &self,
        input: &TaskReviewStateInput,
    ) -> Result<TaskRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = update_task_review_state_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(task)
    }

    /// Loads one run by id.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn get_run(&self, run_id: Uuid) -> Result<Option<RunRecord>, QueueError> {
        let sql = format!("SELECT {RUN_COLUMNS} FROM runs WHERE id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(run_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_run_row).transpose()
    }

    /// Loads one worker command by id (never exposes lease token hashes).
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn get_command(
        &self,
        command_id: Uuid,
    ) -> Result<Option<WorkerCommandRecord>, QueueError> {
        let sql = format!("SELECT {COMMAND_COLUMNS} FROM worker_commands WHERE id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(command_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_command_row).transpose()
    }

    /// Persists a guarded run transition using core state rules and failure classification.
    ///
    /// # Errors
    ///
    /// Returns not-found/revision/conflict or database errors.
    pub async fn transition_run(
        &self,
        input: &RunTransitionInput,
    ) -> Result<RunRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let run = transition_run_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(run)
    }

    /// Updates run evidence/usage fields with a revision guard.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found/revision or database errors.
    pub async fn update_run(&self, input: &UpdateRunInput) -> Result<RunRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let run = update_run_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(run)
    }

    /// Inserts a review decision row.
    ///
    /// # Errors
    ///
    /// Returns validation/not-found or database errors.
    pub async fn insert_review_decision(
        &self,
        input: &InsertReviewDecisionInput,
    ) -> Result<ReviewDecisionRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let decision = insert_review_decision_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(decision)
    }

    /// Lists review decisions for a run in chronological order.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn list_review_decisions_for_run(
        &self,
        run_id: Uuid,
    ) -> Result<Vec<ReviewDecisionRecord>, QueueError> {
        let sql = "SELECT id, run_id, task_id, source, actor_account_id, verdict, feedback, \
                   feedback_signature, findings, policy_snapshot, created_at \
                   FROM review_decisions WHERE run_id = $1 ORDER BY created_at ASC, id ASC";
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(run_id)
            .fetch_all(&self.pool)
            .await?;
        rows.iter()
            .map(crate::queue::rows::map_review_row)
            .collect()
    }

    /// Loads a project loop row.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn get_project_loop(
        &self,
        project_id: Uuid,
    ) -> Result<Option<ProjectLoopRecord>, QueueError> {
        let sql = format!("SELECT {LOOP_COLUMNS} FROM project_loops WHERE project_id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(project_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(map_loop_row).transpose()
    }

    /// Ensures a project loop row exists and returns it.
    ///
    /// # Errors
    ///
    /// Returns [`QueueError::NotFound`] for an unknown project or database errors.
    pub async fn ensure_project_loop(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ProjectLoopRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let loop_row = ensure_project_loop_in_tx(&mut tx, project_id, now).await?;
        tx.commit().await?;
        Ok(loop_row)
    }

    /// Sets project loop state with a revision guard, events and audit.
    ///
    /// # Errors
    ///
    /// Returns not-found/revision or database errors.
    pub async fn set_project_loop_state(
        &self,
        request: &SetProjectLoopStateRequest,
    ) -> Result<ProjectLoopRecord, QueueError> {
        let mut tx = self.pool.begin().await?;
        let loop_row = set_project_loop_state_in_tx(&mut tx, request).await?;
        tx.commit().await?;
        Ok(loop_row)
    }

    /// Loads a project loop row inside an existing transaction.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn fetch_project_loop_in_transaction(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        project_id: Uuid,
    ) -> Result<Option<ProjectLoopRecord>, QueueError> {
        fetch_project_loop_in_tx(tx, project_id).await
    }

    /// Fetches append-only events in ascending `seq` order (history / SSE replay).
    ///
    /// # Errors
    ///
    /// Returns validation errors (limit/type), or database errors.
    pub async fn fetch_events(&self, query: &EventQuery) -> Result<Vec<EventRecord>, QueueError> {
        let limit = query.limit.unwrap_or(DEFAULT_EVENT_FETCH_LIMIT);
        if limit == 0 || limit > MAX_EVENT_FETCH_LIMIT {
            return Err(QueueError::Validation(
                "Event limit must be between 1 and 1000.",
            ));
        }
        if let Some(event_type) = query.event_type.as_deref() {
            validate_event_type(event_type)?;
        }
        let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
        builder.push(EVENT_COLUMNS);
        builder.push(" FROM events WHERE TRUE");
        if let Some(project_id) = query.project_id {
            builder.push(" AND project_id = ").push_bind(project_id);
        }
        if let Some(task_id) = query.task_id {
            builder.push(" AND task_id = ").push_bind(task_id);
        }
        if let Some(run_id) = query.run_id {
            builder.push(" AND run_id = ").push_bind(run_id);
        }
        if let Some(worker_id) = query.worker_id {
            builder.push(" AND worker_id = ").push_bind(worker_id);
        }
        if let Some(event_type) = query.event_type.as_deref() {
            builder.push(" AND type = ").push_bind(event_type);
        }
        if let Some(after_seq) = query.after_seq {
            let after = i64::try_from(after_seq)
                .map_err(|_| QueueError::Validation("Event cursor is out of range."))?;
            builder.push(" AND seq > ").push_bind(after);
        }
        builder
            .push(" ORDER BY seq ASC LIMIT ")
            .push_bind(i64::from(limit));
        let rows = builder.build().fetch_all(&self.pool).await?;
        rows.iter().map(map_event_row).collect()
    }

    /// Returns the current head `seq` for a project/task/run scope (SSE snapshot cursor).
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub async fn latest_event_seq(
        &self,
        project_id: Option<Uuid>,
        task_id: Option<Uuid>,
        run_id: Option<Uuid>,
    ) -> Result<Option<u64>, QueueError> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT MAX(seq) FROM events WHERE TRUE");
        if let Some(project_id) = project_id {
            builder.push(" AND project_id = ").push_bind(project_id);
        }
        if let Some(task_id) = task_id {
            builder.push(" AND task_id = ").push_bind(task_id);
        }
        if let Some(run_id) = run_id {
            builder.push(" AND run_id = ").push_bind(run_id);
        }
        let max: Option<i64> = builder.build_query_scalar().fetch_one(&self.pool).await?;
        max.map(|value| u64::try_from(value).map_err(|_| QueueError::CorruptRow("event seq")))
            .transpose()
    }

    /// Loads a task inside an existing transaction.
    ///
    /// # Errors
    ///
    /// Returns database errors or [`QueueError::CorruptRow`].
    pub async fn load_task_in_transaction(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task_id: Uuid,
    ) -> Result<Option<TaskRecord>, QueueError> {
        load_task_in_tx(tx, task_id).await
    }
}

/// Recovers one stuck active run inside the caller's transaction (P7-03 Ops action reuse of
/// P2-01 lease/task/run rules).
///
/// - An active run with an unexpired command lease is refused with [`QueueError::Conflict`]
///   (`active_lease`); force recovery is intentionally not provided in v1.
/// - An active run whose command lease is expired is reconciled through the same internal
///   expiry path as [`QueueService::recover_expired`]: the run fails with
///   [`FailureReason::LeaseExpired`] (infrastructure class), the task's agent attempt is
///   refunded and the infrastructure budget is spent through `AttemptBudget::apply_failure`, and
///   a fresh `run_task` command is enqueued when the task returns to `Ready`.
/// - An orphan active run with no claimed/running command row is failed through the core run
///   state machine and reconciled with the same task/budget/enqueue rules.
///
/// The caller owns the transaction and must commit it together with audit/event rows.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`] for an unknown run/task, [`QueueError::Conflict`] when the
/// run is not active or holds an unexpired lease, or database/transition errors.
#[allow(clippy::too_many_lines)]
pub async fn recover_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<RunRecoveryOutcome, QueueError> {
    // Lock any active command before the run row so concurrent result submission
    // (`complete_command`, which locks the command first) serializes without deadlocking.
    let active_command_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands \
         WHERE run_id = $1 AND status IN ('claimed', 'running') \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let locked_command = match active_command_id {
        Some(command_id) => match lock_command_in_tx(tx, command_id).await? {
            Some(locked) if locked.record.status.is_active() => {
                if locked.record.run_id != Some(run_id) {
                    return Err(QueueError::Conflict("Run lease changed during recovery."));
                }
                Some(locked)
            }
            _ => None,
        },
        None => None,
    };
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if !matches!(run.status, RunStatus::Starting | RunStatus::Running) {
        return Err(QueueError::Conflict("Run is not active."));
    }
    let project_id: Uuid =
        sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL")
            .bind(run.task_id)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(QueueError::NotFound("task"))?;
    let mut lease_was_expired = false;
    let mut new_command_id = None;
    let mut previous_worker_id = run.worker_id;
    if let Some(locked) = locked_command {
        let Some(expires_at) = locked.record.lease_expires_at else {
            return Err(QueueError::Conflict("Run has an active lease."));
        };
        if expires_at > now {
            return Err(QueueError::Conflict("Run has an active lease."));
        }
        lease_was_expired = true;
        previous_worker_id = locked.record.worker_id.or(previous_worker_id);
        let recovered = expire_command_in_tx(tx, &locked, FailureReason::LeaseExpired, actor, now)
            .await?
            .ok_or(QueueError::Conflict("Run lease changed during recovery."))?;
        new_command_id = recovered.new_command_id;
    } else {
        let run_transition = RunTransitionInput {
            run_id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: RunStatus::Failed,
            failure_reason: Some(FailureReason::LeaseExpired),
            failure_feedback: None,
            failure_message: None,
            actor,
            now,
        };
        transition_run_in_tx(tx, &run_transition).await?;
        if let Some(task) = lock_task_in_tx(tx, run.task_id).await? {
            match task.status {
                TaskStatus::Running => {
                    let resolution = task
                        .attempt_budget()
                        .apply_failure(FailureReason::LeaseExpired, None);
                    let transition_reason = if resolution.next_status == TaskStatus::Blocked {
                        resolution
                            .block_reason
                            .map_or("infrastructure_exhausted", block_reason_code)
                            .to_owned()
                    } else {
                        FailureReason::LeaseExpired.as_str().to_owned()
                    };
                    let task_transition = TaskTransitionInput {
                        task_id: task.id,
                        expected_status: Some(TaskStatus::Running),
                        expected_revision: Some(task.revision),
                        to: resolution.next_status,
                        reason: Some(transition_reason),
                        attempt_budget: Some(resolution.budget),
                        actor,
                        now,
                    };
                    let updated_task = transition_task_in_tx(tx, &task_transition).await?;
                    if updated_task.status == TaskStatus::Ready {
                        let enqueue = EnqueueRunTaskRequest {
                            task_id: updated_task.id,
                            idempotency_key: None,
                            payload: json!({}),
                            priority: Some(task.priority),
                            actor,
                            now,
                        };
                        let outcome = enqueue_run_task_in_tx(tx, &enqueue).await?;
                        new_command_id = Some(outcome.command.id);
                    }
                }
                TaskStatus::Ready => {
                    let enqueue = EnqueueRunTaskRequest {
                        task_id: task.id,
                        idempotency_key: None,
                        payload: json!({}),
                        priority: Some(task.priority),
                        actor,
                        now,
                    };
                    let outcome = enqueue_run_task_in_tx(tx, &enqueue).await?;
                    new_command_id = Some(outcome.command.id);
                }
                _ => {}
            }
        }
        record_audit_in_tx(
            tx,
            actor,
            "queue.run_recovered",
            Some(project_id),
            "run",
            run_id,
            json!({
                "run_id": run_id,
                "task_id": run.task_id,
                "failure_reason": FailureReason::LeaseExpired.as_str(),
                "new_command_id": new_command_id,
                "lease_was_expired": false,
            }),
        )
        .await?;
    }
    let updated_run = load_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::Internal("run reload"))?;
    let task = load_task_in_tx(tx, run.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    Ok(RunRecoveryOutcome {
        run_id,
        task_id: run.task_id,
        project_id,
        previous_run_status: run.status,
        run_status: updated_run.status,
        failure_reason: FailureReason::LeaseExpired,
        task_status: task.status,
        attempts_used: task.attempts_used,
        infra_attempts: task.infra_attempts,
        new_command_id,
        lease_was_expired,
        previous_worker_id,
    })
}

/// Revokes a worker registration and its bound agent token(s) inside the caller's transaction.
///
/// Sets `revoked_at` and `status = 'offline'` on the worker on first revoke and revokes every
/// still-active agent token bound to that worker so all worker routes are rejected immediately.
/// Idempotent: replaying returns the existing revocation timestamp without duplicating token
/// revocation or state changes. The caller owns the transaction and writes Ops audit/event rows.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`] for an unknown worker or database errors.
pub async fn revoke_worker_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    worker_id: Uuid,
    now: OffsetDateTime,
) -> Result<WorkerRevocationOutcome, QueueError> {
    let row = sqlx::query("SELECT revoked_at FROM workers WHERE id = $1 FOR UPDATE")
        .bind(worker_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::NotFound("worker"))?;
    let existing_revoked_at: Option<OffsetDateTime> = row.try_get("revoked_at")?;
    let previously_revoked = existing_revoked_at.is_some();
    let revoked_at = existing_revoked_at.unwrap_or(now);
    if !previously_revoked {
        sqlx::query(
            "UPDATE workers SET revoked_at = $2, status = 'offline', updated_at = $2 \
             WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(worker_id)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }
    let token_rows = sqlx::query(
        "UPDATE agent_tokens SET revoked_at = $2, updated_at = $2 \
         WHERE worker_id = $1 AND revoked_at IS NULL RETURNING id",
    )
    .bind(worker_id)
    .bind(now)
    .fetch_all(tx.as_mut())
    .await?;
    let mut revoked_agent_token_ids = Vec::with_capacity(token_rows.len());
    for token_row in &token_rows {
        let token_id: Uuid = token_row.try_get("id")?;
        revoked_agent_token_ids.push(token_id);
    }
    let active_leases: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands \
         WHERE worker_id = $1 AND status IN ('claimed', 'running')",
    )
    .bind(worker_id)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(WorkerRevocationOutcome {
        worker_id,
        revoked_at,
        previously_revoked,
        revoked_agent_token_ids,
        active_leases: u64::try_from(active_leases).unwrap_or(0),
    })
}

fn lease_is_valid(
    locked: &LockedCommand,
    worker_id: Uuid,
    lease_id: Uuid,
    lease_token: &str,
    now: OffsetDateTime,
) -> bool {
    if !locked.record.status.is_active() {
        return false;
    }
    if locked.record.worker_id != Some(worker_id) || locked.record.lease_id != Some(lease_id) {
        return false;
    }
    let Some(expires_at) = locked.record.lease_expires_at else {
        return false;
    };
    if expires_at <= now {
        return false;
    }
    let Some(hash) = locked.lease_token_hash.as_deref() else {
        return false;
    };
    verify_hashed_secret(lease_token, hash)
}

async fn cancel_stale_queued_command(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    reason: &'static str,
    now: OffsetDateTime,
) -> Result<WorkerCommandRecord, QueueError> {
    let sql = format!(
        "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1, \
         lease_token_hash = NULL \
         WHERE id = $2 AND status = 'queued' \
         RETURNING {COMMAND_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(now)
        .bind(command_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::Conflict(
            "Command could not be cancelled because its state changed.",
        ))?;
    let command = map_command_row(&row)?;
    record_audit_in_tx(
        tx,
        QueueActor::System,
        "queue.stale_command_cancelled",
        Some(command.project_id),
        "worker_command",
        command.id,
        json!({ "reason": reason, "task_id": command.task_id, "kind": command.kind.as_str() }),
    )
    .await?;
    Ok(command)
}

fn block_reason_code(reason: BlockReason) -> &'static str {
    match reason {
        BlockReason::MaxAttempts => "max_attempts",
        BlockReason::InfrastructureExhausted => "infrastructure_exhausted",
        BlockReason::ConfigurationFailure => "configuration_failure",
        BlockReason::BudgetExhausted => "budget_exhausted",
        BlockReason::ReviewStalled => "review_stalled",
        BlockReason::ReviewConfigurationFailure => "review_configuration_failure",
    }
}

#[allow(clippy::too_many_lines)]
async fn expire_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    locked: &LockedCommand,
    reason: FailureReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<Option<RecoveredCommand>, QueueError> {
    if !locked.record.status.is_active() {
        return Ok(None);
    }
    let result = json!({
        "status": "failed",
        "failure_class": "infrastructure",
        "failure_reason": reason.as_str(),
    });
    let update_sql = format!(
        "UPDATE worker_commands SET status = 'failed', result = $1, finished_at = $2, \
         updated_at = $2, lease_token_hash = NULL \
         WHERE id = $3 AND status IN ('claimed', 'running') \
           AND lease_id IS NOT DISTINCT FROM $4 \
         RETURNING {COMMAND_COLUMNS}"
    );
    let Some(command_row) = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(Json(result))
        .bind(now)
        .bind(locked.record.id)
        .bind(locked.record.lease_id)
        .fetch_optional(tx.as_mut())
        .await?
    else {
        return Ok(None);
    };
    let command = map_command_row(&command_row)?;
    let mut task_status_out = None;
    let mut run_status_out = None;
    let mut new_command_id = None;

    match command.kind {
        CommandKind::RunTask => {
            if let Some(run_id) = command.run_id
                && let Some(run) = lock_run_in_tx(tx, run_id).await?
            {
                if !run.status.is_terminal()
                    && RunStateMachine::can_transition(run.status, RunStatus::Failed)
                {
                    let transition = RunTransitionInput {
                        run_id: run.id,
                        expected_status: Some(run.status),
                        expected_revision: Some(run.revision),
                        to: RunStatus::Failed,
                        failure_reason: Some(reason),
                        failure_feedback: None,
                        failure_message: None,
                        actor,
                        now,
                    };
                    let updated_run = transition_run_in_tx(tx, &transition).await?;
                    run_status_out = Some(updated_run.status);
                } else {
                    run_status_out = Some(run.status);
                }
            }
            if let Some(task) = lock_task_in_tx(tx, command.task_id).await? {
                if task.status == TaskStatus::Running {
                    let resolution = task.attempt_budget().apply_failure(reason, None);
                    let transition_reason = if resolution.next_status == TaskStatus::Blocked {
                        resolution
                            .block_reason
                            .map_or("infrastructure_exhausted", block_reason_code)
                            .to_owned()
                    } else {
                        reason.as_str().to_owned()
                    };
                    let transition = TaskTransitionInput {
                        task_id: task.id,
                        expected_status: Some(TaskStatus::Running),
                        expected_revision: Some(task.revision),
                        to: resolution.next_status,
                        reason: Some(transition_reason),
                        attempt_budget: Some(resolution.budget),
                        actor,
                        now,
                    };
                    let updated_task = transition_task_in_tx(tx, &transition).await?;
                    task_status_out = Some(updated_task.status);
                    if updated_task.status == TaskStatus::Ready {
                        let enqueue = EnqueueRunTaskRequest {
                            task_id: updated_task.id,
                            idempotency_key: None,
                            payload: command.payload.clone(),
                            priority: Some(command.priority),
                            actor,
                            now,
                        };
                        let outcome = enqueue_run_task_in_tx(tx, &enqueue).await?;
                        new_command_id = Some(outcome.command.id);
                    }
                } else {
                    task_status_out = Some(task.status);
                }
            }
        }
        CommandKind::MergeRun => {
            if let Some(run_id) = command.run_id
                && let Some(run) = lock_run_in_tx(tx, run_id).await?
            {
                task_status_out = load_task_in_tx(tx, command.task_id)
                    .await?
                    .map(|task| task.status);
                run_status_out = Some(run.status);
                let count: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM worker_commands \
                     WHERE run_id = $1 AND kind = 'merge_run'",
                )
                .bind(run.id)
                .fetch_one(tx.as_mut())
                .await?;
                let retry_key = format!("merge_run:{}:retry:{}", run.id, count + 1);
                let enqueue = EnqueueMergeRunRequest {
                    run_id: run.id,
                    idempotency_key: Some(retry_key),
                    payload: command.payload.clone(),
                    priority: Some(command.priority),
                    actor,
                    now,
                };
                let outcome = enqueue_merge_run_in_tx(tx, &enqueue).await?;
                new_command_id = Some(outcome.command.id);
                let project_id: Option<Uuid> = sqlx::query_scalar(
                    "SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL",
                )
                .bind(command.task_id)
                .fetch_optional(tx.as_mut())
                .await?;
                if let Some(project_id) = project_id {
                    let event = NewEvent::new(
                        "run.event",
                        Some(project_id),
                        actor,
                        json!({
                            "run_id": run.id,
                            "event_type": "merge.lease_lost",
                            "summary": "Merge command lease lost (infrastructure).",
                        }),
                        now,
                    )
                    .with_links(Some(command.task_id), Some(run.id), command.worker_id)
                    .with_resource(
                        "run",
                        run.id.to_string(),
                        Some(run.revision),
                    );
                    append_event_in_tx(tx, &event).await?;
                }
            }
        }
    }

    record_audit_in_tx(
        tx,
        actor,
        if reason == FailureReason::LeaseLost {
            "queue.lease_released"
        } else {
            "queue.lease_expired"
        },
        Some(command.project_id),
        "worker_command",
        command.id,
        json!({
            "command_id": command.id,
            "task_id": command.task_id,
            "run_id": command.run_id,
            "worker_id": command.worker_id,
            "lease_id": command.lease_id,
            "kind": command.kind.as_str(),
            "failure_reason": reason.as_str(),
            "new_command_id": new_command_id,
            "task_status": task_status_out.map(TaskStatus::as_str),
            "run_status": run_status_out.map(RunStatus::as_str),
        }),
    )
    .await?;

    Ok(Some(RecoveredCommand {
        command_id: command.id,
        kind: command.kind,
        project_id: command.project_id,
        task_id: command.task_id,
        run_id: command.run_id,
        previous_worker_id: command.worker_id,
        lease_id: command.lease_id,
        failure_reason: reason,
        task_status: task_status_out,
        run_status: run_status_out,
        new_command_id,
    }))
}
