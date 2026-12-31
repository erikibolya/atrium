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

use atrium_contracts::model_defaults::EffectiveModel;
use atrium_core::{BlockReason, FailureReason, RunStateMachine, RunStatus, TaskStatus};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Acquire, PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::auth::{generate_session_token, hash_secret, verify_hashed_secret};
use crate::queue::agents::{CANDIDATE_AGENT_CAPACITY_SQL, assign_agent_for_task_in_tx};
use crate::queue::claim::{
    ClaimAttempt, ClaimInputs, ClaimScan, ClaimTarget, PrepareClaim, RawClaim, WorkerSlot,
};
use crate::queue::delivery::{CommandLeaseRow, Delivery, Kind};
use crate::queue::dependencies::hydrate_task_dependencies;
use crate::queue::error::QueueError;
use crate::queue::evidence;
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
    create_task_in_tx, enqueue_admitted_run_task_in_tx, enqueue_approved_merge_in_tx,
    enqueue_merge_run_in_tx, ensure_project_loop_in_tx, fetch_project_loop_in_tx,
    insert_review_decision_in_tx, load_run_in_tx, load_task_in_tx, lock_command_in_tx,
    lock_run_in_tx, lock_task_in_tx, record_audit_in_tx, set_project_loop_state_in_tx,
    transition_run_in_tx, transition_task_in_tx, update_run_in_tx, update_task_in_tx,
    update_task_review_state_in_tx,
};
use crate::tokens::grant::{Check, Credential};

mod expiry;
mod merge;
mod publication;
mod renewal;

/// A decision or queue admission can discover a missing reference or an
/// unfunded Ready command. That reconciliation must survive the 409 response.
/// The HTTP caller checks the original credential before committing either.
pub(crate) enum TaskWrite<T> {
    Recorded(Box<T>, Option<evidence::Guard>),
    Reconciled(QueueError, Option<evidence::Guard>),
}

impl<T> TaskWrite<T> {
    // Superseding an old review can fund a new command even though the
    // request itself returns a conflict. Protect both kinds of writes.
    fn guard(&self) -> Option<&evidence::Guard> {
        match self {
            Self::Recorded(_, guard) | Self::Reconciled(_, guard) => guard.as_ref(),
        }
    }

    /// Do any final file IO before checking the credential and clock.
    pub(crate) async fn verify_files(&self) -> Result<(), QueueError> {
        if let Some(guard) = self.guard() {
            guard.verify_files().await?;
        }
        Ok(())
    }

    pub(crate) async fn commit(
        self,
        tx: Transaction<'_, Postgres>,
        checked: OffsetDateTime,
    ) -> Result<T, QueueError> {
        if let Some(guard) = self.guard() {
            guard.ensure_current(checked)?;
        }
        tx.commit().await?;
        match self {
            Self::Recorded(value, _) => Ok(*value),
            Self::Reconciled(error, _) => Err(error),
        }
    }
}

/// Default lease TTL (2 minutes), aligned with worker protocol defaults.
pub const DEFAULT_LEASE_TTL: Duration = Duration::seconds(120);
/// Maximum lease extension accepted by [`QueueService::renew_lease`] (1 hour).
pub const MAX_LEASE_EXTEND: Duration = Duration::seconds(3_600);
/// Default worker staleness threshold for offline reconciliation (5 minutes).
pub const DEFAULT_WORKER_OFFLINE_AFTER: Duration = Duration::seconds(300);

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
    /// Lease TTL applied on claim and as the ceiling for sliding renewals.
    pub lease_ttl: Duration,
    /// Maximum extension allowed for a single renewal.
    pub max_lease_extend: Duration,
    /// Workers without heartbeat longer than this are marked offline by recovery.
    pub worker_offline_after: Duration,
    /// Run the idempotent expiry recovery sweep before each claim.
    pub recover_expired_before_claim: bool,
    /// Store shared with the HTTP handlers. A queue without a configured
    /// store cannot approve, claim or accept Design implementation work.
    pub artifact_store: Option<crate::artifacts::ArtifactStore>,
    /// Recheck retention at publication. Standalone callers can keep the
    /// explicit operation time by omitting the clock.
    pub clock: Option<std::sync::Arc<dyn crate::auth::Clock>>,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            lease_ttl: DEFAULT_LEASE_TTL,
            max_lease_extend: MAX_LEASE_EXTEND,
            worker_offline_after: DEFAULT_WORKER_OFFLINE_AFTER,
            recover_expired_before_claim: true,
            artifact_store: None,
            clock: None,
        }
    }
}

impl QueueConfig {
    pub(crate) fn for_server(state: &crate::AppState) -> Self {
        Self {
            worker_offline_after: state.config().worker_offline_after(),
            artifact_store: Some(state.artifact_store().clone()),
            clock: Some(state.auth().clock().clone()),
            ..Self::default()
        }
    }

    fn current(&self, observed: OffsetDateTime) -> OffsetDateTime {
        self.clock
            .as_ref()
            .map_or(observed, |clock| observed.max(clock.now()))
    }

    /// Renew from the server clock. Adding to the previous expiry lets a busy worker
    /// accumulate hours of unused time, preventing recovery after it disconnects.
    pub(crate) fn renewed_lease_expiry(
        &self,
        now: OffsetDateTime,
        extend_ms: Option<u64>,
    ) -> Result<OffsetDateTime, QueueError> {
        let extend_ms = extend_ms.unwrap_or_else(|| {
            u64::try_from(self.lease_ttl.whole_milliseconds().max(1)).unwrap_or(1)
        });
        let max_ms =
            u64::try_from(self.max_lease_extend.whole_milliseconds().max(1)).unwrap_or(u64::MAX);
        if extend_ms == 0 || extend_ms > max_ms {
            return Err(QueueError::Validation(
                "Lease extension is outside the allowed range.",
            ));
        }
        let extend = Duration::milliseconds(
            i64::try_from(extend_ms)
                .map_err(|_| QueueError::Validation("Lease extension is too large."))?,
        );
        now.checked_add(extend.min(self.lease_ttl))
            .ok_or(QueueError::Validation("Lease extension is out of range."))
    }
}

/// PostgreSQL-backed durable queue/lease/event service.
#[derive(Debug, Clone)]
pub struct QueueService {
    pool: PgPool,
    config: QueueConfig,
}

impl QueueService {
    pub(crate) fn for_server(state: &crate::AppState) -> Self {
        Self::with_config(state.pool().clone(), QueueConfig::for_server(state))
    }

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

    /// Attach the server's artifact store to queue admission and completion.
    #[must_use]
    pub fn with_artifact_store(mut self, store: &crate::artifacts::ArtifactStore) -> Self {
        self.config.artifact_store = Some(store.clone());
        self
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
    pub async fn queue_task(
        &self,
        request: &QueueTaskRequest,
    ) -> Result<QueueTaskOutcome, QueueError> {
        let mut tx = self.pool.begin().await?;
        let task = super::tx::lock_admission_task(&mut tx, request.task_id, None).await?;
        let write = self.queue_locked_task(&mut tx, task, request).await?;
        write.verify_files().await?;
        write.commit(tx, self.config.current(request.now)).await
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) async fn queue_locked_task(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: TaskRecord,
        request: &QueueTaskRequest,
    ) -> Result<TaskWrite<QueueTaskOutcome>, QueueError> {
        if task.id != request.task_id {
            return Err(QueueError::NotFound("task"));
        }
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
        if task.pending_approver_id.is_some()
            && task.pending_approver_id != request.actor.account_id()
        {
            return Err(QueueError::Forbidden(
                "Only the designated approver can queue this task.",
            ));
        }
        if !matches!(
            task.status,
            TaskStatus::Ready | TaskStatus::Backlog | TaskStatus::Blocked
        ) {
            return Err(QueueError::Conflict(
                "Task cannot be queued from its current status.",
            ));
        }
        if super::tx::backs_study(tx, &task).await? {
            return Err(QueueError::Conflict(super::tx::STUDIO_DRAFT));
        }
        let evidence = evidence::check(
            tx,
            self.config.artifact_store.as_ref(),
            &task,
            None,
            request.now,
        )
        .await?;
        if let Some(reason) = evidence.reason() {
            return Ok(TaskWrite::Reconciled(
                QueueError::Conflict(reason),
                evidence.guard(),
            ));
        }
        // Only explicit queueing can release a submission. The task row is locked,
        // and a failed transition or enqueue rolls the approval back.
        if task.status != TaskStatus::Ready {
            if task.pending_approver_id.is_some() {
                sqlx::query("UPDATE tasks SET pending_approver_id=NULL WHERE id=$1")
                    .bind(task.id)
                    .execute(tx.as_mut())
                    .await?;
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
            transition_task_in_tx(tx, &transition).await?;
        }
        let enqueue = EnqueueRunTaskRequest {
            task_id: task.id,
            idempotency_key: None,
            payload,
            priority: request.priority,
            actor: request.actor,
            now: request.now,
        };
        let outcome = match enqueue_admitted_run_task_in_tx(tx, &enqueue).await {
            Err(error @ QueueError::BudgetUnavailable(_)) if task.status == TaskStatus::Ready => {
                return Ok(TaskWrite::Reconciled(error, evidence.guard()));
            }
            result => result?,
        };
        let refreshed = load_task_in_tx(tx, task.id)
            .await?
            .ok_or(QueueError::Internal("task reload"))?;
        Ok(TaskWrite::Recorded(
            Box::new(QueueTaskOutcome {
                task: refreshed,
                command: outcome.command,
                replayed: outcome.replayed,
            }),
            evidence.guard(),
        ))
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
        let outcome = super::tx::enqueue_run_task_with_store_in_tx(
            &mut tx,
            request,
            self.config.artifact_store.as_ref(),
            self.config.clock.as_deref(),
        )
        .await;
        if outcome.is_ok() || matches!(outcome, Err(QueueError::BudgetUnavailable(_))) {
            tx.commit().await?;
        }
        outcome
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
        self.claim_prepared(context, allowed_team_ids, None, &RawClaim)
            .await
    }

    /// The HTTP path assembles its envelope and writes both prompt receipts
    /// inside the claim. A failure must leave the original queue entry intact.
    pub(crate) async fn claim_prepared<P: PrepareClaim>(
        &self,
        context: &ClaimContext,
        allowed_team_ids: Option<&[Uuid]>,
        credential: Option<&Credential>,
        prepare: &P,
    ) -> Result<Option<P::Output>, QueueError> {
        if self.config.recover_expired_before_claim {
            self.recover_expired(context.now).await?;
        }
        if context.available_slots == 0
            || context.allowed_project_ids.is_empty()
            || context.supported_kinds.is_empty()
        {
            return Ok(None);
        }
        ClaimScan::run(&context.allowed_project_ids, |mut scan| async move {
            let result = self
                .claim_once(context, allowed_team_ids, credential, &mut scan, prepare)
                .await;
            (scan, result)
        })
        .await
    }

    #[allow(clippy::too_many_lines)]
    async fn claim_once<P: PrepareClaim>(
        &self,
        context: &ClaimContext,
        allowed_team_ids: Option<&[Uuid]>,
        credential: Option<&Credential>,
        scan: &mut ClaimScan,
        prepare: &P,
    ) -> Result<ClaimAttempt<P::Output>, QueueError> {
        let allowed_projects = &context.allowed_project_ids;
        let mut tx = self.pool.begin().await?;
        let Some(slot) = WorkerSlot::lock(
            &mut tx,
            context.worker_id,
            credential.map_or(context.now, Credential::now),
            &self.config,
        )
        .await?
        else {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        };
        let supported_kinds: Vec<String> = context
            .supported_kinds
            .iter()
            .filter(|kind| slot.supports(kind.as_str()))
            .map(|kind| kind.as_str().to_owned())
            .collect();
        if supported_kinds.is_empty() {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        }
        let offered_models =
            crate::model_defaults::availability::worker_offered_models(&slot.capabilities);

        let heartbeat_threshold = context
            .now
            .checked_sub(self.config.worker_offline_after)
            .unwrap_or(context.now);
        let eligible = crate::escalation::ELIGIBLE_WORKER;
        let tags = crate::escalation::TASK_WORKER_TAGS;
        let candidate_base = concat!(
            "SELECT c.id FROM worker_commands c ",
            "JOIN tasks t ON t.id = c.task_id AND t.deleted_at IS NULL ",
            "WHERE c.status = 'queued' ",
            "AND c.dependency_deferred_at IS NULL ",
            "AND c.project_id = ANY($1) ",
            "AND c.kind = ANY($2) ",
            "AND ($6::uuid[] IS NULL OR (t.team_id = ANY($6) AND (c.run_id IS NULL OR EXISTS (",
            " SELECT 1 FROM runs r WHERE r.id=c.run_id AND r.task_id=t.id ",
            " AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $6)))) ",
            "AND NOT (c.id = ANY($7::uuid[])) ",
            "AND t.pending_approver_id IS NULL ",
            // Only the original merge retry can recheck its own hold. The
            // locked evidence check below still has to verify both inputs.
            "AND NOT EXISTS (SELECT FROM task_evidence_holds h WHERE h.task_id=t.id ",
            " AND (c.kind<>'merge_run' OR h.merge_retry_run_id IS NULL ",
            "      OR h.merge_retry_run_id IS DISTINCT FROM c.run_id)) ",
            "AND EXISTS (SELECT 1 FROM projects p WHERE p.id = c.project_id AND p.status = 'active' AND p.deleted_at IS NULL) ",
            "AND NOT EXISTS (SELECT 1 FROM project_loops pl WHERE pl.project_id = c.project_id ",
            " AND (pl.state <> 'active' OR pl.only_generation_job_id IS NOT NULL OR pl.deadline_at <= $3 ",
            " OR (pl.only_task_id IS NOT NULL AND (pl.only_task_id <> t.id ",
            " OR t.kind <> 'implementation' OR COALESCE(t.role_key, 'programmer') NOT IN ('programmer','qa') ",
            " OR pl.deadline_at IS NULL OR pl.deadline_at <= $3)))) ",
            "AND NOT EXISTS (SELECT 1 FROM project_schedules ps WHERE ps.project_id = c.project_id AND ps.enabled AND NOT atrium_schedule_open(ps.timezone, ps.windows, ps.manual_override_until, $3)) ",
            // Task dependencies: every dependency must resolve to a non-deleted `done` task.
            // Missing, soft-deleted, cancelled, blocked or otherwise non-done prerequisites hold
            // the dependent task back (old AgentAtrium claim predicate semantics).
            "AND NOT EXISTS (SELECT FROM open_task_dependencies d WHERE d.task_id=c.task_id) ",
        );
        // A pending escalation waits for a compatible worker while one exists. If
        // every such worker disappears, allow ordinary dispatch to invalidate it.
        let candidate_sql = format!(
            "{candidate_base} {CANDIDATE_AGENT_CAPACITY_SQL}
             AND (c.kind <> 'run_task' OR EXISTS (
                 SELECT 1 FROM workers w WHERE w.id = $5 AND {tags}))
             AND (NOT (c.payload ? 'verification_settings' OR c.payload ? 'verify_existing_sha')
                  OR EXISTS (SELECT 1 FROM workers w WHERE w.id=$5 AND 'verify-existing-v1'=ANY(w.capability_tags)))
             AND (c.kind <> 'run_task' OR NOT EXISTS (
               SELECT 1 FROM task_escalations te
               WHERE te.task_id = c.task_id AND te.escalated_run_id IS NULL
                 AND te.retry_command_id = c.id AND te.retry_revision = t.revision
                 AND te.invalidated_at IS NULL
                 AND EXISTS (SELECT 1 FROM workers w WHERE {eligible} AND {tags}
                   AND w.capabilities->'opencode'->'models' @> jsonb_build_array(te.to_model))
                 AND NOT EXISTS (SELECT 1 FROM workers w WHERE w.id = $5 AND {eligible}
                   AND w.capabilities->'opencode'->'models' @> jsonb_build_array(te.to_model))))
             ORDER BY c.priority DESC, c.created_at ASC, c.id ASC \
             FOR UPDATE OF c SKIP LOCKED LIMIT 1"
        );
        let candidate: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(candidate_sql))
            .bind(allowed_projects)
            .bind(&supported_kinds)
            .bind(context.now)
            .bind(heartbeat_threshold)
            .bind(context.worker_id)
            .bind(allowed_team_ids)
            .bind(scan.examined())
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(command_id) = candidate else {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Empty);
        };
        scan.selected(&mut tx, command_id).await?;
        let locked = lock_command_in_tx(&mut tx, command_id, self.config.lease_ttl)
            .await?
            .ok_or(QueueError::Internal("command reload"))?;
        let record_task_id = locked
            .record
            .task_id
            .ok_or(QueueError::CorruptRow("command task"))?;
        // A merge must observe the same project settings that authorized
        // it. Both kinds take command -> project -> task -> run, matching
        // completion, cancellation and budget reconciliation.
        let project = locked.record.project_id;
        if allowed_projects.len() > 1 {
            if !try_lock_claim_rows(&mut tx, project, record_task_id, locked.record.run_id).await? {
                tx.rollback().await?;
                return Ok(ClaimAttempt::Stale);
            }
        } else {
            crate::budgets::gate::lock_project_budget_serialization_in_tx(&mut tx, project).await?;
        }
        let Some(task) = lock_task_in_tx(&mut tx, record_task_id).await? else {
            cancel_stale_queued_command(&mut tx, command_id, "task_missing", context.now).await?;
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        };
        // The candidate query locked the command only. A task move may have
        // committed while this transaction was waiting for the task row.
        if allowed_team_ids.is_some_and(|ids| task.team_id.is_none_or(|id| !ids.contains(&id))) {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Stale);
        }
        let gating_row = sqlx::query(
            "SELECT p.status FROM projects p \
             WHERE p.id = $1 AND p.deleted_at IS NULL",
        )
        .bind(locked.record.project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let scope_task = (task.kind.as_str() == "implementation"
            && matches!(task.role_key.as_deref(), None | Some("programmer" | "qa")))
        .then_some(record_task_id);
        let dispatch = ClaimTarget::Task(scope_task);
        if let Some(credential) = credential
            && !dispatch
                .authorized(&mut tx, credential, project, Check::Observe)
                .await?
        {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Stale);
        }
        if let Some(row) = gating_row {
            let project_status: String = row.try_get("status")?;
            if project_status != "active"
                || !super::tx::loop_permits_claim_in_tx(
                    &mut tx,
                    locked.record.project_id,
                    scope_task,
                    context.now,
                )
                .await?
            {
                tx.rollback().await?;
                return Ok(ClaimAttempt::Stale);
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
        // A human's approval of a design finishes the review. It can never
        // authorize merging the design branch, even for an old command.
        if locked.record.kind == CommandKind::MergeRun && !task.kind.automerge_permitted() {
            merge::retire(
                &mut tx,
                &task,
                command_id,
                merge::Rejection::Forbidden,
                context.now,
            )
            .await?;
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        }
        // Before the draft guard, Capture could publish a normal run_task
        // alongside a Studio study. Retire that command and release its
        // reservation before handing any inputs to a worker.
        if locked.record.kind == CommandKind::RunTask
            && super::tx::backs_study(&mut tx, &task).await?
        {
            cancel_stale_queued_command(&mut tx, command_id, "design_study", context.now).await?;
            if task.status == TaskStatus::Ready {
                transition_task_in_tx(
                    &mut tx,
                    &TaskTransitionInput {
                        task_id: task.id,
                        expected_status: Some(task.status),
                        expected_revision: Some(task.revision),
                        to: TaskStatus::Backlog,
                        reason: Some("design_study".to_owned()),
                        attempt_budget: None,
                        actor: QueueActor::System,
                        now: context.now,
                    },
                )
                .await?;
            }
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        }
        if !crate::queue::dependencies::task_dependencies_satisfied(tx.as_mut(), task.id).await? {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Stale);
        }
        // Check before allocating a lease, a run or an attempt. Never let a
        // missing reference at the front of the queue starve another task.
        if task.pending_approver_id.is_some() {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Stale);
        }
        let evidence = evidence::check(
            &mut tx,
            self.config.artifact_store.as_ref(),
            &task,
            locked.record.run_id,
            context.now,
        )
        .await?;
        if evidence.reason().is_some() {
            if let Some(id) = locked.record.run_id {
                evidence
                    .reconcile_review(&mut tx, &task, id, context.now)
                    .await?;
                let guard = evidence.guard();
                if !evidence::Guard::all_available(guard.as_slice(), || {
                    credential.map_or_else(|| self.config.current(context.now), Credential::now)
                })
                .await?
                {
                    tx.rollback().await?;
                    return Ok(ClaimAttempt::Stale);
                }
            }
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        }

        let lease_id = Uuid::now_v7();
        let lease_token = generate_session_token()?;
        let lease_token_hash = hash_secret(&lease_token);
        let lease_expires_at = context
            .now
            .checked_add(self.config.lease_ttl)
            .ok_or(QueueError::Internal("lease expiry"))?;

        let (command, run, valid_until) = match locked.record.kind {
            CommandKind::RunTask => {
                if let Some(head) = locked.record.payload.get("verify_existing_sha")
                    && (!head
                        .as_str()
                        .is_some_and(atrium_contracts::worker::is_full_commit_sha)
                        || locked.record.payload["ready_revision"].as_u64() != Some(task.revision)
                        || super::tx::eligible_existing_settings(&mut tx, &task, context.now)
                            .await?
                            .is_none_or(|settings| {
                                locked.record.payload["verification_settings"] != settings
                            }))
                {
                    cancel_stale_queued_command(
                        &mut tx,
                        command_id,
                        "verify_existing_changed",
                        context.now,
                    )
                    .await?;
                    if task.status == TaskStatus::Ready {
                        transition_task_in_tx(
                            &mut tx,
                            &TaskTransitionInput {
                                task_id: task.id,
                                expected_status: Some(task.status),
                                expected_revision: Some(task.revision),
                                to: TaskStatus::Blocked,
                                reason: Some("verify_existing_changed".to_owned()),
                                attempt_budget: None,
                                actor: QueueActor::System,
                                now: context.now,
                            },
                        )
                        .await?;
                    }
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                }
                if task.status != TaskStatus::Ready {
                    cancel_stale_queued_command(&mut tx, command_id, "task_not_ready", context.now)
                        .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                }
                let hold = match super::tx::recheck_run_admission_in_tx(&mut tx, &task, context.now)
                    .await
                {
                    Ok(Some(hold)) => hold,
                    Ok(None) => {
                        cancel_stale_queued_command(
                            &mut tx,
                            command_id,
                            "reservation_missing_or_expired",
                            context.now,
                        )
                        .await?;
                        tx.commit().await?;
                        return Ok(ClaimAttempt::Stale);
                    }
                    Err(QueueError::BudgetUnavailable(_)) => {
                        tx.commit().await?;
                        return Ok(ClaimAttempt::Stale);
                    }
                    Err(error) => return Err(error),
                };
                let assignment = assign_agent_for_task_in_tx(&mut tx, &task, context.now).await?;
                let Some((agent_id, temporary_agent_id)) = assignment.columns() else {
                    tx.rollback().await?;
                    return Ok(ClaimAttempt::Stale);
                };

                // Resolve both the task-role agent model and the independent reviewer model
                // before spending any attempt or creating a run. Missing configuration fails
                // closed; a worker that does not advertise a required model leaves only this
                // task paused while other queued work continues.
                let role_key = task
                    .role_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|key| !key.is_empty())
                    .unwrap_or(atrium_core::roles::DEFAULT_TASK_ROLE_KEY);
                let (agent_scope, agent) = crate::model_defaults::resolve_claim_phase_in(
                    tx.as_mut(),
                    task.project_id,
                    task.team_id,
                    role_key,
                    agent_id,
                    false,
                )
                .await?;
                let (reviewer_scope, reviewer) = crate::model_defaults::resolve_claim_phase_in(
                    tx.as_mut(),
                    task.project_id,
                    task.team_id,
                    atrium_core::roles::REVIEWER_ROLE_KEY,
                    agent_id,
                    true,
                )
                .await?;
                let reviewer_model = reviewer.as_ref().and_then(EffectiveModel::full_reference);
                // Decide which implementation will actually run before checking the
                // catalog. A paused retry must keep its original reservation and revision.
                let base_model = agent.as_ref().and_then(EffectiveModel::full_reference);
                let pending_escalation = crate::escalation::dispatch_target_in_tx(
                    &mut tx,
                    &task,
                    command_id,
                    context,
                    base_model.as_deref(),
                    &self.config,
                )
                .await?;
                // A missing prescribed model is distinct from a resolved worker default.
                let selections = crate::model_defaults::availability::check_requirements(
                    offered_models.as_deref(),
                    agent,
                    reviewer,
                    pending_escalation
                        .as_ref()
                        .map(|pending| pending.to_model.as_str()),
                );
                let (agent_selection, reviewer_selection) = match selections {
                    Ok(pair) => pair,
                    Err((reason, required)) => {
                        let (scope, role_key) = if reason.is_reviewer() {
                            (&reviewer_scope, atrium_core::roles::REVIEWER_ROLE_KEY)
                        } else {
                            (&agent_scope, role_key)
                        };
                        crate::model_defaults::availability::record_model_pause_in_tx(
                            &mut tx,
                            &crate::model_defaults::availability::ModelPauseInput {
                                project_id: task.project_id,
                                task_id: task.id,
                                task_title: &task.title,
                                command_id,
                                worker_id: context.worker_id,
                                worker_name: &slot.name,
                                team_id: scope.team_id,
                                agent_id: scope.agent_id,
                                role_key,
                                required_model: required.as_deref(),
                                reviewer_model: reviewer_model.as_deref(),
                                reason,
                            },
                            context.now,
                        )
                        .await?;
                        tx.commit().await?;
                        return Ok(ClaimAttempt::Stale);
                    }
                };
                let (agent_model, agent_model_source) = match &pending_escalation {
                    Some(pending) => (Some(pending.to_model.clone()), "escalation"),
                    None => (base_model, agent_selection.source.as_str()),
                };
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

                let attempt_number: i32 = sqlx::query_scalar(
                    "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM runs WHERE task_id = $1",
                )
                .bind(task.id)
                .fetch_one(tx.as_mut())
                .await?;
                let run_id = Uuid::now_v7();
                let applied_escalation = pending_escalation.is_some();
                let (
                    escalation_reason,
                    escalation_failure_reason,
                    escalation_hypothesis,
                    escalation_model,
                    escalation_estimated_cost_micros,
                    escalation_trigger_run_id,
                ) = if let Some(pending) = pending_escalation {
                    let cost_i64 = i64::try_from(pending.estimated_cost_micros)
                        .map_err(|_| QueueError::Internal("escalation cost"))?;
                    // Persist the revalidated estimate so the durable escalation row, the
                    // triggering run and the escalated run all display the amount actually
                    // reserved (for example after the policy estimate was increased).
                    sqlx::query(
                        "UPDATE task_escalations SET estimated_cost_micros = $2 \
                             WHERE task_id = $1 AND escalated_run_id IS NULL \
                               AND invalidated_at IS NULL",
                    )
                    .bind(task.id)
                    .bind(cost_i64)
                    .execute(tx.as_mut())
                    .await?;
                    let revised: Option<i64> = sqlx::query_scalar(
                            "UPDATE runs SET escalation_estimated_cost_micros=$2,
                             revision=revision+1, updated_at=$3 WHERE id=$1
                             AND escalation_estimated_cost_micros IS DISTINCT FROM $2 RETURNING revision",
                        ).bind(pending.trigger_run_id).bind(cost_i64).bind(context.now)
                            .fetch_optional(tx.as_mut()).await?;
                    if let Some(revision) = revised {
                        crate::runs::evidence::append_run_event_in_tx(
                            &mut tx,
                            task.project_id,
                            task.id,
                            pending.trigger_run_id,
                            Some(context.worker_id),
                            "run.escalation_revalidated",
                            json!({"estimated_cost_micros": cost_i64, "escalation_id":pending.id}),
                            QueueActor::Worker(context.worker_id),
                            context.now,
                            Some(
                                u64::try_from(revision)
                                    .map_err(|_| QueueError::CorruptRow("run revision"))?,
                            ),
                        )
                        .await?;
                    }
                    (
                        Some(pending.reason),
                        Some(pending.failure_reason),
                        Some(pending.hypothesis),
                        Some(pending.to_model),
                        Some(cost_i64),
                        Some(pending.trigger_run_id),
                    )
                } else {
                    (None, None, None, None, None, None)
                };
                let insert_run_sql = format!(
                    "INSERT INTO runs (id, task_id, attempt_number, worker_id, agent_id, \
                     temporary_agent_id, status, \
                     escalation_reason, escalation_failure_reason, escalation_hypothesis, \
                     escalation_model, escalation_estimated_cost_micros, escalation_trigger_run_id, \
                     started_at, created_at, updated_at, \
                     agent_model, agent_model_source, agent_team_id, reviewer_model, \
                     reviewer_model_source, reviewer_agent_id, reviewer_team_id, \
                     dispatched_model, dispatched_reviewer_model, design_review_sha256, capture_review_sha256) \
                     VALUES ($1, $2, $3, $4, $5, $6, 'starting', $7, $8, $9, $10, $11, $12, \
                             $13, $13, $13, $14, $15, $16, $17, $18, $19, $20, $14, $17, $21, $22) \
                     RETURNING {RUN_COLUMNS}"
                );
                let run_row = sqlx::query(sqlx::AssertSqlSafe(insert_run_sql))
                    .bind(run_id)
                    .bind(task.id)
                    .bind(attempt_number)
                    .bind(context.worker_id)
                    .bind(agent_id)
                    .bind(temporary_agent_id)
                    .bind(escalation_reason)
                    .bind(escalation_failure_reason)
                    .bind(escalation_hypothesis)
                    .bind(escalation_model)
                    .bind(escalation_estimated_cost_micros)
                    .bind(escalation_trigger_run_id)
                    .bind(context.now)
                    .bind(agent_model.as_deref())
                    .bind(agent_model_source)
                    .bind(agent_scope.team_id)
                    .bind(reviewer_model.as_deref())
                    .bind(reviewer_selection.source.as_str())
                    .bind(reviewer_scope.agent_id)
                    .bind(reviewer_scope.team_id)
                    .bind(evidence.design().map(|proof| &proof.hash))
                    .bind(evidence.capture_hash())
                    .fetch_one(tx.as_mut())
                    .await?;
                let run = map_run_row(&run_row)?;
                crate::budgets::ai::bind_run_reservation_to_run_in_tx(
                    &mut tx,
                    task.project_id,
                    task.id,
                    task.revision,
                    run.id,
                    escalation_estimated_cost_micros,
                    context.now,
                )
                .await
                .map_err(QueueError::from)?
                .ok_or(QueueError::Internal("run reservation lost before binding"))?;
                if applied_escalation {
                    let updated = sqlx::query(
                        "UPDATE task_escalations SET escalated_run_id = $2 \
                         WHERE task_id = $1 AND escalated_run_id IS NULL \
                           AND invalidated_at IS NULL",
                    )
                    .bind(task.id)
                    .bind(run.id)
                    .execute(tx.as_mut())
                    .await?;
                    if updated.rows_affected() != 1 {
                        return Err(QueueError::Internal("escalation consume race"));
                    }
                }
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
                        "escalation_model": run.escalation_model.clone(),
                        "escalation_reason": run.escalation_reason.clone(),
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
                cover_run_lease_in_tx(
                    &mut tx,
                    command.project_id,
                    task.id,
                    run.id,
                    "agent",
                    lease_expires_at,
                    context.now,
                )
                .await?;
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
                // Safe recovery: a compatible claim resolves any active pause for this command
                // after remediation without altering model configuration or spending extra
                // attempts.
                crate::model_defaults::availability::resolve_command_pauses_in_tx(
                    &mut tx,
                    command_id,
                    transition.actor.audit_actor(),
                    context.now,
                )
                .await?;
                let deadline = hold
                    .expires_at
                    .map_or(lease_expires_at, |end| end.min(lease_expires_at));
                (command, run, deadline)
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
                if !run.in_team_scope(&task, allowed_team_ids) {
                    tx.rollback().await?;
                    return Ok(ClaimAttempt::Stale);
                }
                if task.status == TaskStatus::Cancelled || run.status == RunStatus::Cancelled {
                    cancel_stale_queued_command(
                        &mut tx,
                        command_id,
                        "merge_cancelled",
                        context.now,
                    )
                    .await?;
                    tx.commit().await?;
                    return Ok(ClaimAttempt::Stale);
                }
                if let Some((head, settings)) =
                    crate::queue::tx::existing_verification(&mut tx, run_id).await?
                {
                    let (approved, branch, check): (bool, String, Option<String>) = sqlx::query_as(
                        "SELECT EXISTS(SELECT 1 FROM review_decisions d
                          WHERE d.run_id=$1 AND d.source='human' AND d.verdict='approve'
                          AND d.policy_snapshot->>'approved_head'=$2
                          AND d.policy_snapshot->>'verification_settings'=$4
                          AND d.policy_snapshot->>'approved_base'=$5
                          AND d.policy_snapshot->>'default_branch'=p.default_branch),
                         p.default_branch, p.verify_command FROM projects p WHERE p.id=$3",
                    )
                    .bind(run_id)
                    .bind(&head)
                    .bind(task.project_id)
                    .bind(&settings)
                    .bind(run.base_commit.as_deref())
                    .fetch_one(tx.as_mut())
                    .await?;
                    if !approved
                        || super::tx::verification_settings(&branch, check.as_deref()).as_ref()
                            != Some(&settings)
                        || locked.record.payload["verification_settings"] != settings
                        || run.head_commit.as_ref() != Some(&head)
                        || run.base_branch.as_ref() != Some(&branch)
                        || run.branch_name.as_deref() != Some(&format!("atrium/task-{}", task.id))
                        || run.status != RunStatus::Running
                        || task.status != TaskStatus::Review
                    {
                        // A stale high-priority merge would otherwise be selected
                        // forever, starving unrelated valid commands on this worker.
                        merge::retire(
                            &mut tx,
                            &task,
                            command_id,
                            merge::Rejection::VerificationChanged,
                            context.now,
                        )
                        .await?;
                        tx.commit().await?;
                        return Ok(ClaimAttempt::Stale);
                    }
                }
                // This hold is separate from missing files. Clear it only in
                // the transaction that can actually publish the verified lease.
                let run = if run.merge_evidence_held_at.is_some() {
                    evidence::set_merge_hold(&mut tx, &task, run_id, false, context.now)
                        .await?
                        .ok_or(QueueError::MergeStarted)?
                } else {
                    run
                };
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
                (command, run, lease_expires_at)
            }
        };
        let valid_until = evidence
            .expires_at()
            .map_or(valid_until, |end| end.min(valid_until));
        let claim = ClaimedCommand {
            attempt: command.attempt,
            command,
            lease_id,
            lease_token,
            lease_expires_at,
            run: Some(run),
            design_references: evidence
                .design()
                .filter(|_| locked.record.kind == CommandKind::RunTask)
                .map(|proof| atrium_core::design::handoff_reference_lines(&proof.references)),
        };
        let inputs = ClaimInputs {
            claim,
            teams: allowed_team_ids,
            evidence: &evidence,
        };
        let response = prepare.prepare(&mut tx, inputs).await?;
        match evidence.verify_files().await {
            Ok(()) => {}
            Err(QueueError::Conflict(_)) => {
                tx.rollback().await?;
                return Ok(ClaimAttempt::Stale);
            }
            Err(error) => return Err(error),
        }
        if !dispatch
            .permitted(
                &mut tx,
                &slot,
                credential,
                project,
                context.now,
                valid_until,
            )
            .await?
        {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Stale);
        }
        tx.commit().await?;
        Ok(ClaimAttempt::Claimed(Box::new(response)))
    }

    /// Renews an active lease owned by the worker; expired/mismatched leases return
    /// [`QueueError::LeaseLost`].
    ///
    /// # Errors
    ///
    /// Returns validation/lease-lost or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn renew_lease(
        &self,
        request: &RenewLeaseRequest,
    ) -> Result<LeaseRenewal, QueueError> {
        self.renew_lease_with_phase(request, None).await
    }

    /// Renews one lease while authorizing the model phase about to launch.
    ///
    /// `phase` is `Some("agent")` or `Some("reviewer")` from the worker pre-phase checkpoint; the
    /// run reservation must cover that phase (`phase = 'run'` or the dedicated phase row). When
    /// omitted, legacy heartbeat renewal still requires an active run reservation usable by the
    /// agent phase.
    ///
    /// # Errors
    ///
    /// Returns lease-lost, validation or storage errors.
    pub async fn renew_lease_with_phase(
        &self,
        request: &RenewLeaseRequest,
        phase: Option<&str>,
    ) -> Result<LeaseRenewal, QueueError> {
        self.renew_delivery(request, phase, Delivery::Internal(request.now))
            .await
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) async fn renew_delivery(
        &self,
        request: &RenewLeaseRequest,
        phase: Option<&str>,
        delivery: Delivery<'_>,
    ) -> Result<LeaseRenewal, QueueError> {
        if request.lease_token.trim().is_empty() {
            return Err(QueueError::LeaseLost);
        }
        let mut tx = self.pool.begin().await?;
        let locked =
            CommandLeaseRow::lock(&mut tx, request.command_id, self.config.lease_ttl).await?;
        locked.prove(request.worker_id, request.lease_id, &request.lease_token)?;
        let now = locked
            .authorize(&mut tx, delivery, &["worker:lease"], Check::Observe)
            .await?;
        if !locked.active(now) {
            // Release FOR UPDATE before reporting lease loss. A rollback queued
            // on drop can leave the command invisible to an immediate SKIP LOCKED sweep.
            tx.rollback().await?;
            return Err(QueueError::LeaseLost);
        }
        let expires_at = self.config.renewed_lease_expiry(now, request.extend_ms)?;
        let funding = renewal::Funding::load(&mut tx, &locked, phase).await?;
        let evidence = funding
            .check_evidence(
                &mut tx,
                &locked,
                self.config.artifact_store.as_ref(),
                delivery,
            )
            .await?;
        let hold = funding.hold(&mut tx, &locked, delivery.now()).await?;
        let Some(hold) = hold.filter(|_| evidence.reason().is_none()) else {
            // An authorized denial can persist an evidence hold and the
            // release of expired capacity. Never issue a new admission here.
            locked
                .authorize(&mut tx, delivery, &["worker:lease"], Check::Delivery)
                .await?;
            tx.commit().await?;
            return Err(QueueError::LeaseLost);
        };
        // Keep the original reservation locks while tentatively extending
        // both deadlines. On expiry, undo only the extensions and release
        // the original expired rows in this very request.
        let mut renewal = tx.begin().await?;
        funding
            .cover(&mut renewal, &locked, expires_at, now)
            .await?;
        let updated = sqlx::query(
            "UPDATE worker_commands SET lease_expires_at = $1, updated_at = $2 \
             WHERE id = $3 AND status IN ('claimed', 'running') AND lease_id = $4 AND worker_id = $5",
        )
            .bind(expires_at)
            .bind(now)
            .bind(request.command_id)
            .bind(request.lease_id)
            .bind(request.worker_id)
            .execute(renewal.as_mut())
            .await?;
        evidence
            .verify_files()
            .await
            .map_err(|_| QueueError::LeaseLost)?;
        let checked = locked
            .authorize(&mut renewal, delivery, &["worker:lease"], Check::Delivery)
            .await?;
        if hold.expires_at.is_some_and(|end| end <= checked) {
            renewal.rollback().await?;
            funding.hold(&mut tx, &locked, checked).await?;
            locked
                .authorize(&mut tx, delivery, &["worker:lease"], Check::Delivery)
                .await?;
            tx.commit().await?;
            return Err(QueueError::LeaseLost);
        }
        if updated.rows_affected() != 1
            || !locked.active(checked)
            || checked >= expires_at
            || evidence.ensure_current(checked).is_err()
        {
            return Err(QueueError::LeaseLost);
        }
        renewal.commit().await?;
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
        let locked = lock_command_in_tx(&mut tx, request.command_id, self.config.lease_ttl)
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
        // Keep ownership locked while discarding a tentative retry. A second
        // pass can refund and hold the task without publishing a stale audit.
        for _ in 0..2 {
            let mut effects = tx.begin().await?;
            let recovered = Box::pin(expire_command_in_tx(
                &mut effects,
                self.config.artifact_store.as_ref(),
                &locked,
                FailureReason::LeaseLost,
                QueueActor::Worker(request.worker_id),
                self.config.current(request.now),
            ))
            .await?
            .ok_or(QueueError::LeaseLost)?;
            if !evidence::Guard::all_available(recovered.guard.as_slice(), || {
                self.config.current(request.now)
            })
            .await?
            {
                effects.rollback().await?;
                continue;
            }
            if !lease_is_valid(
                &locked,
                request.worker_id,
                request.lease_id,
                &request.lease_token,
                self.config.current(request.now),
            ) {
                return Err(QueueError::LeaseLost);
            }
            effects.commit().await?;
            tx.commit().await?;
            return Ok(RecoveryReport {
                recovered_commands: vec![recovered.outcome],
                workers_marked_offline: Vec::new(),
            });
        }
        Err(QueueError::Conflict(
            "Task evidence changed during lease release.",
        ))
    }

    /// Idempotently sweeps expired leases and stale workers.
    ///
    /// Each expired command is locked with `FOR UPDATE SKIP LOCKED`, marked failed with an
    /// infrastructure classification, its run transitioned to `Failed` with
    /// [`FailureReason::LeaseExpired`], the task moved through the core attempt budget (refunding
    /// the claimed agent attempt and spending the infrastructure budget) and a fresh command
    /// enqueued when the task returns to `Ready` in an active project. Archived projects
    /// retain the refund without a retry; an uncertain merge requires reconciliation.
    /// Repeated/concurrent sweeps are safe and never
    /// duplicate transitions or events. A command with a long legacy deadline loses ownership
    /// after a full TTL without its own renewal, even while the worker serves other commands.
    ///
    /// # Errors
    ///
    /// Returns database/internal errors.
    pub async fn recover_expired(&self, now: OffsetDateTime) -> Result<RecoveryReport, QueueError> {
        let stale_after = now
            .checked_sub(self.config.worker_offline_after)
            .ok_or(QueueError::Internal("worker offline threshold"))?;
        Ok(RecoveryReport {
            recovered_commands: self.recover_leases(now).await?,
            workers_marked_offline: self.mark_stale_workers_offline(now, stale_after).await?,
        })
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
             WHERE id IN (SELECT id FROM workers WHERE status <> 'offline' AND revoked_at IS NULL \
               AND COALESCE(last_heartbeat_at, registered_at) <= $2 FOR UPDATE SKIP LOCKED) \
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
    pub async fn append_worker_events(
        &self,
        request: &AppendWorkerEventsRequest,
    ) -> Result<EventBatchAck, QueueError> {
        self.append_delivery(request, Delivery::Internal(request.now))
            .await
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) async fn append_delivery(
        &self,
        request: &AppendWorkerEventsRequest,
        delivery: Delivery<'_>,
    ) -> Result<EventBatchAck, QueueError> {
        use super::delivery::EVENT_SCOPES as SCOPES;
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
        let locked =
            CommandLeaseRow::lock(&mut tx, request.command_id, self.config.lease_ttl).await?;
        locked.prove(request.worker_id, request.lease_id, &request.lease_token)?;
        let now = locked
            .authorize(&mut tx, delivery, SCOPES, Check::Observe)
            .await?;
        if !locked.active(now) {
            return Err(QueueError::LeaseLost);
        }
        let resource = locked.event_resource(&mut tx).await?;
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
            let event = NewEvent::new(
                event_type,
                Some(locked.project_id),
                QueueActor::Worker(request.worker_id),
                payload,
                occurred_at,
            )
            .with_links(locked.task_id, locked.run_id, Some(request.worker_id))
            .with_worker_command(locked.id, worker_seq)
            .with_resource(resource.0, &resource.1, None)
            .with_dedupe_key(format!("worker_event:{}:{worker_seq}", locked.id));
            append_event_in_tx(&mut tx, &event).await?;
            appended += 1;
            stored_max = worker_seq;
        }
        // Transition `starting -> running` when the worker reports first execution (`run.started`)
        // instead of waiting for the completion transaction. Completion/recovery paths still
        // accept `starting` as a fallback when no start event was delivered.
        if saw_run_started
            && matches!(locked.kind, Kind::Task(_))
            && let Some(run_id) = locked.run_id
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
                    now,
                },
            )
            .await?;
        }
        sqlx::query("UPDATE worker_commands SET updated_at = $1 WHERE id = $2")
            .bind(now)
            .bind(request.command_id)
            .execute(tx.as_mut())
            .await?;
        let checked = locked
            .authorize(&mut tx, delivery, SCOPES, Check::Delivery)
            .await?;
        if !locked.active(checked) {
            return Err(QueueError::LeaseLost);
        }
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
    pub async fn complete_command(
        &self,
        request: &CompleteCommandRequest,
        hook: &dyn CommandCompletionHook,
    ) -> Result<CompletionOutcome, QueueError> {
        self.complete_delivery(request, hook, Delivery::Internal(request.now))
            .await
    }

    fn normalize_result(request: &CompleteCommandRequest) -> Result<Value, QueueError> {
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
        let raw_result = sanitize_runtime_model_evidence(raw_result);
        normalize_json_value(&raw_result, MAX_RESULT_BYTES)
    }

    pub(crate) async fn complete_delivery(
        &self,
        request: &CompleteCommandRequest,
        hook: &dyn CommandCompletionHook,
        delivery: Delivery<'_>,
    ) -> Result<CompletionOutcome, QueueError> {
        const SCOPES: &[&str] = &["worker:result"];
        let mut stored_result = Self::normalize_result(request)?;
        let mut tx = self.pool.begin().await?;
        let locked =
            CommandLeaseRow::lock(&mut tx, request.command_id, self.config.lease_ttl).await?;
        locked.prove(request.worker_id, request.lease_id, &request.lease_token)?;
        let now = locked
            .authorize(&mut tx, delivery, SCOPES, Check::Observe)
            .await?;
        if locked.status.is_terminal() && !locked.accepts_late_usage(now) {
            return locked.replay(&stored_result, now);
        }
        // Even a receipt with no session or a merge conflict can release a
        // reservation and immediately price a retry. Take the pricing lock
        // before any hook can touch the task, run or reservations.
        if locked.kind != Kind::Render {
            crate::budgets::gate::lock_project_budget_serialization_in_tx(
                &mut tx,
                locked.project_id,
            )
            .await?;
        }
        let now = delivery.now();
        if locked.active(now) {
            // A wait for a reservation, study, artifact or audit can outlast
            // the lease. Keep the command lock; discard *all* tentative
            // publication, retry and ledger effects before late accounting.
            let mut work = tx.begin().await?;
            let publication = publication::Publication {
                lease: &locked,
                delivery,
            };
            let (outcome, checked) = match locked.kind {
                Kind::Task(_) => {
                    Box::pin(self.complete_task_in_tx(
                        &mut work,
                        request,
                        hook,
                        stored_result,
                        now,
                        &publication,
                    ))
                    .await?
                }
                Kind::Generation | Kind::Render => {
                    Box::pin(publication.design(
                        &mut work,
                        self.config.artifact_store.as_ref(),
                        request,
                        stored_result,
                        now,
                    ))
                    .await?
                }
            };
            if locked.active(checked) {
                work.commit().await?;
                tx.commit().await?;
                return Ok(outcome);
            }
            work.rollback().await?;
            stored_result = outcome.stored_result;
        }
        let now = delivery.now();
        if locked.accepts_late_usage(now) {
            settle_late_command_usage(&mut tx, &locked, &stored_result, now).await?;
            locked
                .authorize(&mut tx, delivery, SCOPES, Check::Delivery)
                .await?;
            tx.commit().await?;
        }
        Err(QueueError::LeaseLost)
    }

    async fn complete_task_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        request: &CompleteCommandRequest,
        hook: &dyn CommandCompletionHook,
        stored_result: Value,
        now: OffsetDateTime,
        publication: &publication::Publication<'_>,
    ) -> Result<(CompletionOutcome, OffsetDateTime), QueueError> {
        let target_status = request.status.command_status();
        let update_sql = format!(
            "UPDATE worker_commands SET status = $1, result = $2, finished_at = $3, updated_at = $3 \
             WHERE id = $4 AND status IN ('claimed', 'running') \
               AND lease_id = $5 AND worker_id = $6 \
             RETURNING {COMMAND_COLUMNS}"
        );
        let Some(command_row) = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(target_status.as_str())
            .bind(Json(&stored_result))
            .bind(now)
            .bind(request.command_id)
            .bind(request.lease_id)
            .bind(request.worker_id)
            .fetch_optional(tx.as_mut())
            .await?
        else {
            return Err(QueueError::LeaseLost);
        };
        let updated_command = map_command_row(&command_row)?;
        let completed_task_id = updated_command
            .task_id
            .ok_or(QueueError::CorruptRow("command task"))?;
        let context = CompletionContext {
            queue_config: self.config.clone(),
            command_id: updated_command.id,
            project_id: updated_command.project_id,
            task_id: completed_task_id,
            run_id: updated_command.run_id,
            kind: updated_command.kind,
            status: request.status,
            attempt: updated_command.attempt,
            worker_id: updated_command.worker_id,
            idempotency_key: updated_command.idempotency_key.clone(),
            stored_result,
            recorded_at: now,
        };
        record_audit_in_tx(
            tx,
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
        let checked = publication.task(tx, hook, &context).await?;
        Ok((
            CompletionOutcome {
                command_id: updated_command.id,
                status: request.status,
                recorded_at: now,
                run_id: updated_command.run_id,
                replayed: false,
                stored_result: context.stored_result,
            },
            checked,
        ))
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
        builder.push(" AND deleted_at IS NULL AND kind <> 'design_study'");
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
///   a fresh `run_task` command is enqueued when the task returns to `Ready` and has its inputs.
///   Callers without access to the artifact store leave Design tasks for the supervisor.
/// - An orphan active run with no claimed/running command row is failed through the core run
///   state machine and reconciled with the same task/budget/enqueue rules.
///
/// The caller owns the transaction and must commit it together with audit/event rows.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`] for an unknown run/task, [`QueueError::Conflict`] when the
/// run is not active or holds an unexpired lease, or database/transition errors.
pub async fn recover_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<RunRecoveryOutcome, QueueError> {
    let locks = lock_run_action_in_tx(tx, run_id).await?;
    // This entry point has no artifact store and cannot fund a guarded retry.
    let recovered = recover_locked_run_in_tx(tx, None, &locks, actor, now).await?;
    Ok(recovered.outcome)
}

/// A pending completion can replace a builder command with a merge while
/// an operator is waiting. Use the same command-set recheck as cancellation
/// before inspecting revisions or classifying a run as orphaned.
pub(crate) struct RunActionLocks {
    pub task: TaskRecord,
    pub run: RunRecord,
    command: Option<LockedCommand>,
}

/// Keep the original file identities until the caller has written all
/// associated receipts, audit entries and events.
pub(crate) struct PendingRecovery<T> {
    pub outcome: T,
    pub guard: Option<evidence::Guard>,
}

pub(crate) async fn lock_run_action_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
) -> Result<RunActionLocks, QueueError> {
    let task_id = sqlx::query_scalar("SELECT task_id FROM runs WHERE id=$1")
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    let locks = super::tx::lock_cancellation_in_tx(tx, task_id).await?;
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .filter(|run| run.task_id == task_id)
        .ok_or(QueueError::NotFound("run"))?;
    let command_id = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE run_id=$1 AND status IN ('claimed','running')
         ORDER BY id ASC LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let command = if let Some(id) = command_id {
        if !locks.commands.contains(&id) {
            return Err(QueueError::Conflict("Run lease changed during recovery."));
        }
        Some(
            lock_command_in_tx(tx, id, DEFAULT_LEASE_TTL)
                .await?
                .filter(|c| c.record.project_id == locks.task.project_id)
                .ok_or(QueueError::Conflict("Run lease changed during recovery."))?,
        )
    } else {
        None
    };
    Ok(RunActionLocks {
        task: locks.task,
        run,
        command,
    })
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn recover_locked_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&crate::artifacts::ArtifactStore>,
    locks: &RunActionLocks,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<PendingRecovery<RunRecoveryOutcome>, QueueError> {
    let run = &locks.run;
    let run_id = run.id;
    if !matches!(run.status, RunStatus::Starting | RunStatus::Running) {
        return Err(QueueError::Conflict("Run is not active."));
    }
    let project_id = locks.task.project_id;
    let mut lease_was_expired = false;
    let mut new_command_id = None;
    let mut guard = None;
    let mut previous_worker_id = run.worker_id;
    if let Some(locked) = &locks.command {
        let Some(expires_at) = locked.deadline else {
            return Err(QueueError::Conflict("Run has an active lease."));
        };
        if expires_at > now {
            return Err(QueueError::Conflict("Run has an active lease."));
        }
        lease_was_expired = true;
        previous_worker_id = locked.record.worker_id.or(previous_worker_id);
        let recovered =
            expire_command_in_tx(tx, store, locked, FailureReason::LeaseExpired, actor, now)
                .await?
                .ok_or(QueueError::Conflict("Run lease changed during recovery."))?;
        new_command_id = recovered.outcome.new_command_id;
        guard = recovered.guard;
        // A merge retry is an unmetered reconciliation of an existing
        // approval. An explicit Ops request must still verify that approval.
        if locked.record.kind == CommandKind::MergeRun
            && new_command_id.is_some()
            && let Some(store) = store
        {
            let proof = evidence::check(tx, Some(store), &locks.task, Some(run_id), now).await?;
            if let Some(reason) = proof.reason() {
                return Err(QueueError::Conflict(reason));
            }
            guard = proof.guard();
        }
    } else {
        // A queued merge (including a retry after lease loss) is not an
        // orphaned implementation. Keep the original run for reconciliation.
        if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT FROM worker_commands WHERE run_id=$1 AND kind='merge_run'
             AND (claimed_at IS NOT NULL OR status IN ('queued','claimed','running')))",
        )
        .bind(run.id)
        .fetch_one(tx.as_mut())
        .await?
        {
            return Err(QueueError::Conflict(
                "Run has a pending or unresolved merge.",
            ));
        }
        crate::budgets::gate::release_reservations_for_scope_in_tx(
            tx,
            Some(run.task_id),
            Some(run.id),
            "expired",
            now,
        )
        .await?;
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
        {
            let mut task = locks.task.clone();
            if task.status == TaskStatus::Running {
                task = recover_running_task(tx, &task, FailureReason::LeaseExpired, actor, now)
                    .await?;
            }
            if task.status == TaskStatus::Ready {
                let proof = evidence::check(tx, store, &task, None, now).await?;
                if proof.reason().is_none() {
                    let enqueue = EnqueueRunTaskRequest {
                        task_id: task.id,
                        idempotency_key: None,
                        payload: json!({}),
                        priority: Some(task.priority),
                        actor,
                        now,
                    };
                    match enqueue_admitted_run_task_in_tx(tx, &enqueue).await {
                        Ok(outcome) => {
                            new_command_id = Some(outcome.command.id);
                            guard = proof.guard();
                        }
                        Err(QueueError::BudgetUnavailable(_)) => {}
                        Err(error) => return Err(error),
                    }
                }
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
    let outcome = RunRecoveryOutcome {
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
    };
    Ok(PendingRecovery { outcome, guard })
}

/// Revokes a worker registration and its bound agent token(s) inside the caller's transaction.
///
/// Sets `revoked_at` and `status = 'offline'` on the worker on first revoke and revokes every
/// still-active agent token bound to that worker so all worker routes are rejected immediately.
/// Outstanding updates fail in this transaction while the worker row remains locked.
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
    crate::updates::update_jobs::settle_revoked_in_tx(tx, worker_id, revoked_at).await?;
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
    let active_leases: i64 =
        sqlx::query_scalar("SELECT count(*) FROM live_worker_leases($2,$3) WHERE worker_id=$1")
            .bind(worker_id)
            .bind(now)
            .bind(DEFAULT_LEASE_TTL)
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

async fn settle_late_command_usage(
    tx: &mut Transaction<'_, Postgres>,
    record: &CommandLeaseRow,
    stored_result: &Value,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if record.kind == Kind::Generation {
        return crate::design::generation::settle_late_usage_in_tx(tx, record, stored_result, now)
            .await;
    }
    if record.kind != Kind::Task(CommandKind::RunTask) {
        return Ok(());
    }
    let Some(task_id) = record.task_id else {
        return Ok(());
    };
    crate::budgets::hook::settle_late_run_usage_in_tx(
        tx,
        record.project_id,
        task_id,
        record.run_id,
        stored_result,
        now,
        record.worker_id,
    )
    .await
    .map_err(QueueError::from)?;
    Ok(())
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
    let Some(expires_at) = locked.deadline else {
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

/// A claim can arrive just before the admission estimate expires. Both the
/// first lease and each renewal must retain the locked, unexpired capacity.
/// Preserve unbounded and later deadlines and never revive expired rows.
async fn cover_run_lease_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    phase: &str,
    expires_at: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    sqlx::query(
        "UPDATE budget_reservations SET expires_at = $1, updated_at = $2 \
         WHERE project_id = $3 AND task_id = $4 AND run_id = $5 AND status = 'active' \
           AND (phase = 'run' OR phase = $6) \
           AND expires_at IS NOT NULL AND expires_at > $2 AND expires_at < $1",
    )
    .bind(expires_at)
    .bind(now)
    .bind(project_id)
    .bind(task_id)
    .bind(run_id)
    .bind(phase)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

/// The command is already locked. Skipped rows stay eligible for a later poll.
async fn try_lock_claim_rows(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    task: Uuid,
    run: Option<Uuid>,
) -> Result<bool, QueueError> {
    let available: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM projects WHERE id=$1 FOR NO KEY UPDATE SKIP LOCKED")
            .bind(project)
            .fetch_optional(tx.as_mut())
            .await?;
    if available.is_none() {
        return Ok(false);
    }
    let available: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM tasks WHERE id=$1 FOR UPDATE SKIP LOCKED")
            .bind(task)
            .fetch_optional(tx.as_mut())
            .await?;
    if available.is_none() {
        return Ok(false);
    }
    if let Some(run) = run {
        return Ok(
            sqlx::query("SELECT id FROM runs WHERE id=$1 FOR UPDATE SKIP LOCKED")
                .bind(run)
                .fetch_optional(tx.as_mut())
                .await?
                .is_some(),
        );
    }
    Ok(true)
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
    if command.kind == CommandKind::RunTask && command.run_id.is_none() {
        crate::budgets::gate::release_reservations_for_scope_in_tx(
            tx,
            command.task_id,
            None,
            "cancelled",
            now,
        )
        .await?;
    }
    let skip = if reason == "reservation_missing_or_expired" {
        atrium_core::EscalationSkipReason::BudgetInsufficient
    } else {
        atrium_core::EscalationSkipReason::RetryLimitExhausted
    };
    super::tx::close_cancelled_retry(tx, &command, skip, QueueActor::System, now).await?;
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

fn offset_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(0)
}

/// Share the refund and retry decision between Ops and the lease sweep.
/// A pre-upgrade run on a Studio draft must finish recovery without
/// attempting the forbidden transition to Ready or stopping the sweep.
async fn recover_running_task(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    reason: FailureReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, QueueError> {
    let resolution = task.attempt_budget().apply_failure(reason, None);
    let (to, cause) = if super::tx::backs_study(tx, task).await? {
        (TaskStatus::Blocked, "design_study")
    } else {
        (
            resolution.next_status,
            resolution
                .block_reason
                .map_or(reason.as_str(), BlockReason::as_str),
        )
    };
    transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Running),
            expected_revision: Some(task.revision),
            to,
            reason: Some(cause.to_owned()),
            attempt_budget: Some(resolution.budget),
            actor,
            now,
        },
    )
    .await
}

#[allow(clippy::too_many_lines)]
async fn expire_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&crate::artifacts::ArtifactStore>,
    locked: &LockedCommand,
    reason: FailureReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<Option<PendingRecovery<RecoveredCommand>>, QueueError> {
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
         updated_at = $2, lease_token_hash = CASE WHEN kind = 'run_task' THEN lease_token_hash END \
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
    // Re-admission writes the budget. Two expirations in one project must
    // never both hold a shared lock while upgrading it to a writer.
    let active_project: bool = sqlx::query_scalar(
        "SELECT status='active' AND deleted_at IS NULL FROM projects WHERE id=$1 FOR NO KEY UPDATE",
    )
    .bind(command.project_id)
    .fetch_one(tx.as_mut())
    .await?;
    let command_task_id = command
        .task_id
        .ok_or(QueueError::CorruptRow("command task"))?;
    let locked_task = lock_task_in_tx(tx, command_task_id).await?;
    let locked_run = match command.run_id {
        Some(run_id) => lock_run_in_tx(tx, run_id).await?,
        None => None,
    };
    crate::budgets::gate::release_reservations_for_scope_in_tx(
        tx,
        command.task_id,
        command.run_id,
        "expired",
        now,
    )
    .await
    .map_err(QueueError::from)?;
    let mut task_status_out = None;
    let mut run_status_out = None;
    let mut new_command_id = None;
    let mut infrastructure_budget_exhausted = false;
    let mut studio_draft = false;
    let mut evidence_wait = None;
    let mut guard = None;
    let mut attempt_counters: Option<(u32, u32)> = None;
    // Persist an observable, clock-independent recovery measurement: how long after the
    // effective lease expiry this command was reconciled. A voluntary release before expiry
    // reports zero because the lease had not expired yet.
    let lease_expires_at = locked.deadline;
    let recovery_delay_ms = lease_expires_at.map_or(0, |expires_at| {
        i64::try_from((now - expires_at).whole_milliseconds())
            .unwrap_or(i64::MAX)
            .max(0)
    });
    let lease_expires_at_ms = lease_expires_at.map(offset_millis);
    let recovered_at_ms = offset_millis(now);

    match command.kind {
        CommandKind::RunTask => {
            if let Some(run) = locked_run {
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
            if let Some(task) = locked_task {
                if task.status == TaskStatus::Running {
                    let mut updated_task =
                        recover_running_task(tx, &task, reason, actor, now).await?;
                    studio_draft =
                        updated_task.needs_attention_reason.as_deref() == Some("design_study");
                    infrastructure_budget_exhausted = updated_task
                        .attempt_budget()
                        .is_infrastructure_budget_exhausted();
                    if active_project && updated_task.status == TaskStatus::Ready {
                        let proof = evidence::check(tx, store, &updated_task, None, now).await?;
                        evidence_wait = proof.reason();
                        if evidence_wait.is_none() {
                            guard = proof.guard();
                        }
                    }
                    if active_project
                        && updated_task.status == TaskStatus::Ready
                        && evidence_wait.is_none()
                    {
                        let enqueue = EnqueueRunTaskRequest {
                            task_id: updated_task.id,
                            idempotency_key: None,
                            // Re-admission restores a pin for this task with the new Ready
                            // revision. Copying an expired command would retain its stale one.
                            payload: if command.payload.get("verify_existing_sha").is_some() {
                                json!({})
                            } else {
                                command.payload.clone()
                            },
                            priority: Some(command.priority),
                            actor,
                            now,
                        };
                        match enqueue_admitted_run_task_in_tx(tx, &enqueue).await {
                            Ok(outcome) => new_command_id = Some(outcome.command.id),
                            Err(QueueError::BudgetUnavailable(_)) => {
                                if let Some(refreshed) =
                                    lock_task_in_tx(tx, updated_task.id).await?
                                {
                                    updated_task = refreshed;
                                }
                            }
                            Err(error) => return Err(error),
                        }
                    }
                    task_status_out = Some(updated_task.status);
                    attempt_counters =
                        Some((updated_task.attempts_used, updated_task.infra_attempts));
                } else {
                    // The task left Running while the worker still held the lease. The lost
                    // lease is still an infrastructure failure: refund the claimed agent
                    // attempt and record the infrastructure failure without changing the
                    // task's persisted status or scheduling a replacement command.
                    let resolution = task.attempt_budget().apply_failure(reason, None);
                    let updated_task =
                        crate::runs::failure::record_refunded_infrastructure_attempt_in_tx(
                            tx,
                            &task,
                            resolution.budget,
                            actor,
                            now,
                        )
                        .await?;
                    task_status_out = Some(updated_task.status);
                    attempt_counters =
                        Some((updated_task.attempts_used, updated_task.infra_attempts));
                }
            }
            if let Some(run_id) = command.run_id {
                let retry_scheduled = new_command_id.is_some();
                let (attempts_used, infra_attempts) = attempt_counters.unzip();
                let outcome = if retry_scheduled {
                    "auto_takeover"
                } else if studio_draft {
                    "design_study"
                } else if infrastructure_budget_exhausted {
                    "budget_blocked"
                } else if !active_project {
                    "project_archived"
                } else {
                    "no_action"
                };
                let event = NewEvent::new(
                    "run.event",
                    Some(command.project_id),
                    actor,
                    json!({
                        "run_id": run_id,
                        "event_type": "run.infrastructure_failure",
                        "failure_reason": reason.as_str(),
                        "failure_class": "infrastructure",
                        "outcome": outcome,
                        "infrastructure_budget_exhausted": infrastructure_budget_exhausted,
                        "attempts_used": attempts_used,
                        "infra_attempts": infra_attempts,
                        "lease_expires_at_ms": lease_expires_at_ms,
                        "recovered_at_ms": recovered_at_ms,
                        "recovery_delay_ms": recovery_delay_ms,
                        "next_command_id": new_command_id,
                        "task_status": task_status_out.map(TaskStatus::as_str),
                        "run_status": run_status_out.map(RunStatus::as_str),
                        "summary": "Worker lease was lost (connection lost), not a task failure.",
                        "next_step": if retry_scheduled {
                            "The worker connection was lost, not a task failure. The task was requeued automatically without consuming an attempt; a replacement command is queued and a worker will take over, and a late result from the old worker is ignored."
                        } else if studio_draft {
                            super::tx::STUDIO_DRAFT
                        } else if infrastructure_budget_exhausted {
                            "The infrastructure budget was exhausted. The task is blocked for a human and nothing was requeued automatically; no duplicate merge was scheduled. Check worker connectivity or infrastructure health, then unblock the task."
                        } else if !active_project {
                            "The project is archived. The attempt was refunded and no replacement was queued."
                        } else if let Some(reason)=evidence_wait {
                            reason
                        } else if task_status_out==Some(TaskStatus::Ready) {
                            "The attempt was refunded. Check the project budget before retrying."
                        } else {
                            "No task attempt was consumed (the claimed attempt was refunded) and the infrastructure failure was recorded on the separate infrastructure budget; no replacement command was enqueued because the task is no longer running. Review the task state and worker or infrastructure health."
                        },
                    }),
                    now,
                )
                .with_links(Some(command_task_id), Some(run_id), command.worker_id)
                .with_resource("run", run_id.to_string(), None);
                append_event_in_tx(tx, &event).await?;
            }
        }
        CommandKind::MergeRun => {
            if let Some(run) = locked_run {
                task_status_out = locked_task.as_ref().map(|task| task.status);
                run_status_out = Some(run.status);
                if let Some(task) = locked_task
                    .filter(|task| !run.status.is_terminal() && task.status == TaskStatus::Review)
                {
                    let budget = task.attempt_budget().record_infrastructure_failure();
                    let may_retry = active_project && task.kind.automerge_permitted();
                    if !may_retry || budget.is_infrastructure_budget_exhausted() {
                        // Git may have already advanced, including for a
                        // pre-upgrade lease that is now forbidden.
                        let block_reason = if may_retry {
                            "infrastructure_exhausted"
                        } else {
                            atrium_core::ReviewFeedbackPolicy::MERGE_RECONCILIATION_REQUIRED
                        };
                        let (blocked_task, failed_run) = merge::block(
                            tx,
                            &task,
                            &run,
                            merge::Block {
                                attention: block_reason,
                                failure: reason,
                                budget: Some(budget),
                            },
                            actor,
                            now,
                        )
                        .await?;
                        task_status_out = Some(blocked_task.status);
                        run_status_out = Some(failed_run.status);
                        let event = NewEvent::new(
                            "run.event",
                            Some(command.project_id),
                            actor,
                            json!({
                                "run_id": run.id,
                                "event_type": "merge.failed",
                                "attention_reason": block_reason,
                                "failure_reason": reason.as_str(),
                                "failure_class": "infrastructure",
                                "outcome": if may_retry { "budget_blocked" } else if active_project { "merge_not_allowed" } else { "project_archived" },
                                "infrastructure_budget_exhausted": budget.is_infrastructure_budget_exhausted(),
                                "lease_expires_at_ms": lease_expires_at_ms,
                                "recovered_at_ms": recovered_at_ms,
                                "recovery_delay_ms": recovery_delay_ms,
                                "message": "Merge command lease expired (infrastructure).",
                                "task_status": blocked_task.status.as_str(),
                                "run_status": failed_run.status.as_str(),
                                "next_step": if may_retry {
                                    "Merge retries are exhausted. Check the target branch for the approved commit and record the result before starting another run."
                                } else if active_project {
                                    "Check the target branch. This task kind cannot be merged and no retry was scheduled."
                                } else {
                                    "The project is archived. Check the target branch for the approved commit before resuming work. No merge retry was scheduled."
                                },
                            }),
                            now,
                        )
                        .with_links(Some(command_task_id), Some(run.id), command.worker_id)
                        .with_resource(
                            "run",
                            run.id.to_string(),
                            Some(failed_run.revision),
                        );
                        append_event_in_tx(tx, &event).await?;
                    } else {
                        // Spend the separate infrastructure budget without touching the already
                        // spent agent attempt, then enqueue one idempotent merge retry.
                        let updated_task = crate::runs::failure::record_merge_infra_attempt_in_tx(
                            tx, &task, budget, actor, now,
                        )
                        .await?;
                        task_status_out = Some(updated_task.status);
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
                        let outcome = enqueue_approved_merge_in_tx(tx, &enqueue).await?;
                        new_command_id = Some(outcome.command.id);
                        let event = NewEvent::new(
                            "run.event",
                            Some(command.project_id),
                            actor,
                            json!({
                                "run_id": run.id,
                                "event_type": "merge.lease_lost",
                                "failure_reason": reason.as_str(),
                                "failure_class": "infrastructure",
                                "outcome": "merge_retry",
                                "lease_expires_at_ms": lease_expires_at_ms,
                                "recovered_at_ms": recovered_at_ms,
                                "recovery_delay_ms": recovery_delay_ms,
                                "summary": "Merge command lease lost (infrastructure); one merge retry was scheduled.",
                                "infra_attempts": updated_task.infra_attempts,
                                "next_command_id": new_command_id,
                                "next_step": "A worker will retry the merge; the merge is idempotent and a late result from the old worker is rejected.",
                            }),
                            now,
                        )
                        .with_links(Some(command_task_id), Some(run.id), command.worker_id)
                        .with_resource("run", run.id.to_string(), Some(run.revision));
                        append_event_in_tx(tx, &event).await?;
                    }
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
            "attempts_used": attempt_counters.map(|(attempts, _)| attempts),
            "infra_attempts": attempt_counters.map(|(_, infra)| infra),
        }),
    )
    .await?;

    let outcome = RecoveredCommand {
        command_id: command.id,
        kind: command.kind,
        project_id: command.project_id,
        task_id: command
            .task_id
            .ok_or(QueueError::CorruptRow("command task"))?,
        run_id: command.run_id,
        previous_worker_id: command.worker_id,
        lease_id: command.lease_id,
        failure_reason: reason,
        task_status: task_status_out,
        run_status: run_status_out,
        new_command_id,
    };
    Ok(Some(PendingRecovery { outcome, guard }))
}

/// Drops malformed or credential-bearing runtime-reported `agent.model`/`reviewer.model` values
/// from a command result envelope before it is persisted or compared for idempotent replay.
/// Valid runtime-reported models are preserved unchanged; rejected values never enter storage.
fn sanitize_runtime_model_evidence(mut envelope: Value) -> Value {
    let Some(result) = envelope.get_mut("result").and_then(Value::as_object_mut) else {
        return envelope;
    };
    for key in ["agent", "reviewer"] {
        let Some(model) = result
            .get_mut(key)
            .and_then(Value::as_object_mut)
            .and_then(|value| value.get_mut("model"))
        else {
            continue;
        };
        let sanitized = model
            .as_str()
            .and_then(atrium_contracts::model_defaults::valid_model_reference)
            .map(str::to_owned);
        *model = sanitized.map_or(Value::Null, Value::String);
    }
    envelope
}
