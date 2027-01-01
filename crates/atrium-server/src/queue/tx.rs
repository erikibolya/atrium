//! Transaction-scoped persistence helpers for tasks, runs, commands, events, review decisions and
//! project loops.
//!
//! All helpers take an existing `sqlx::Transaction` so state transitions, append-only events,
//! audit rows and follow-up queue commands commit or roll back atomically. Public helpers are
//! intended for P2-06 completion hooks and P2-07 HTTP handlers; they never duplicate state-machine
//! rules, which are delegated to `atrium-core`.

use std::collections::BTreeSet;

use atrium_core::budget::BudgetGateDecision;
use atrium_core::{
    EscalationSkipReason, FailureReason, ParentGoalStatusRule, ReviewFeedbackPolicy,
    RunStateMachine, RunStatus, TaskKind, TaskStateMachine, TaskStatus, classify_failure,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Acquire, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditRecord, AuditRepository};
use crate::queue::dependencies::{
    hydrate_task_dependency, sync_task_dependencies_in_tx, validate_task_dependency_ids,
};
use crate::queue::error::{QueueError, is_unique_violation};
use crate::queue::model::{
    CancelTaskRequest, CommandKind, CommandStatus, CreateTaskInput, EnqueueMergeRunRequest,
    EnqueueOutcome, EnqueueRunTaskRequest, EventRecord, InsertReviewDecisionInput, LoopSelection,
    MAX_PAYLOAD_BYTES, MAX_TASK_TEXT_CHARS, MAX_TASK_TITLE_CHARS, ProjectLoopRecord,
    ProjectLoopState, ProjectLoopStopReason, QueueActor, ReviewDecisionRecord, RunRecord,
    RunTransitionInput, TaskRecord, TaskReviewStateInput, TaskTransitionInput, UpdateRunInput,
    UpdateTaskInput, WorkerCommandRecord, normalize_object_payload, normalize_reason,
    normalize_verify_output, parse_task_kind, parse_task_status, validate_optional_text,
    validate_priority, validate_required_text,
};
use crate::queue::rows::{
    COMMAND_COLUMNS, EVENT_COLUMNS, LOOP_COLUMNS, REVIEW_COLUMNS, RUN_COLUMNS, TASK_COLUMNS,
    map_command_row, map_event_row, map_loop_row, map_review_row, map_run_row, map_task_row,
};
use crate::visual::notifications::{TaskNotice, notify_block_in_tx, notify_in_tx};

mod decision;

pub(crate) async fn pending_approver(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
) -> Result<Option<Uuid>, QueueError> {
    Ok(
        sqlx::query_scalar("SELECT pending_approver_id FROM tasks WHERE id=$1")
            .bind(task)
            .fetch_one(tx.as_mut())
            .await?,
    )
}

/// Pre-Studio design runs have their own human review policy. A Studio
/// backing task is only a link to the draft, even on a partial restore.
pub(super) async fn backs_study(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
) -> Result<bool, QueueError> {
    if task.kind != TaskKind::DesignStudy {
        return Ok(false);
    }
    design_has_study(tx.as_mut(), task.id).await
}

/// Only call for a `design_study` row. Ordinary tasks may also have
/// Capture links or a related study and must keep their own run policy.
pub(super) async fn design_has_study(
    conn: &mut sqlx::PgConnection,
    task: Uuid,
) -> Result<bool, QueueError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM design_studies WHERE task_id=$1)
            OR EXISTS(SELECT FROM visual_task_links WHERE task_id=$1 AND kind='created_task')
            OR EXISTS(SELECT FROM audit_events WHERE target_type='task' AND target_id=$1
                AND action='visual.task_created_from_capture' AND outcome='success')",
    )
    .bind(task)
    .fetch_one(conn)
    .await?)
}

pub(super) const STUDIO_DRAFT: &str = "Request generation for this study in Design Studio.";

/// Event to append to the immutable transactional event stream/outbox.
#[derive(Debug, Clone)]
pub struct NewEvent {
    /// Event type (`task.status_changed`, `run.created`, `run.log`, ...).
    pub event_type: String,
    /// Optional schema version (defaults to 1).
    pub schema_version: Option<u32>,
    /// Owning project (also derives `stream_id = project:<id>` when `run_id` is absent).
    pub project_id: Option<Uuid>,
    /// Task id.
    pub task_id: Option<Uuid>,
    /// Run id.
    pub run_id: Option<Uuid>,
    /// Worker id.
    pub worker_id: Option<Uuid>,
    /// Worker command id for worker-originated events.
    pub command_id: Option<Uuid>,
    /// Worker-provided per-command sequence.
    pub worker_seq: Option<u64>,
    /// Actor that produced the event.
    pub actor: QueueActor,
    /// Resource kind when the event concerns one entity.
    pub resource_kind: Option<String>,
    /// Resource id when the event concerns one entity.
    pub resource_id: Option<String>,
    /// Resulting resource revision when applicable.
    pub resource_revision: Option<u64>,
    /// Event-specific payload object (redacted/bounded before insert).
    pub payload: Value,
    /// Optional dedupe key for idempotent ingestion.
    pub dedupe_key: Option<String>,
    /// Event occurrence timestamp.
    pub occurred_at: OffsetDateTime,
}

impl NewEvent {
    /// Creates a project-scoped event with no resource reference or dedupe key.
    #[must_use]
    pub fn new(
        event_type: impl Into<String>,
        project_id: Option<Uuid>,
        actor: QueueActor,
        payload: Value,
        occurred_at: OffsetDateTime,
    ) -> Self {
        Self {
            event_type: event_type.into(),
            schema_version: None,
            project_id,
            task_id: None,
            run_id: None,
            worker_id: None,
            command_id: None,
            worker_seq: None,
            actor,
            resource_kind: None,
            resource_id: None,
            resource_revision: None,
            payload,
            dedupe_key: None,
            occurred_at,
        }
    }

    /// Attaches task/run/worker identifiers.
    #[must_use]
    pub const fn with_links(
        mut self,
        task_id: Option<Uuid>,
        run_id: Option<Uuid>,
        worker_id: Option<Uuid>,
    ) -> Self {
        self.task_id = task_id;
        self.run_id = run_id;
        self.worker_id = worker_id;
        self
    }

    /// Attaches a resource descriptor.
    #[must_use]
    pub fn with_resource(
        mut self,
        kind: impl Into<String>,
        id: impl Into<String>,
        revision: Option<u64>,
    ) -> Self {
        self.resource_kind = Some(kind.into());
        self.resource_id = Some(id.into());
        self.resource_revision = revision;
        self
    }

    /// Attaches a worker command id and worker sequence.
    #[must_use]
    pub const fn with_worker_command(mut self, command_id: Uuid, worker_seq: u64) -> Self {
        self.command_id = Some(command_id);
        self.worker_seq = Some(worker_seq);
        self
    }

    /// Attaches a dedupe key.
    #[must_use]
    pub fn with_dedupe_key(mut self, dedupe_key: impl Into<String>) -> Self {
        self.dedupe_key = Some(dedupe_key.into());
        self
    }
}

/// Appends one immutable event inside an existing transaction.
///
/// The payload is recursively redacted and size-capped before insert. When `dedupe_key` matches an
/// existing event with the same actor, links, schema and payload, the original timestamp and
/// sequence are returned. Changing any of those fields is an [`QueueError::IdempotencyConflict`].
///
/// # Errors
///
/// Returns validation/payload errors, [`QueueError::IdempotencyConflict`] for a conflicting
/// dedupe key, or [`QueueError::Database`] for PostgreSQL failures.
pub async fn append_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    event: &NewEvent,
) -> Result<EventRecord, QueueError> {
    crate::queue::model::validate_event_type(&event.event_type)?;
    let payload = normalize_object_payload(&event.payload, MAX_PAYLOAD_BYTES)?;
    let dedupe_key = event.dedupe_key.as_deref().map(str::trim);
    if dedupe_key.is_some_and(|key| key.is_empty() || key.len() > 256) {
        return Err(QueueError::Validation(
            "Dedupe key must be 1..=256 characters.",
        ));
    }

    let event_id = Uuid::now_v7();
    let schema_version = i32::try_from(event.schema_version.unwrap_or(1))
        .map_err(|_| QueueError::Validation("Schema version is out of range."))?;
    if schema_version < 1 {
        return Err(QueueError::Validation("Schema version must be at least 1."));
    }
    let worker_seq = event
        .worker_seq
        .map(i64::try_from)
        .transpose()
        .map_err(|_| QueueError::Validation("Worker sequence is out of range."))?;
    let resource_revision = event
        .resource_revision
        .map(i64::try_from)
        .transpose()
        .map_err(|_| QueueError::Validation("Resource revision is out of range."))?;
    let stream_id = event.project_id.map_or_else(
        || event.run_id.map(|id| format!("run:{id}")),
        |id| Some(format!("project:{id}")),
    );
    let insert_sql = format!(
        "INSERT INTO events (event_id, type, schema_version, project_id, task_id, run_id, \
         worker_id, command_id, worker_seq, stream_id, actor_type, actor_id, resource_kind, \
         resource_id, resource_revision, payload, dedupe_key, occurred_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18) \
         ON CONFLICT DO NOTHING RETURNING {EVENT_COLUMNS}"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(event_id)
        .bind(&event.event_type)
        .bind(schema_version)
        .bind(event.project_id)
        .bind(event.task_id)
        .bind(event.run_id)
        .bind(event.worker_id)
        .bind(event.command_id)
        .bind(worker_seq)
        .bind(stream_id)
        .bind(event.actor.event_type())
        .bind(event.actor.event_id())
        .bind(event.resource_kind.as_deref())
        .bind(event.resource_id.as_deref())
        .bind(resource_revision)
        .bind(Json(&payload))
        .bind(dedupe_key)
        .bind(event.occurred_at)
        .fetch_optional(tx.as_mut())
        .await?;
    if let Some(row) = result {
        return map_event_row(&row);
    }

    // A competing insert may have committed while we waited. A new statement
    // gets its snapshot; ON CONFLICT kept the surrounding transaction usable.
    let Some(key) = dedupe_key else {
        return Err(QueueError::Conflict("Event could not be appended."));
    };
    let sql = format!(
        "SELECT {EVENT_COLUMNS}, payload::text COLLATE \"C\" = $2::jsonb::text AS same_payload
         FROM events WHERE dedupe_key=$1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .bind(Json(&payload))
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::Conflict("Event could not be appended."))?;
    let existing = map_event_row(&row)?;
    if row.try_get::<bool, _>("same_payload")? && same_event(&existing, event) {
        Ok(existing)
    } else {
        Err(QueueError::IdempotencyConflict(
            "Dedupe key was reused with a different event.",
        ))
    }
}

fn same_event(existing: &EventRecord, event: &NewEvent) -> bool {
    existing.event_type == event.event_type
        && existing.schema_version == event.schema_version.unwrap_or(1)
        && existing.actor_type == event.actor.event_type()
        && existing.actor_id == event.actor.event_id()
        && existing.resource_kind == event.resource_kind
        && existing.resource_id == event.resource_id
        && existing.resource_revision == event.resource_revision
        && existing.project_id == event.project_id
        && existing.task_id == event.task_id
        && existing.run_id == event.run_id
        && existing.worker_id == event.worker_id
        && existing.command_id == event.command_id
        && existing.worker_seq == event.worker_seq
}

/// Records an audit event inside the caller's transaction.
///
/// # Errors
///
/// Preserve PostgreSQL lock errors for the claim and recovery loops. The caller
/// must roll back on all errors so state changes and audit cannot diverge.
pub async fn record_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: QueueActor,
    action: &str,
    project_id: Option<Uuid>,
    target_type: &str,
    target_id: Uuid,
    metadata: Value,
) -> Result<(), QueueError> {
    let mut record = AuditRecord::custom(actor.audit_actor(), action)
        .with_target_ref(target_type, target_id)
        .with_metadata(metadata);
    if let Some(project_id) = project_id {
        record = record.with_project_id(project_id);
    }
    AuditRepository::record_in_tx(tx, &record).await?;
    Ok(())
}

/// Loads a task row inside a transaction without locking it.
///
/// # Errors
///
/// Returns [`QueueError::Database`] when PostgreSQL fails or [`QueueError::CorruptRow`].
pub async fn load_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<Option<TaskRecord>, QueueError> {
    let sql = format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let mut task = map_task_row(&row)?;
    hydrate_task_dependency(tx.as_mut(), &mut task).await?;
    Ok(Some(task))
}

/// Locks and loads a task row inside a transaction.
///
/// # Errors
///
/// Returns [`QueueError::Database`] when PostgreSQL fails or [`QueueError::CorruptRow`].
pub async fn lock_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<Option<TaskRecord>, QueueError> {
    let sql =
        format!("SELECT {TASK_COLUMNS} FROM tasks WHERE id = $1 AND deleted_at IS NULL FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let mut task = map_task_row(&row)?;
    hydrate_task_dependency(tx.as_mut(), &mut task).await?;
    Ok(Some(task))
}

/// Locks and loads a run row inside a transaction.
///
/// # Errors
///
/// Returns [`QueueError::Database`] when PostgreSQL fails or [`QueueError::CorruptRow`].
pub async fn lock_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
) -> Result<Option<RunRecord>, QueueError> {
    let sql = format!("SELECT {RUN_COLUMNS} FROM runs WHERE id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_run_row).transpose()
}

/// Loads a run row inside a transaction without locking it.
///
/// # Errors
///
/// Returns [`QueueError::Database`] when PostgreSQL fails or [`QueueError::CorruptRow`].
pub async fn load_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
) -> Result<Option<RunRecord>, QueueError> {
    let sql = format!("SELECT {RUN_COLUMNS} FROM runs WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_run_row).transpose()
}

pub(crate) struct LockedCommand {
    // The raw expiry on record is retained for classifying a lost legacy lease.
    pub deadline: Option<OffsetDateTime>,
    pub record: WorkerCommandRecord,
    pub lease_token_hash: Option<String>,
}

pub(crate) async fn lock_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    ttl: time::Duration,
) -> Result<Option<LockedCommand>, QueueError> {
    let sql = format!(
        "SELECT {COMMAND_COLUMNS}, lease_token_hash, \
         command_lease_deadline(lease_expires_at, lease_renewed_at, $2) AS deadline \
         FROM worker_commands WHERE id = $1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command_id)
        .bind(ttl)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(LockedCommand {
        deadline: row.try_get("deadline")?,
        record: map_command_row(&row)?,
        lease_token_hash: row.try_get("lease_token_hash")?,
    }))
}

async fn task_project_id_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<Uuid, QueueError> {
    let project_id: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL")
            .bind(task_id)
            .fetch_optional(tx.as_mut())
            .await?;
    project_id.ok_or(QueueError::NotFound("task"))
}

/// Validates and persists a core task transition with status/revision guards, emitting a
/// `task.status_changed` event and audit row in the same transaction.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`], [`QueueError::Conflict`]
/// for an invalid core transition, or validation/database errors.
#[allow(clippy::too_many_lines)]
pub async fn transition_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &TaskTransitionInput,
) -> Result<TaskRecord, QueueError> {
    transition_checked_in_tx(tx, input, Transition::Ordinary).await
}

/// Only used after the feedback service has checked the recovery limit,
/// session guidance and effective budget in this transaction.
pub(crate) async fn transition_unblocked_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &TaskTransitionInput,
) -> Result<TaskRecord, QueueError> {
    transition_checked_in_tx(tx, input, Transition::Unblock).await
}

/// Only recovery of a pending or already-issued merge may quarantine a historical
/// audit review. Keep the same revision, event and audit checks as other writes.
pub(super) async fn block_unconfirmed_merge_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &TaskTransitionInput,
) -> Result<TaskRecord, QueueError> {
    transition_checked_in_tx(tx, input, Transition::UnconfirmedMerge).await
}

enum Transition {
    Ordinary,
    Unblock,
    UnconfirmedMerge,
}

/// Use the same evidence for the run detail and the recovery gate. A lost
/// lease or a worker-reported infrastructure failure after Git started may
/// leave the branch advanced. Neither event pagination nor worker progress
/// messages can determine this. Without a run ID only the latest run counts.
pub(crate) async fn unconfirmed_merge<'e>(
    conn: impl sqlx::Executor<'e, Database = Postgres>,
    task: Uuid,
    run: Option<Uuid>,
) -> Result<bool, QueueError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM runs r JOIN worker_commands c ON c.run_id=r.id
         WHERE r.task_id=$1 AND r.id=COALESCE($2,
            (SELECT id FROM runs WHERE task_id=$1 ORDER BY attempt_number DESC,id DESC LIMIT 1))
           AND r.status='failed' AND r.merge_commit IS NULL
           AND r.failure_class='infrastructure' AND c.kind='merge_run'
           AND c.claimed_at IS NOT NULL AND c.status IN ('failed','cancelled'))",
    )
    .bind(task)
    .bind(run)
    .fetch_one(conn)
    .await?)
}

/// Keep the infrastructure budget diagnostic but require branch evidence
/// before a new implementation. Earlier reviews do not apply to a later outage.
pub(crate) async fn exhausted_merge(
    conn: &mut sqlx::PgConnection,
    task: &TaskRecord,
) -> Result<bool, QueueError> {
    if task.status != TaskStatus::Blocked
        || task.needs_attention_reason.as_deref() != Some("infrastructure_exhausted")
    {
        return Ok(false);
    }
    unconfirmed_merge(conn, task.id, None).await
}

#[allow(clippy::too_many_lines)]
async fn transition_checked_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &TaskTransitionInput,
    path: Transition,
) -> Result<TaskRecord, QueueError> {
    let task = lock_task_in_tx(tx, input.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    if let Some(expected) = input.expected_revision
        && expected != task.revision
    {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    }
    if let Some(expected) = input.expected_status
        && expected != task.status
    {
        return Err(QueueError::Conflict(
            "Task status did not match the expected state.",
        ));
    }
    let next = match path {
        Transition::UnconfirmedMerge => {
            TaskStateMachine::block_unconfirmed_merge(task.status, task.kind)
        }
        Transition::Ordinary | Transition::Unblock => {
            TaskStateMachine::transition(task.status, input.to, task.kind)
        }
    }
    .map_err(|_| QueueError::Conflict("Task transition is not allowed."))?;
    if matches!(next, TaskStatus::Ready | TaskStatus::Running) && backs_study(tx, &task).await? {
        return Err(QueueError::Conflict(STUDIO_DRAFT));
    }
    let attention = task.needs_attention_reason.as_deref();
    if !matches!(path, Transition::Unblock)
        && task.status == TaskStatus::Blocked
        && next == TaskStatus::Ready
        && (ReviewFeedbackPolicy::is_review_block(attention)
            || ReviewFeedbackPolicy::requires_guidance(attention)
            || exhausted_merge(tx.as_mut(), &task).await?)
    {
        return Err(QueueError::Conflict(
            "Review block requires explicit recovery via /unblock.",
        ));
    }
    if task.status == TaskStatus::Backlog
        && next != TaskStatus::Cancelled
        && pending_approver(tx, task.id).await?.is_some()
    {
        return Err(QueueError::Forbidden(
            "This submission requires explicit approval before starting.",
        ));
    }
    if next != input.to {
        return Err(QueueError::Conflict("Task transition is not allowed."));
    }
    let mut reason = normalize_reason(input.reason.as_deref());
    let mut next = next;
    if task.kind == atrium_core::TaskKind::Implementation {
        if next == TaskStatus::Ready
            && matches!(task.status, TaskStatus::Blocked | TaskStatus::Backlog)
            && crate::acceptance::has_plan(tx, task.id).await?
        {
            return Err(QueueError::Conflict(
                "Repeat acceptance checks without re-running implementation.",
            ));
        }
        if next == TaskStatus::Done
            && (task.parent_id.is_none()
                || task.design_handoff_id.is_some()
                || crate::visual::evidence::required(tx.as_mut(), task.id).await?
                || crate::design::handoff::broken_link(tx, task.id).await?
                || crate::acceptance::has_plan(tx, task.id).await?
                || sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS(SELECT FROM tasks WHERE parent_id=$1)",
                )
                .bind(task.id)
                .fetch_one(tx.as_mut())
                .await?)
        {
            reason = Some(
                crate::acceptance::request(tx, &task, input.now)
                    .await?
                    .into(),
            );
            next = TaskStatus::Blocked;
        }
    }
    let updated_by = input.actor.account_id();
    let budget_attempts = input.attempt_budget.map(|budget| {
        i32::try_from(budget.agent_attempts).map_err(|_| QueueError::Internal("attempts"))
    });
    let budget_attempts = budget_attempts.transpose()?;
    let budget_infra = input
        .attempt_budget
        .map(|budget| {
            i32::try_from(budget.infrastructure_attempts)
                .map_err(|_| QueueError::Internal("infra attempts"))
        })
        .transpose()?;
    let sql = format!(
        "UPDATE tasks SET status = $1, \
         needs_attention_reason = CASE \
             WHEN $1 = 'blocked' THEN $2 \
             WHEN $1 = 'ready' THEN NULL \
             ELSE needs_attention_reason END, \
         attempts_used = COALESCE($8, attempts_used), \
         infra_attempts = COALESCE($9, infra_attempts), \
         revision = revision + 1, updated_by = COALESCE($3, updated_by), updated_at = $4 \
         WHERE id = $5 AND status = $6 AND revision = $7 \
         RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(next.as_str())
        .bind(reason.as_deref())
        .bind(updated_by)
        .bind(input.now)
        .bind(task.id)
        .bind(task.status.as_str())
        .bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?)
        .bind(budget_attempts)
        .bind(budget_infra)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    };
    let mut updated = map_task_row(&row)?;
    hydrate_task_dependency(tx.as_mut(), &mut updated).await?;

    let mut payload = json!({
        "from_status": task.status.as_str(),
        "to_status": next.as_str(),
    });
    if let Some(reason) = &reason
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("reason".to_owned(), Value::String(reason.clone()));
    }
    let event = NewEvent::new(
        "task.status_changed",
        Some(task.project_id),
        input.actor,
        payload,
        input.now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "task.status_changed",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "from_status": task.status.as_str(),
            "to_status": next.as_str(),
            "reason": reason,
        }),
    )
    .await?;
    notify_block_in_tx(tx, task.status, &updated, input.now).await?;
    if next == TaskStatus::Done {
        crate::acceptance::wake_duplicates(tx, task.id, input.now).await?;
    }
    if next.is_closed()
        && let Some(parent_id) = task.parent_id
    {
        reconcile_parent_in_tx(
            tx,
            Some(parent_id),
            task.id,
            Some(next),
            input.actor,
            input.now,
        )
        .await?;
    }
    Ok(updated)
}

/// A sibling closure (or deletion, `None`) can request joint acceptance, never
/// close an ancestor. The next level runs only after its child actually passes.
pub(crate) async fn reconcile_parent_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    parent_id: Option<Uuid>,
    trigger_task_id: Uuid,
    trigger_status: Option<TaskStatus>,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if let Some(id) = parent_id {
        let Some(parent) = lock_task_in_tx(tx, id).await? else {
            return Ok(());
        };
        if parent.status.is_closed() || parent.pending_approver_id.is_some() {
            return Ok(());
        }
        let status_rows: Vec<String> = sqlx::query_scalar(
            "SELECT status FROM tasks WHERE parent_id = $1 AND deleted_at IS NULL \
             ORDER BY created_at ASC, id ASC",
        )
        .bind(parent.id)
        .fetch_all(tx.as_mut())
        .await?;
        let mut child_statuses = Vec::with_capacity(status_rows.len());
        for raw in &status_rows {
            let parsed = parse_task_status(raw).ok_or(QueueError::CorruptRow("task.status"))?;
            child_statuses.push(parsed);
        }
        let next = if trigger_status.is_none()
            && (child_statuses.is_empty() || parent.status == TaskStatus::Blocked)
            && (parent.status != TaskStatus::Blocked
                || matches!(
                    parent.needs_attention_reason.as_deref(),
                    Some(
                        crate::acceptance::MISSING
                            | crate::acceptance::EXTERNAL
                            | crate::acceptance::FAILED
                    )
                )) {
            TaskStatus::Blocked
        } else if let Some(next) = ParentGoalStatusRule::next(parent.status, &child_statuses) {
            next
        } else {
            return Ok(());
        };
        let attention = if next == TaskStatus::Blocked {
            Some(crate::acceptance::request(tx, &parent, now).await?)
        } else {
            None
        };
        let sql = format!(
            "UPDATE tasks SET status = $2, needs_attention_reason=$5, revision = revision + 1, \
             updated_by = COALESCE($3, updated_by), updated_at = $4 \
             WHERE id = $1 AND deleted_at IS NULL RETURNING {TASK_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(parent.id)
            .bind(next.as_str())
            .bind(actor.account_id())
            .bind(now)
            .bind(attention)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(QueueError::NotFound("task"))?;
        let updated = map_task_row(&row)?;
        let payload = json!({
            "from_status": parent.status.as_str(),
            "to_status": next.as_str(),
            "reason": if trigger_status.is_none() {"child_deleted"} else {"child_closed"},
            "needs_attention_reason":attention,
            "trigger_task_id": trigger_task_id,
            "trigger_status": trigger_status.map_or("deleted", TaskStatus::as_str),
        });
        let event = NewEvent::new(
            "task.status_changed",
            Some(updated.project_id),
            actor,
            payload.clone(),
            now,
        )
        .with_links(Some(updated.id), None, None)
        .with_resource("task", updated.id.to_string(), Some(updated.revision));
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            actor,
            "task.status_changed",
            Some(updated.project_id),
            "task",
            updated.id,
            payload,
        )
        .await?;
        notify_block_in_tx(tx, parent.status, &updated, now).await?;
    }
    Ok(())
}

/// Validates and persists a core run transition with status/revision guards, classifying failures
/// through the shared `atrium-core` classifier and emitting `run.status_changed` + audit.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`], [`QueueError::Conflict`]
/// for an invalid core transition, or validation/database errors.
#[allow(clippy::too_many_lines)]
pub async fn transition_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &RunTransitionInput,
) -> Result<RunRecord, QueueError> {
    let run = lock_run_in_tx(tx, input.run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if let Some(expected) = input.expected_revision
        && expected != run.revision
    {
        return Err(QueueError::RevisionConflict {
            current: run.revision,
        });
    }
    if let Some(expected) = input.expected_status
        && expected != run.status
    {
        return Err(QueueError::Conflict(
            "Run status did not match the expected state.",
        ));
    }
    let next = RunStateMachine::transition(run.status, input.to)
        .map_err(|_| QueueError::Conflict("Run transition is not allowed."))?;
    let failure_reason = if next == RunStatus::Failed {
        Some(input.failure_reason.unwrap_or(FailureReason::Unexpected))
    } else {
        None
    };
    let failure_class = failure_reason.map(|reason| {
        classify_failure(
            reason,
            input
                .failure_feedback
                .as_deref()
                .or(input.failure_message.as_deref()),
        )
    });
    // Older verify-only transitions supplied the output as the failure message.
    // A diagnostic from a later phase must never replace command evidence, even
    // when the command produced an empty string or timed out without an exit code.
    let legacy_output = if failure_reason == Some(FailureReason::VerifyFailed)
        && run.verify_command.is_none()
        && run.verify_exit_code.is_none()
    {
        normalize_verify_output(input.failure_message.as_deref())
    } else {
        None
    };
    let terminal = next.is_terminal();

    // A terminal run can no longer resume a retry. Retire its hold with the
    // terminal revision; this is not a successful input verification.
    let sql = "UPDATE runs SET status = $1, failure_class = $2, failure_reason = $3, \
         verify_output = COALESCE(verify_output, $4), \
         merge_evidence_held_at = CASE WHEN $5 THEN NULL ELSE merge_evidence_held_at END, \
         finished_at = CASE WHEN $5 THEN $6 ELSE finished_at END, \
         revision = revision + 1, updated_at = $6 \
         WHERE id = $7 AND status = $8 AND revision = $9 \
         RETURNING id";
    let updated_id: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(next.as_str())
        .bind(failure_class.map(atrium_core::FailureClass::as_str))
        .bind(failure_reason.map(FailureReason::as_str))
        .bind(legacy_output.as_deref())
        .bind(terminal)
        .bind(input.now)
        .bind(run.id)
        .bind(run.status.as_str())
        .bind(i64::try_from(run.revision).map_err(|_| QueueError::Internal("revision"))?)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(_) = updated_id else {
        return Err(QueueError::RevisionConflict {
            current: run.revision,
        });
    };
    let updated = load_run_for_update_result(tx, run.id).await?;
    let project_id = task_project_id_in_tx(tx, run.task_id).await?;

    let mut payload = json!({
        "task_id": run.task_id,
        "from_status": run.status.as_str(),
        "to_status": next.as_str(),
    });
    if let Some(object) = payload.as_object_mut() {
        if let Some(class) = failure_class {
            object.insert(
                "failure_class".to_owned(),
                Value::String(class.as_str().to_owned()),
            );
        }
        if let Some(reason) = failure_reason {
            object.insert(
                "failure_reason".to_owned(),
                Value::String(reason.as_str().to_owned()),
            );
        }
    }
    let event = NewEvent::new(
        "run.status_changed",
        Some(project_id),
        input.actor,
        payload,
        input.now,
    )
    .with_links(Some(run.task_id), Some(run.id), run.worker_id)
    .with_resource("run", run.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "run.status_changed",
        Some(project_id),
        "run",
        run.id,
        json!({
            "task_id": run.task_id,
            "from_status": run.status.as_str(),
            "to_status": next.as_str(),
            "failure_class": failure_class.map(atrium_core::FailureClass::as_str),
            "failure_reason": failure_reason.map(FailureReason::as_str),
        }),
    )
    .await?;
    let notice = match next {
        RunStatus::WaitingForApproval => TaskNotice::Review {
            run: run.id,
            revision: updated.revision,
        },
        RunStatus::Succeeded => TaskNotice::Finished { run: run.id },
        _ => return Ok(updated),
    };
    notify_in_tx(tx, project_id, run.task_id, notice, input.now).await?;
    Ok(updated)
}

async fn load_run_for_update_result(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
) -> Result<RunRecord, QueueError> {
    load_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::Internal("run reload"))
}

/// Updates mutable run evidence/usage fields with a revision guard.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`], or validation/database
/// errors (for example oversized/negative usage values).
#[allow(clippy::too_many_lines)]
pub async fn update_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &UpdateRunInput,
) -> Result<RunRecord, QueueError> {
    let run = lock_run_in_tx(tx, input.run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if let Some(expected) = input.expected_revision
        && expected != run.revision
    {
        return Err(QueueError::RevisionConflict {
            current: run.revision,
        });
    }
    if input.tokens_in.is_some_and(|value| value < 0)
        || input.tokens_out.is_some_and(|value| value < 0)
    {
        return Err(QueueError::Validation("Token counts must not be negative."));
    }
    if input
        .cost_usd
        .is_some_and(|value| !value.is_finite() || value < 0.0)
    {
        return Err(QueueError::Validation(
            "Cost must be a finite non-negative number.",
        ));
    }
    if let (Some(started), Some(finished)) = (input.started_at, input.finished_at)
        && finished < started
    {
        return Err(QueueError::Validation(
            "finished_at must not be before started_at.",
        ));
    }
    if let Some(started) = run.started_at
        && input.finished_at.is_some_and(|finished| finished < started)
    {
        return Err(QueueError::Validation(
            "finished_at must not be before started_at.",
        ));
    }
    if let Some(finished) = run.finished_at
        && input.started_at.is_some_and(|started| finished < started)
    {
        return Err(QueueError::Validation(
            "finished_at must not be before started_at.",
        ));
    }
    let normalized_output = match &input.verify_output {
        Some(Some(text)) => Some(normalize_verify_output(Some(text))),
        Some(None) => Some(None),
        None => None,
    };

    let mut builder = QueryBuilder::<Postgres>::new("UPDATE runs SET updated_at = ");
    builder.push_bind(input.now);
    if let Some(value) = &input.branch_name {
        builder.push(", branch_name = ").push_bind(value.as_deref());
    }
    if let Some(value) = &input.base_branch {
        builder.push(", base_branch = ").push_bind(value.as_deref());
    }
    if let Some(value) = &input.base_commit {
        builder.push(", base_commit = ").push_bind(value.as_deref());
    }
    if let Some(value) = &input.head_commit {
        builder.push(", head_commit = ").push_bind(value.as_deref());
    }
    if let Some(value) = &input.merge_commit {
        builder
            .push(", merge_commit = ")
            .push_bind(value.as_deref());
    }
    if let Some(value) = &input.verify_command {
        builder
            .push(", verify_command = ")
            .push_bind(value.as_deref());
    }
    if let Some(value) = &input.verify_exit_code {
        builder.push(", verify_exit_code = ").push_bind(*value);
    }
    if let Some(value) = &normalized_output {
        builder
            .push(", verify_output = ")
            .push_bind(value.as_deref());
    }
    if let Some(value) = input.tokens_in {
        builder.push(", tokens_in = ").push_bind(value);
    }
    if let Some(value) = input.tokens_out {
        builder.push(", tokens_out = ").push_bind(value);
    }
    if let Some(value) = input.cost_usd {
        builder
            .push(", cost_usd = CAST(")
            .push_bind(value)
            .push(" AS numeric)");
    }
    if let Some(value) = input.started_at {
        builder.push(", started_at = ").push_bind(value);
    }
    if let Some(value) = input.finished_at {
        builder.push(", finished_at = ").push_bind(value);
    }
    builder.push(", revision = revision + 1 WHERE id = ");
    builder.push_bind(input.run_id);
    builder.push(" AND revision = ");
    builder.push_bind(i64::try_from(run.revision).map_err(|_| QueueError::Internal("revision"))?);
    builder.push(" RETURNING id");
    let updated_id: Option<Uuid> = builder
        .build_query_scalar()
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(_) = updated_id else {
        return Err(QueueError::RevisionConflict {
            current: run.revision,
        });
    };
    let updated = load_run_for_update_result(tx, run.id).await?;
    let project_id = task_project_id_in_tx(tx, run.task_id).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "run.updated",
        Some(project_id),
        "run",
        run.id,
        json!({ "task_id": run.task_id, "revision": updated.revision }),
    )
    .await?;
    Ok(updated)
}

/// Inserts a task in `Backlog` status with parent/project validation, event and audit emission.
///
/// # Errors
///
/// Returns validation errors, [`QueueError::NotFound`] for an unknown project, or
/// [`QueueError::Conflict`] when the project is archived.
pub async fn create_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateTaskInput,
) -> Result<TaskRecord, QueueError> {
    create_task_with_dependencies_in_tx(tx, input, &[]).await
}

fn validate_capability_requirements(tags: &[String]) -> Result<Vec<String>, QueueError> {
    let (issues, normalized) =
        atrium_contracts::capabilities::normalize_requirement_tags(Vec::new(), "", tags);
    if issues.is_empty() {
        Ok(normalized)
    } else {
        Err(QueueError::Validation(
            "Task capability requirements are invalid.",
        ))
    }
}

async fn validate_task_team_scope_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    team_id: Uuid,
) -> Result<(), QueueError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM teams WHERE id = $1 AND project_id = $2 \
         AND archived_at IS NULL)",
    )
    .bind(team_id)
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await?;
    if exists {
        Ok(())
    } else {
        Err(QueueError::Validation(
            "Task team must be an active team in the same project.",
        ))
    }
}

/// Inserts a task in `Backlog` status together with validated dependency edges, event and audit.
///
/// # Errors
///
/// Returns validation/not-found/conflict errors or database errors; dependency validation and
/// insertion share the caller's transaction so a rejected edge never leaves a partial task.
pub async fn create_task_with_dependencies_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateTaskInput,
    depends_on_task_ids: &[Uuid],
) -> Result<TaskRecord, QueueError> {
    create_batch_task_in_tx(tx, input, depends_on_task_ids, &[]).await
}

/// A pending parent may only be used while building a single submission.
/// `created` contains the server-side records inserted in this transaction;
/// never populate it from client IDs or previously committed links.
#[allow(clippy::too_many_lines)]
pub(crate) async fn create_batch_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateTaskInput,
    depends_on_task_ids: &[Uuid],
    created: &[TaskRecord],
) -> Result<TaskRecord, QueueError> {
    validate_required_text(
        &input.title,
        MAX_TASK_TITLE_CHARS,
        "Task title must be 1..=200 characters.",
    )?;
    validate_optional_text(
        input.description.as_deref(),
        MAX_TASK_TEXT_CHARS,
        "Task description is too long.",
    )?;
    validate_optional_text(
        input.acceptance_criteria.as_deref(),
        MAX_TASK_TEXT_CHARS,
        "Task acceptance criteria are too long.",
    )?;
    validate_optional_text(
        input.retry_guidance.as_deref(),
        MAX_TASK_TEXT_CHARS,
        "Task retry guidance is too long.",
    )?;
    validate_optional_text(input.role_key.as_deref(), 64, "Role key is too long.")?;
    validate_priority(input.priority)?;
    let required_capabilities = validate_capability_requirements(&input.required_capabilities)?;
    if let Some(team_id) = input.team_id {
        validate_task_team_scope_in_tx(tx, input.project_id, team_id).await?;
    }

    let project_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL")
            .bind(input.project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let project_status = project_status.ok_or(QueueError::NotFound("project"))?;
    if project_status == "archived" {
        return Err(QueueError::Conflict("Project is archived and read-only."));
    }
    // Board and planner both exclude design_study. A hidden parent or
    // child would strand a goal without any visible way to finish it.
    if input.kind == TaskKind::DesignStudy && input.parent_id.is_some() {
        return Err(QueueError::Validation(
            "A design study cannot be a subtask.",
        ));
    }
    if let Some(parent_id) = input.parent_id {
        let batch_approver = created
            .iter()
            .find(|task| {
                task.id == parent_id
                    && task.project_id == input.project_id
                    && task.created_by == input.actor.account_id()
            })
            .and_then(|task| task.pending_approver_id);
        let parent_project: Option<Uuid> = sqlx::query_scalar(
            "SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL AND kind <> 'design_study'
                AND (pending_approver_id IS NULL OR
                     (pending_approver_id=$3 AND created_by=$4 AND status='backlog'))
                AND status NOT IN ('done','cancelled')
                AND ($2 OR status NOT IN ('running','review')) FOR UPDATE",
        )
        .bind(parent_id)
        .bind(input.actor.account_id().is_none())
        .bind(batch_approver)
        .bind(input.actor.account_id())
        .fetch_optional(tx.as_mut())
        .await?;
        if parent_project != Some(input.project_id)
            || crate::acceptance::has_plan(tx, parent_id).await?
        {
            return Err(QueueError::Validation(
                "Parent task must exist in the same project.",
            ));
        }
    }

    let id = Uuid::now_v7();
    let created_by = input.actor.account_id();
    let resolved_role_key = atrium_core::roles::resolve_task_role_key(
        input.role_key.as_deref(),
        input.kind,
        &input.title,
        input.description.as_deref(),
        input.acceptance_criteria.as_deref(),
    );
    let sql = format!(
        "INSERT INTO tasks (id, project_id, parent_id, team_id, required_capabilities, title, \
         description, kind, status, priority, role_key, acceptance_criteria, retry_guidance, \
         created_by, updated_by, created_at, updated_at, pending_approver_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'backlog', $9, $10, $11, $12, $13, $13, $14, $14, \
         (SELECT task_approver_id FROM project_memberships WHERE project_id=$2 AND account_id=$13)) \
         RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.project_id)
        .bind(input.parent_id)
        .bind(input.team_id)
        .bind(&required_capabilities)
        .bind(input.title.trim())
        .bind(input.description.as_deref().unwrap_or(""))
        .bind(input.kind.as_str())
        .bind(input.priority)
        .bind(resolved_role_key.as_str())
        .bind(input.acceptance_criteria.as_deref())
        .bind(input.retry_guidance.as_deref())
        .bind(created_by)
        .bind(input.now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| {
            if crate::queue::error::is_foreign_key_violation(&error) {
                QueueError::Validation("Parent task or project does not exist.")
            } else {
                QueueError::Database(error)
            }
        })?;
    let mut task = map_task_row(&row)?;
    task.depends_on_task_ids =
        sync_task_dependencies_in_tx(tx, task.id, task.project_id, depends_on_task_ids, input.now)
            .await?;
    let mut payload = json!({
        "title": task.title.clone(),
        "kind": task.kind.as_str(),
        "status": task.status.as_str(),
        "priority": task.priority,
        "role_key": task.role_key.clone(),
    });
    if !task.depends_on_task_ids.is_empty()
        && let Some(object) = payload.as_object_mut()
    {
        object.insert(
            "depends_on_task_ids".to_owned(),
            json!(task.depends_on_task_ids),
        );
    }
    if let Some(parent_id) = task.parent_id
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("parent_id".to_owned(), Value::String(parent_id.to_string()));
    }
    let event = NewEvent::new(
        "task.created",
        Some(task.project_id),
        input.actor,
        payload,
        input.now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(task.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "task.created",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "kind": task.kind.as_str(),
            "priority": task.priority,
            "depends_on_task_ids": task.depends_on_task_ids,
            "role_key": task.role_key.clone(),
        }),
    )
    .await?;
    Ok(task)
}

impl TaskRecord {
    pub(crate) fn is_pending_submission_by(&self, account: Uuid) -> bool {
        self.created_by == Some(account) && self.pending_approver_id.is_some()
    }
}

/// Updates mutable task fields with validation, cycle prevention and a revision guard.
///
/// # Errors
///
/// Returns validation errors, [`QueueError::NotFound`], [`QueueError::RevisionConflict`] or
/// [`QueueError::Conflict`] for archived projects/invalid parent changes.
pub async fn update_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &UpdateTaskInput,
) -> Result<TaskRecord, QueueError> {
    update_task_with_dependencies_in_tx(tx, input, None).await
}

/// Updates mutable task fields (optionally replacing dependencies) with validation, cycle
/// prevention and a revision guard.
///
/// # Errors
///
/// Returns validation errors, [`QueueError::NotFound`], [`QueueError::RevisionConflict`],
/// [`QueueError::Conflict`] for archived projects/invalid parent changes/dependency cycles, or
/// database errors.
#[allow(clippy::too_many_lines)]
pub async fn update_task_with_dependencies_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &UpdateTaskInput,
    depends_on_task_ids: Option<Vec<Uuid>>,
) -> Result<TaskRecord, QueueError> {
    let task = lock_task_in_tx(tx, input.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    if let Some(user) = input.actor.account_id()
        && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM project_memberships WHERE project_id=$1 AND account_id=$2 AND task_approver_id IS NOT NULL)",
        ).bind(task.project_id).bind(user).fetch_one(tx.as_mut()).await?
        && !task.is_pending_submission_by(user)
    {
        return Err(QueueError::Forbidden("Only your pending submissions can be edited."));
    }
    if let Some(expected) = input.expected_revision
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
    let has_mutation = input.title.is_some()
        || input.description.is_some()
        || input.priority.is_some()
        || input.parent_id.is_some()
        || input.team_id.is_some()
        || input.required_capabilities.is_some()
        || input.role_key.is_some()
        || input.acceptance_criteria.is_some()
        || input.retry_guidance.is_some()
        || depends_on_task_ids.is_some();
    if !has_mutation {
        return Err(QueueError::Validation(
            "At least one mutable field must be provided.",
        ));
    }
    if let Some(team_id) = input.team_id {
        validate_task_team_scope_in_tx(tx, task.project_id, team_id).await?;
    }
    let changes_scope = input.parent_id.is_some_and(|p| p != task.parent_id)
        || input
            .description
            .as_ref()
            .is_some_and(|s| s.as_deref().unwrap_or_default() != task.description)
        || input.title.as_deref().is_some_and(|s| s != task.title)
        || input
            .acceptance_criteria
            .as_ref()
            .is_some_and(|s| s != &task.acceptance_criteria)
        || input.role_key.as_ref().is_some_and(|s| s != &task.role_key)
        || input.team_id.is_some_and(|t| Some(t) != task.team_id)
        || depends_on_task_ids
            .as_ref()
            .is_some_and(|deps| deps != &task.depends_on_task_ids);
    if changes_scope {
        if matches!(task.status, TaskStatus::Running | TaskStatus::Review)
            && task.kind == atrium_core::TaskKind::Implementation
        {
            return Err(QueueError::Conflict(
                "The request cannot change during implementation or review.",
            ));
        }
        let parents = [task.parent_id, input.parent_id.flatten()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        // A concurrent plan can commit while this edit waits for the parent.
        // Re-read the plan in a fresh statement after taking the same row lock.
        sqlx::query(
            "SELECT id FROM tasks WHERE id=ANY($1) AND project_id=$2 ORDER BY id FOR UPDATE",
        )
        .bind(&parents)
        .bind(task.project_id)
        .execute(tx.as_mut())
        .await?;
        if sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT FROM goal_acceptance_plans WHERE task_id=ANY($1) OR task_id=$2)",
        )
        .bind(&parents)
        .bind(task.id)
        .fetch_one(tx.as_mut())
        .await?
        {
            return Err(QueueError::Conflict(
                "An approved acceptance plan fixes the original request and child scope.",
            ));
        }
    }
    let normalized_capabilities = match &input.required_capabilities {
        Some(tags) => Some(validate_capability_requirements(tags)?),
        None => None,
    };
    // Claim holds this task lock until the run, assignment and both prompts
    // are durable. A later edit must respect the active assignment.
    let routing_changed = input
        .role_key
        .as_ref()
        .is_some_and(|role| *role != task.role_key)
        || input.team_id.is_some_and(|team| Some(team) != task.team_id)
        || normalized_capabilities.as_ref().is_some_and(|tags| {
            tags.len() != task.required_capabilities.len()
                || tags
                    .iter()
                    .any(|tag| !task.required_capabilities.contains(tag))
        });
    if routing_changed
        && sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE task_id = $1 \
             AND status IN ('starting', 'running', 'waiting_for_approval'))",
        )
        .bind(task.id)
        .fetch_one(tx.as_mut())
        .await?
    {
        return Err(QueueError::Conflict(
            "Role, team and required capabilities cannot change during an active run.",
        ));
    }
    if let Some(title) = input.title.as_deref() {
        validate_required_text(
            title,
            MAX_TASK_TITLE_CHARS,
            "Task title must be 1..=200 characters.",
        )?;
    }
    if let Some(Some(description)) = &input.description {
        validate_optional_text(
            Some(description),
            MAX_TASK_TEXT_CHARS,
            "Task description is too long.",
        )?;
    }
    if let Some(Some(criteria)) = &input.acceptance_criteria {
        validate_optional_text(
            Some(criteria),
            MAX_TASK_TEXT_CHARS,
            "Task acceptance criteria are too long.",
        )?;
    }
    if let Some(Some(guidance)) = &input.retry_guidance {
        validate_optional_text(
            Some(guidance),
            MAX_TASK_TEXT_CHARS,
            "Task retry guidance is too long.",
        )?;
    }
    if let Some(Some(role_key)) = &input.role_key {
        validate_optional_text(Some(role_key), 64, "Role key is too long.")?;
    }
    if let Some(priority) = input.priority {
        validate_priority(priority)?;
    }
    if let Some(Some(parent_id)) = input.parent_id {
        if task.kind == TaskKind::DesignStudy {
            return Err(QueueError::Validation(
                "A design study cannot be a subtask.",
            ));
        }
        if parent_id == task.id {
            return Err(QueueError::Validation("A task cannot be its own parent."));
        }
        let parent_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL AND kind <> 'design_study'
                AND pending_approver_id IS NULL AND status NOT IN ('done','cancelled','running','review')")
                .bind(parent_id)
                .fetch_optional(tx.as_mut())
                .await?;
        if parent_project != Some(task.project_id) {
            return Err(QueueError::Validation(
                "Parent task must exist in the same project.",
            ));
        }
        let creates_cycle: bool = sqlx::query_scalar(
            "WITH RECURSIVE ancestors AS ( \
                 SELECT id, parent_id FROM tasks WHERE id = $1 AND deleted_at IS NULL \
                 UNION ALL \
                 SELECT t.id, t.parent_id FROM tasks t \
                 JOIN ancestors a ON t.id = a.parent_id \
                 WHERE t.deleted_at IS NULL \
             ) \
             SELECT EXISTS(SELECT 1 FROM ancestors WHERE id = $2)",
        )
        .bind(parent_id)
        .bind(task.id)
        .fetch_one(tx.as_mut())
        .await?;
        if creates_cycle {
            return Err(QueueError::Conflict("Parent change would create a cycle."));
        }
    }
    if let Some(dependencies) = depends_on_task_ids.as_deref() {
        validate_task_dependency_ids(tx.as_mut(), task.project_id, Some(task.id), dependencies)
            .await?;
    }

    let mut changed = BTreeSet::new();
    let mut builder = QueryBuilder::<Postgres>::new("UPDATE tasks SET updated_at = ");
    builder.push_bind(input.now);
    if let Some(title) = &input.title {
        changed.insert("title");
        builder.push(", title = ").push_bind(title.trim());
    }
    if let Some(description) = &input.description {
        changed.insert("description");
        builder
            .push(", description = ")
            .push_bind(description.clone().unwrap_or_default());
    }
    if let Some(priority) = input.priority {
        changed.insert("priority");
        builder.push(", priority = ").push_bind(priority);
    }
    if let Some(parent_id) = &input.parent_id {
        changed.insert("parent_id");
        builder
            .push(", parent_id = ")
            .push_bind(parent_id.to_owned());
    }
    if let Some(role_key) = &input.role_key {
        changed.insert("role_key");
        builder.push(", role_key = ").push_bind(role_key.clone());
    }
    if let Some(team_id) = input.team_id {
        changed.insert("team_id");
        builder.push(", team_id = ").push_bind(team_id);
    }
    if let Some(required) = &normalized_capabilities {
        changed.insert("required_capabilities");
        builder
            .push(", required_capabilities = ")
            .push_bind(required.clone());
    }
    if let Some(criteria) = &input.acceptance_criteria {
        changed.insert("acceptance_criteria");
        builder
            .push(", acceptance_criteria = ")
            .push_bind(criteria.clone());
    }
    if let Some(guidance) = &input.retry_guidance {
        changed.insert("retry_guidance");
        builder
            .push(", retry_guidance = ")
            .push_bind(guidance.clone());
    }
    builder.push(", updated_by = COALESCE(");
    builder.push_bind(input.actor.account_id());
    builder.push(", updated_by), revision = revision + 1 WHERE id = ");
    builder.push_bind(task.id);
    builder.push(" AND revision = ");
    builder.push_bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?);
    let returning = format!(" RETURNING {TASK_COLUMNS}");
    builder.push(returning);
    let row = builder.build().fetch_optional(tx.as_mut()).await?;
    let Some(row) = row else {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    };
    let mut updated = map_task_row(&row)?;
    if let Some(dependencies) = depends_on_task_ids.as_deref() {
        changed.insert("depends_on_task_ids");
        updated.depends_on_task_ids =
            sync_task_dependencies_in_tx(tx, task.id, task.project_id, dependencies, input.now)
                .await?;
    } else {
        hydrate_task_dependency(tx.as_mut(), &mut updated).await?;
    }
    let changed_fields: Vec<Value> = changed
        .iter()
        .map(|field| Value::String((*field).to_owned()))
        .collect();
    let event = NewEvent::new(
        "task.updated",
        Some(task.project_id),
        input.actor,
        json!({
            "title": updated.title.clone(),
            "priority": updated.priority,
            "changed_fields": changed_fields.clone(),
            "depends_on_task_ids": updated.depends_on_task_ids,
        }),
        input.now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "task.updated",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "changed_fields": changed_fields,
            "depends_on_task_ids": updated.depends_on_task_ids,
        }),
    )
    .await?;
    Ok(updated)
}

/// Updates review-gate task state (feedback signature/streak, attention reason, branch and retry
/// guidance) with a revision guard, emitting `task.updated` and audit rows.
///
/// # Errors
///
/// Returns validation errors, [`QueueError::NotFound`], [`QueueError::RevisionConflict`], or
/// database errors.
#[allow(clippy::too_many_lines)]
pub async fn update_task_review_state_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &TaskReviewStateInput,
) -> Result<TaskRecord, QueueError> {
    let task = lock_task_in_tx(tx, input.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    if let Some(expected) = input.expected_revision
        && expected != task.revision
    {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    }
    if let Some(Some(signature)) = &input.last_feedback_signature {
        validate_optional_text(Some(signature), 128, "Feedback signature is too long.")?;
    }
    if let Some(Some(reason)) = &input.needs_attention_reason {
        validate_optional_text(
            Some(reason),
            MAX_TASK_TEXT_CHARS.min(1_000),
            "Attention reason is too long.",
        )?;
    }
    if let Some(Some(branch)) = &input.branch_name {
        validate_optional_text(Some(branch), 256, "Branch name is too long.")?;
    }
    if let Some(Some(guidance)) = &input.retry_guidance {
        validate_optional_text(
            Some(guidance),
            MAX_TASK_TEXT_CHARS,
            "Retry guidance is too long.",
        )?;
    }
    let streak = input
        .same_signature_streak
        .map(i32::try_from)
        .transpose()
        .map_err(|_| QueueError::Validation("Signature streak is out of range."))?;
    let has_mutation = input.last_feedback_signature.is_some()
        || streak.is_some()
        || input.needs_attention_reason.is_some()
        || input.branch_name.is_some()
        || input.retry_guidance.is_some();
    if !has_mutation {
        return Err(QueueError::Validation(
            "At least one review state field must be provided.",
        ));
    }

    let mut changed = BTreeSet::new();
    let mut builder = QueryBuilder::<Postgres>::new("UPDATE tasks SET updated_at = ");
    builder.push_bind(input.now);
    if let Some(signature) = &input.last_feedback_signature {
        changed.insert("last_feedback_signature");
        builder
            .push(", last_feedback_signature = ")
            .push_bind(signature.clone());
    }
    if let Some(streak) = streak {
        changed.insert("same_signature_streak");
        builder.push(", same_signature_streak = ").push_bind(streak);
    }
    if let Some(reason) = &input.needs_attention_reason {
        changed.insert("needs_attention_reason");
        let value = reason
            .as_deref()
            .map(|text| normalize_reason(Some(text)).unwrap_or_default());
        builder.push(", needs_attention_reason = ").push_bind(value);
    }
    if let Some(branch) = &input.branch_name {
        changed.insert("branch_name");
        builder.push(", branch_name = ").push_bind(branch.clone());
    }
    if let Some(guidance) = &input.retry_guidance {
        changed.insert("retry_guidance");
        builder
            .push(", retry_guidance = ")
            .push_bind(guidance.clone());
    }
    builder.push(", updated_by = COALESCE(");
    builder.push_bind(input.actor.account_id());
    builder.push(", updated_by), revision = revision + 1 WHERE id = ");
    builder.push_bind(task.id);
    builder.push(" AND revision = ");
    builder.push_bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?);
    let returning = format!(" RETURNING {TASK_COLUMNS}");
    builder.push(returning);
    let row = builder.build().fetch_optional(tx.as_mut()).await?;
    let Some(row) = row else {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    };
    let mut updated = map_task_row(&row)?;
    hydrate_task_dependency(tx.as_mut(), &mut updated).await?;
    let changed_fields: Vec<Value> = changed
        .iter()
        .map(|field| Value::String((*field).to_owned()))
        .collect();
    let event = NewEvent::new(
        "task.updated",
        Some(task.project_id),
        input.actor,
        json!({ "changed_fields": changed_fields.clone() }),
        input.now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "task.review_state_updated",
        Some(task.project_id),
        "task",
        task.id,
        json!({ "changed_fields": changed_fields }),
    )
    .await?;
    Ok(updated)
}

pub(crate) struct CancellationLocks {
    pub task: TaskRecord,
    pub commands: Vec<Uuid>,
}

pub(crate) async fn lock_cancellation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<CancellationLocks, QueueError> {
    // Delivery and claim lock command -> project -> task. A waiting SELECT FOR UPDATE can
    // lose its original row to completion without seeing the replacement merge
    // in the same statement snapshot. Recheck under the task lock, which guards
    // enqueue. Never wait for another command while holding that task lock.
    loop {
        let mut locks = tx.begin().await?;
        let commands: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM worker_commands WHERE task_id = $1 \
             AND status IN ('queued', 'claimed', 'running') \
             ORDER BY created_at, id FOR UPDATE",
        )
        .bind(task_id)
        .fetch_all(locks.as_mut())
        .await?;
        let task = lock_admission_task(&mut locks, task_id, None).await?;
        let missed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM worker_commands WHERE task_id = $1 \
             AND status IN ('queued', 'claimed', 'running') AND NOT (id = ANY($2)))",
        )
        .bind(task_id)
        .bind(&commands)
        .fetch_one(locks.as_mut())
        .await?;
        if !missed {
            locks.commit().await?;
            return Ok(CancellationLocks { task, commands });
        }
        locks.rollback().await?;
    }
}

/// Serialize edits to human inputs with the claim of a merge. The caller
/// holds the task lock. A lost lease can leave only a queued replacement.
pub(crate) async fn merge_in_progress(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
) -> Result<bool, QueueError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM runs r JOIN worker_commands c ON c.run_id=r.id
         WHERE r.task_id=$1 AND r.status IN ('starting','running','waiting_for_approval')
           AND c.kind='merge_run' AND (c.claimed_at IS NOT NULL OR c.status IN ('claimed','running')))",
    ).bind(task).fetch_one(tx.as_mut()).await?)
}

/// A lost lease may leave a *queued* replacement after Git has already advanced.
/// Check the whole merge history of the affected runs under the command locks.
pub(crate) async fn require_unstarted_merge(
    tx: &mut Transaction<'_, Postgres>,
    runs: &[Uuid],
) -> Result<(), QueueError> {
    if runs.is_empty() {
        return Ok(());
    }
    let started: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM worker_commands WHERE run_id=ANY($1)
            AND kind='merge_run' AND (status IN ('claimed','running') OR claimed_at IS NOT NULL))",
    )
    .bind(runs)
    .fetch_one(tx.as_mut())
    .await?;
    if started {
        return Err(QueueError::MergeStarted);
    }
    Ok(())
}

/// Stop a single run after the caller has authorized the locked task and run.
/// Keep its evidence and spend. Only the operator can requeue the stopped task.
pub(crate) async fn stop_locked_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    locks: &CancellationLocks,
    run: &RunRecord,
    reason: Option<&str>,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<RunRecord, QueueError> {
    let task = &locks.task;
    if run.task_id != task.id {
        return Err(QueueError::NotFound("run"));
    }
    if run.status.is_terminal() {
        return Err(QueueError::Conflict("Run already finished."));
    }
    require_unstarted_merge(tx, &[run.id]).await?;
    let commands: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE run_id=$1 AND id=ANY($2)
         AND kind IN ('run_task','merge_run') ORDER BY created_at,id",
    )
    .bind(run.id)
    .bind(&locks.commands)
    .fetch_all(tx.as_mut())
    .await?;
    if commands.is_empty() {
        // The implementation command has finished while a human decision is pending.
        crate::budgets::gate::release_reservations_for_run_in_tx(tx, run.id, "cancelled", now)
            .await?;
    }
    for id in commands {
        cancel_command_in_tx(tx, id, actor, now).await?;
    }
    let stopped = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: RunStatus::Cancelled,
            failure_reason: None,
            failure_feedback: None,
            failure_message: None,
            actor,
            now,
        },
    )
    .await?;
    // A stale active run must never block, refund or cancel a newer attempt.
    // Independent Studio jobs may share a task ID and own separate reservations.
    let block = matches!(task.status, TaskStatus::Running | TaskStatus::Review)
        && sqlx::query_scalar::<_, bool>(
            "SELECT NOT EXISTS(SELECT 1 FROM runs WHERE task_id=$1
               AND (status IN ('starting','running','waiting_for_approval') OR attempt_number>$2))
             AND NOT EXISTS(SELECT 1 FROM worker_commands WHERE task_id=$1
               AND kind IN ('run_task','merge_run') AND status IN ('queued','claimed','running'))",
        )
        .bind(task.id)
        .bind(i64::from(run.attempt_number))
        .fetch_one(tx.as_mut())
        .await?;
    if block {
        transition_task_in_tx(
            tx,
            &TaskTransitionInput {
                task_id: task.id,
                expected_status: Some(task.status),
                expected_revision: Some(task.revision),
                to: TaskStatus::Blocked,
                reason: Some("run_stopped".to_owned()),
                attempt_budget: Some(task.attempt_budget().refund_agent_attempt()),
                actor,
                now,
            },
        )
        .await?;
    }
    record_audit_in_tx(
        tx,
        actor,
        "run.stopped",
        Some(task.project_id),
        "run",
        run.id,
        json!({"task_id":task.id, "task_blocked":block, "reason":normalize_reason(reason)}),
    )
    .await?;
    Ok(stopped)
}

// A requeue gets a different command ID. Close warnings and the override
// while the cancelled command is still locked, even if it is never retried.
pub(super) async fn close_cancelled_retry(
    tx: &mut Transaction<'_, Postgres>,
    command: &WorkerCommandRecord,
    reason: EscalationSkipReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if command.kind == CommandKind::RunTask {
        if command.run_id.is_none()
            && let Some(task) = command.task_id
        {
            crate::escalation::invalidate_pending_escalation_in_tx(
                tx,
                command.project_id,
                task,
                command.id,
                reason,
                actor,
                now,
            )
            .await?;
        }
        crate::model_defaults::availability::resolve_command_pauses_in_tx(
            tx,
            command.id,
            actor.audit_actor(),
            now,
        )
        .await?;
    }
    Ok(())
}

/// Cancels a task, its active commands and their active runs atomically and idempotently.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`], or
/// [`QueueError::Conflict`] for already-terminal tasks that are not cancelled.
pub async fn cancel_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &CancelTaskRequest,
) -> Result<crate::queue::model::TaskCancelOutcome, QueueError> {
    let locks = lock_cancellation_in_tx(tx, request.task_id).await?;
    cancel_locked_task_in_tx(tx, request, locks).await
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn cancel_locked_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &CancelTaskRequest,
    locks: CancellationLocks,
) -> Result<crate::queue::model::TaskCancelOutcome, QueueError> {
    let CancellationLocks {
        task,
        commands: active_command_ids,
    } = locks;
    if let Some(expected) = request.expected_revision
        && expected != task.revision
    {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    }
    if task.status == TaskStatus::Cancelled {
        return Ok(crate::queue::model::TaskCancelOutcome {
            task,
            cancelled_commands: Vec::new(),
            cancelled_command_count: 0,
            replayed: true,
        });
    }
    if task.status == TaskStatus::Done {
        return Err(QueueError::Conflict("Completed tasks cannot be cancelled."));
    }
    // A completed implementation command can leave its run waiting for human approval.
    // The run still owns an agent desk even though no active command points to it.
    let active_runs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM runs WHERE task_id = $1 \
         AND status IN ('starting', 'running', 'waiting_for_approval') ORDER BY id FOR UPDATE",
    )
    .bind(task.id)
    .fetch_all(tx.as_mut())
    .await?;
    require_unstarted_merge(tx, &active_runs).await?;
    let reason = normalize_reason(request.reason.as_deref());
    let next = TaskStateMachine::transition(task.status, TaskStatus::Cancelled, task.kind)
        .map_err(|_| QueueError::Conflict("Task cannot be cancelled from its current status."))?;
    let cancel_sql = format!(
        "UPDATE tasks SET status = $1, needs_attention_reason = NULL, revision = revision + 1, \
         updated_by = COALESCE($2, updated_by), updated_at = $3 \
         WHERE id = $4 AND status = $5 AND revision = $6 \
         RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(cancel_sql))
        .bind(next.as_str())
        .bind(request.actor.account_id())
        .bind(request.now)
        .bind(task.id)
        .bind(task.status.as_str())
        .bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(QueueError::RevisionConflict {
            current: task.revision,
        });
    };
    let mut updated_task = map_task_row(&row)?;
    hydrate_task_dependency(tx.as_mut(), &mut updated_task).await?;

    for run_id in active_runs {
        transition_run_in_tx(
            tx,
            &RunTransitionInput {
                run_id,
                expected_status: None,
                expected_revision: None,
                to: RunStatus::Cancelled,
                failure_reason: None,
                failure_feedback: None,
                failure_message: None,
                actor: request.actor,
                now: request.now,
            },
        )
        .await?;
    }

    let cancelled_command_count = active_command_ids.len();
    let mut cancelled_commands = Vec::with_capacity(cancelled_command_count);
    for command_id in active_command_ids {
        let update_sql = format!(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $2, \
             lease_token_hash = CASE WHEN kind IN ('run_task','design.generate') THEN lease_token_hash END \
             WHERE id = $3 AND status IN ('queued', 'claimed', 'running') \
             RETURNING {COMMAND_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(request.now)
            .bind(request.now)
            .bind(command_id)
            .fetch_one(tx.as_mut())
            .await?;
        if matches!(row.try_get::<&str, _>("kind")?, "run_task" | "merge_run") {
            let command = map_command_row(&row)?;
            close_cancelled_retry(
                tx,
                &command,
                EscalationSkipReason::RetryLimitExhausted,
                request.actor,
                request.now,
            )
            .await?;
            cancelled_commands.push(command);
        }
    }
    crate::design::cancel::cancel_task_jobs_in_tx(tx, &task, request.now).await?;

    crate::budgets::gate::release_reservations_for_task_in_tx(
        tx,
        task.id,
        "cancelled",
        request.now,
    )
    .await
    .map_err(QueueError::from)?;

    let mut payload = json!({
        "from_status": task.status.as_str(),
        "to_status": next.as_str(),
    });
    if let Some(reason) = &reason
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("reason".to_owned(), Value::String(reason.clone()));
    }
    let event = NewEvent::new(
        "task.status_changed",
        Some(task.project_id),
        request.actor,
        payload,
        request.now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated_task.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        request.actor,
        "task.cancelled",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "from_status": task.status.as_str(),
            "reason": reason,
            "cancelled_command_count": cancelled_command_count,
        }),
    )
    .await?;
    if let Some(parent_id) = task.parent_id {
        reconcile_parent_in_tx(
            tx,
            Some(parent_id),
            task.id,
            Some(TaskStatus::Cancelled),
            request.actor,
            request.now,
        )
        .await?;
    }

    Ok(crate::queue::model::TaskCancelOutcome {
        task: updated_task,
        cancelled_commands,
        cancelled_command_count,
        replayed: false,
    })
}

/// Cancels one active command idempotently without changing run/task state (P2-06 orchestrates
/// domain transitions in its completion/run services).
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::LeaseLost`] for wrong lease lifecycle states,
/// or [`QueueError::Conflict`] when the command already finished successfully/failed.
pub async fn cancel_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<crate::queue::model::CommandCancelOutcome, QueueError> {
    cancel_command_with_reason_in_tx(
        tx,
        command_id,
        EscalationSkipReason::RetryLimitExhausted,
        actor,
        now,
    )
    .await
}

pub(crate) async fn cancel_command_with_reason_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    reason: EscalationSkipReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<crate::queue::model::CommandCancelOutcome, QueueError> {
    let locked = lock_command_in_tx(tx, command_id, crate::queue::DEFAULT_LEASE_TTL)
        .await?
        .ok_or(QueueError::NotFound("command"))?;
    if locked.record.status == CommandStatus::Cancelled {
        return Ok(crate::queue::model::CommandCancelOutcome {
            command: locked.record,
            replayed: true,
        });
    }
    if locked.record.status == CommandStatus::Completed
        || locked.record.status == CommandStatus::Failed
    {
        return Err(QueueError::Conflict("Command already finished."));
    }
    if locked.record.kind == CommandKind::MergeRun {
        let run = locked
            .record
            .run_id
            .ok_or(QueueError::CorruptRow("merge run"))?;
        require_unstarted_merge(tx, &[run]).await?;
    }
    let sql = format!(
        "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $2, \
         lease_token_hash = CASE WHEN kind = 'run_task' THEN lease_token_hash END \
         WHERE id = $3 AND status IN ('queued', 'claimed', 'running') \
         RETURNING {COMMAND_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(now)
        .bind(now)
        .bind(command_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(QueueError::Conflict(
            "Command changed state during cancellation.",
        ));
    };
    let command = map_command_row(&row)?;
    crate::budgets::gate::release_reservations_for_scope_in_tx(
        tx,
        command.task_id,
        command.run_id,
        "cancelled",
        now,
    )
    .await
    .map_err(QueueError::from)?;
    close_cancelled_retry(tx, &locked.record, reason, actor, now).await?;
    record_audit_in_tx(
        tx,
        actor,
        "command.cancelled",
        Some(command.project_id),
        "worker_command",
        command.id,
        json!({ "task_id": command.task_id, "kind": command.kind.as_str() }),
    )
    .await?;
    Ok(crate::queue::model::CommandCancelOutcome {
        command,
        replayed: false,
    })
}

/// Bind approval to the effective target and verification command without
/// copying a command (which can include private arguments) into audit metadata.
pub(crate) fn verification_settings(branch: &str, command: Option<&str>) -> Option<String> {
    let command = command?.trim();
    if command.is_empty() || !crate::review::policy::merge_target_permitted(branch) {
        return None;
    }
    // Neither PostgreSQL text field can contain NUL.
    Some(crate::artifacts::content_sha256(
        format!("{branch}\0{command}").as_bytes(),
    ))
}

/// Return the settings fingerprint only if the task is still eligible. The
/// caller holds the task row. A pending escalation belongs to its original retry.
pub(crate) async fn eligible_existing_settings(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<Option<String>, QueueError> {
    let branch = format!("atrium/task-{}", task.id);
    if task.kind != atrium_core::TaskKind::Implementation
        || !matches!(task.status, TaskStatus::Backlog | TaskStatus::Ready)
        || task.pending_approver_id.is_some()
        || task.needs_attention_reason.is_some()
        || task.attempts_used >= task.max_attempts
        || task.infra_attempts >= task.max_infra_attempts
        || task
            .branch_name
            .as_ref()
            .is_some_and(|name| name != &branch)
        || !matches!(task.role_key.as_deref(), None | Some("programmer" | "qa"))
    {
        return Ok(None);
    }
    // A released run retains its original expiry for late accounting. A server
    // cancellation, however, can still be waiting for the worker to stop.
    let settings: Option<(String, String)> = sqlx::query_as(
        "SELECT default_branch, verify_command FROM projects WHERE id=$1 AND status='active' AND deleted_at IS NULL
         AND btrim(verify_command) <> ''
         AND NOT EXISTS (SELECT 1 FROM tasks WHERE parent_id=$2 AND deleted_at IS NULL)
         AND NOT EXISTS (SELECT 1 FROM runs WHERE task_id=$2 AND status IN ('starting','running','waiting_for_approval'))
         AND NOT EXISTS (SELECT 1 FROM task_escalations WHERE task_id=$2
             AND escalated_run_id IS NULL AND invalidated_at IS NULL)
         AND NOT EXISTS (SELECT 1 FROM worker_commands WHERE task_id=$2 AND
             (status IN ('claimed','running') OR (status='queued' AND kind <> 'run_task')
              OR (lease_expires_at > $3 AND status NOT IN ('completed','failed'))))",
    )
    .bind(task.project_id)
    .bind(task.id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(settings
        .filter(|(name, _)| name != &branch)
        .and_then(|(name, command)| verification_settings(&name, Some(&command))))
}

/// Read the original admission, never an identity supplied in a worker result.
pub(crate) async fn existing_verification(
    tx: &mut Transaction<'_, Postgres>,
    run: Uuid,
) -> Result<Option<(String, String)>, QueueError> {
    let admission = sqlx::query_as(
        "SELECT payload->>'verify_existing_sha', payload->>'verification_settings' FROM worker_commands
         WHERE run_id=$1 AND kind='run_task' AND payload ? 'verify_existing_sha'",
    )
    .bind(run)
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(admission)
}

pub(crate) async fn verified_existing_head(
    tx: &mut Transaction<'_, Postgres>,
    run: Uuid,
) -> Result<Option<String>, QueueError> {
    Ok(existing_verification(tx, run).await?.map(|(head, _)| head))
}

/// A claim or a replay of an existing verification pin must start with
/// live capacity. Only a fresh admission can replace an expired estimate.
/// The caller owns the command, project and task locks.
pub(crate) async fn recheck_run_admission_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<Option<crate::budgets::ai::ClaimHold>, QueueError> {
    let Some(hold) =
        crate::budgets::ai::run_claim_hold_in_tx(tx, task.project_id, task.id, now).await?
    else {
        return Ok(None);
    };
    ensure_enqueue_reservation_in_tx(tx, task, now).await?;
    Ok(Some(hold))
}

async fn ensure_enqueue_reservation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let deferred: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id=$1 AND kind='run_task'
         AND status='queued' AND dependency_deferred_at IS NOT NULL",
    )
    .bind(task.id)
    .fetch_optional(tx.as_mut())
    .await?;
    if deferred.is_some()
        && !super::dependencies::task_dependencies_satisfied(tx.as_mut(), task.id).await?
    {
        // An idempotent enqueue while waiting must preserve the suspension.
        return Ok(());
    }
    match crate::budgets::ai::ensure_run_admission_reservation_in_tx(
        tx,
        task.project_id,
        task.id,
        now,
    )
    .await
    .map_err(QueueError::from)?
    {
        BudgetGateDecision::Allow => {
            if let Some(id) = deferred {
                sqlx::query(
                    "UPDATE worker_commands SET dependency_deferred_at=NULL,updated_at=$2
                             WHERE id=$1 AND status='queued'",
                )
                .bind(id)
                .bind(now)
                .execute(tx.as_mut())
                .await?;
            }
            Ok(())
        }
        BudgetGateDecision::Wait => {
            // A suspended command may still exist after the estimate was
            // released. Its lock was acquired before entering the gate.
            if deferred.is_none() {
                cancel_queued_run_in_tx(
                    tx,
                    task.id,
                    EscalationSkipReason::BudgetInsufficient,
                    QueueActor::System,
                    now,
                )
                .await?;
            }
            Err(QueueError::BudgetUnavailable(
                "Task is waiting for AI budget capacity.",
            ))
        }
        BudgetGateDecision::Block => Err(QueueError::BudgetUnavailable(
            "Task is blocked by AI budget limits.",
        )),
    }
}

/// A claim or cancellation locks the command before the task. When the task
/// is already locked, distinguish an absent command from a busy one without
/// waiting in reverse order or aborting the caller's transaction.
pub(crate) async fn try_lock_run_admission(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
) -> Result<bool, QueueError> {
    let locked:Option<bool>=sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM worker_commands available WHERE available.id=c.id FOR UPDATE SKIP LOCKED)
         FROM worker_commands c WHERE c.task_id=$1 AND c.kind='run_task'
           AND c.status IN ('queued','claimed','running')")
        .bind(task).fetch_optional(tx.as_mut()).await?;
    Ok(locked.unwrap_or(true))
}

/// Budget decisions already own the task. Do not wait on a worker which
/// locked the command first, or cancel a run that has already started.
pub(crate) async fn cancel_queued_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
    reason: EscalationSkipReason,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if !try_lock_run_admission(tx, task).await? {
        return Err(QueueError::Conflict(
            "An active command is being updated. Refresh before retrying.",
        ));
    }
    if let Some(command) = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id=$1 AND kind='run_task' AND status='queued'",
    )
    .bind(task)
    .fetch_optional(tx.as_mut())
    .await?
    {
        cancel_command_with_reason_in_tx(tx, command, reason, actor, now).await?;
    }
    Ok(())
}

// Enqueue already owns the task. A claim can hold the requested key,
// including a terminal command still settling late usage, in reverse order.
fn command_lock_error(error: sqlx::Error) -> QueueError {
    if super::error::lock_unavailable(&error) {
        QueueError::Conflict("A command is being updated. Refresh before retrying.")
    } else {
        error.into()
    }
}

async fn command_by_key(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
) -> Result<Option<WorkerCommandRecord>, QueueError> {
    let sql = format!(
        "SELECT {COMMAND_COLUMNS} FROM worker_commands WHERE idempotency_key=$1 FOR UPDATE NOWAIT"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(command_lock_error)?;
    row.as_ref().map(map_command_row).transpose()
}

/// Enqueues a `run_task` command for a `Ready` task idempotently inside a transaction.
///
/// The command payload is redacted and capped before insert. The active command for the task (or
/// an existing row with the same idempotency key) is returned on replay; different content for a
/// reused key returns [`QueueError::IdempotencyConflict`].
///
/// # Errors
///
/// Returns validation/payload errors, [`QueueError::NotFound`], [`QueueError::Conflict`] when the
/// task is not ready or the project is archived, or database errors.
pub async fn enqueue_run_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueRunTaskRequest,
) -> Result<EnqueueOutcome, QueueError> {
    enqueue_run_task_with_store_in_tx(tx, request, None, None).await
}

/// Direct admissions start without locks. A pricing edit may already own
/// the project and need the task to reconcile an open budget wait. Lock in
/// that order, then check the task's current project and team under its lock.
pub(crate) async fn lock_admission_task(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    teams: Option<&[Uuid]>,
) -> Result<TaskRecord, QueueError> {
    let project: Uuid = sqlx::query_scalar(
        "SELECT p.id FROM projects p JOIN tasks t ON t.project_id=p.id
         WHERE t.id=$1 AND t.deleted_at IS NULL AND p.deleted_at IS NULL
           AND ($2::uuid[] IS NULL OR t.team_id=ANY($2))
         FOR NO KEY UPDATE OF p",
    )
    .bind(task_id)
    .bind(teams)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or(QueueError::NotFound("task"))?;
    lock_task_in_tx(tx, task_id)
        .await?
        .filter(|task| {
            task.project_id == project
                && teams.is_none_or(|ids| task.team_id.is_some_and(|team| ids.contains(&team)))
        })
        .ok_or(QueueError::NotFound("task"))
}

/// Standalone admissions must inspect the physical files before reserving
/// budget, including when reusing an existing command.
pub(super) async fn enqueue_run_task_with_store_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueRunTaskRequest,
    store: Option<&crate::artifacts::ArtifactStore>,
    clock: Option<&dyn crate::auth::Clock>,
) -> Result<EnqueueOutcome, QueueError> {
    let task = lock_admission_task(tx, request.task_id, None).await?;
    let evidence = super::evidence::check(tx, store, &task, None, request.now).await?;
    if let Some(reason) = evidence.reason() {
        return Err(QueueError::Conflict(reason));
    }
    let outcome = enqueue_locked_run_task_in_tx(tx, request, &task).await?;
    evidence.verify_files().await?;
    evidence.ensure_current(clock.map_or(request.now, |clock| request.now.max(clock.now())))?;
    Ok(outcome)
}

/// Internal continuations only. The caller has already checked the files
/// under the task lock in this transaction or is publishing those very files.
pub(crate) async fn enqueue_admitted_run_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueRunTaskRequest,
) -> Result<EnqueueOutcome, QueueError> {
    let task = lock_task_in_tx(tx, request.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    enqueue_locked_run_task_in_tx(tx, request, &task).await
}

/// A completed attempt and its feedback must survive a budget wait or block
/// on the next attempt. The caller has just transitioned this locked task to
/// Ready and checked any required evidence. Report the gate's actual status
/// in the event and audit even when it did not create a command.
pub(crate) async fn enqueue_retry_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &mut TaskRecord,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, QueueError> {
    let request = EnqueueRunTaskRequest {
        task_id: task.id,
        idempotency_key: None,
        payload: json!({}),
        priority: None,
        actor,
        now,
    };
    match enqueue_locked_run_task_in_tx(tx, &request, task).await {
        Ok(outcome) => Ok(Some(outcome.command.id)),
        Err(QueueError::BudgetUnavailable(_)) => {
            *task = load_task_in_tx(tx, task.id)
                .await?
                .ok_or(QueueError::NotFound("task"))?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_lines)]
async fn enqueue_locked_run_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueRunTaskRequest,
    task: &TaskRecord,
) -> Result<EnqueueOutcome, QueueError> {
    if let Some(key) = request.idempotency_key.as_deref()
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(QueueError::Validation(
            "Idempotency key must be 1..=300 characters.",
        ));
    }
    let mut payload = normalize_object_payload(&request.payload, MAX_PAYLOAD_BYTES)?;
    if task.status != TaskStatus::Ready {
        return Err(QueueError::Conflict(
            "Task must be ready before a run can be enqueued.",
        ));
    }
    if backs_study(tx, task).await? {
        return Err(QueueError::Conflict(STUDIO_DRAFT));
    }
    if task.pending_approver_id.is_some() {
        return Err(QueueError::Forbidden(
            "This submission requires explicit approval before starting.",
        ));
    }
    if let Some(reason) = super::evidence::held(tx, task).await? {
        return Err(QueueError::Conflict(reason));
    }
    if !try_lock_run_admission(tx, task.id).await? {
        return Err(QueueError::Conflict(
            "An active command is being updated. Refresh before retrying.",
        ));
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
    let priority = match request.priority {
        Some(priority) => {
            validate_priority(priority)?;
            priority
        }
        None => task.priority,
    };

    if let Some(key) = request.idempotency_key.as_deref()
        && let Some(existing) = command_by_key(tx, key.trim()).await?
    {
        if existing.kind == CommandKind::RunTask
            && existing.project_id == task.project_id
            && existing.task_id == Some(task.id)
            && existing.priority == priority
            && existing.payload == payload
        {
            if matches!(
                existing.status,
                CommandStatus::Queued | CommandStatus::Claimed | CommandStatus::Running
            ) {
                ensure_enqueue_reservation_in_tx(tx, task, request.now).await?;
            }
            return Ok(EnqueueOutcome {
                command: existing,
                replayed: true,
            });
        }
        return Err(QueueError::IdempotencyConflict(
            "Idempotency key was reused with a different command payload.",
        ));
    }

    let active_sql = format!(
        "SELECT {COMMAND_COLUMNS} FROM worker_commands \
         WHERE task_id = $1 AND kind = 'run_task' \
           AND status IN ('queued', 'claimed', 'running') FOR UPDATE"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(active_sql))
        .bind(task.id)
        .fetch_optional(tx.as_mut())
        .await?
    {
        ensure_enqueue_reservation_in_tx(tx, task, request.now).await?;
        return Ok(EnqueueOutcome {
            command: map_command_row(&row)?,
            replayed: true,
        });
    }

    // Every new run admission must hold an atomic whole-run (agent + reviewer) reservation before
    // the command exists; there is no unreserved queue path.
    ensure_enqueue_reservation_in_tx(tx, task, request.now).await?;

    // Reservation expiry, budget reconciliation, lease recovery and supervisor
    // retries may all recreate a command. An adopted task must never implicitly
    // become builder work. Only a fresh explicit adoption can select another SHA.
    if payload.get("verify_existing_sha").is_none()
        && let Some(previous) = sqlx::query_scalar::<_, Json<Value>>(
            "SELECT payload FROM worker_commands WHERE task_id=$1 AND kind='run_task'
             AND payload ? 'verify_existing_sha' ORDER BY id DESC LIMIT 1",
        )
        .bind(task.id)
        .fetch_optional(tx.as_mut())
        .await?
    {
        payload = previous.0;
        payload["ready_revision"] = json!(task.revision);
        payload["inherited"] = json!(true);
    }

    let next_epoch = task
        .queue_epoch
        .checked_add(1)
        .ok_or(QueueError::Internal("queue epoch overflow"))?;
    let idempotency_key = request.idempotency_key.clone().map_or_else(
        || format!("run_task:{}:{next_epoch}", task.id),
        |key| key.trim().to_owned(),
    );
    let command_id = Uuid::now_v7();
    let insert_sql = format!(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
         idempotency_key, payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, NULL, 'run_task', 'queued', $4, $5, $6, $7, $7) \
         RETURNING {COMMAND_COLUMNS}"
    );
    let insert_result = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(command_id)
        .bind(task.project_id)
        .bind(task.id)
        .bind(&idempotency_key)
        .bind(Json(payload.clone()))
        .bind(priority)
        .bind(request.now)
        .fetch_one(tx.as_mut())
        .await;
    let command = match insert_result {
        Ok(row) => map_command_row(&row)?,
        Err(error) if is_unique_violation(&error) => {
            return Err(QueueError::IdempotencyConflict(
                "Idempotency key was reused with a different command payload.",
            ));
        }
        Err(error) => return Err(QueueError::Database(error)),
    };
    sqlx::query("UPDATE tasks SET queue_epoch = $1 WHERE id = $2 AND status = 'ready'")
        .bind(next_epoch)
        .bind(task.id)
        .execute(tx.as_mut())
        .await?;
    record_audit_in_tx(
        tx,
        request.actor,
        "queue.run_task_enqueued",
        Some(command.project_id),
        "worker_command",
        command.id,
        json!({
            "task_id": command.task_id,
            "kind": command.kind.as_str(),
            "priority": command.priority,
            "idempotency_key": command.idempotency_key,
        }),
    )
    .await?;
    Ok(EnqueueOutcome {
        command,
        replayed: false,
    })
}

/// Enqueues a `merge_run` command for a run idempotently inside a transaction.
///
/// One active merge command per run is enforced by a partial unique index and row locks. A
/// completed merge command is returned idempotently on replay; a new attempt after failure must
/// use an explicit unique idempotency key.
///
/// # Errors
///
/// Returns validation/payload errors, [`QueueError::NotFound`], [`QueueError::Conflict`] for an
/// archived project or duplicate completed merge, or database errors.
pub async fn enqueue_merge_run_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueMergeRunRequest,
) -> Result<EnqueueOutcome, QueueError> {
    // Only the approval and recovery flows have the review and evidence.
    let linked: Option<bool> = sqlx::query_scalar(
        "SELECT t.design_handoff_id IS NOT NULL OR EXISTS (
           SELECT FROM task_evidence_holds dh WHERE dh.task_id=t.id)
           OR EXISTS(SELECT FROM task_capture_inputs i WHERE i.task_id=t.id)
         FROM tasks t JOIN runs r ON r.task_id=t.id
         WHERE r.id=$1 AND t.deleted_at IS NULL FOR UPDATE OF t",
    )
    .bind(request.run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    if linked == Some(true) {
        return Err(QueueError::Conflict(
            "A task with Design or Capture inputs must go through review before merge.",
        ));
    }
    enqueue_approved_merge_in_tx(tx, request).await
}

/// Called from approval and lease recovery. A recovered merge keeps its
/// original run and must pass the evidence check again at claim.
#[allow(clippy::too_many_lines)]
pub(crate) async fn enqueue_approved_merge_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueMergeRunRequest,
) -> Result<EnqueueOutcome, QueueError> {
    if let Some(key) = request.idempotency_key.as_deref()
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(QueueError::Validation(
            "Idempotency key must be 1..=300 characters.",
        ));
    }
    let payload = normalize_object_payload(&request.payload, MAX_PAYLOAD_BYTES)?;
    let task_id: Option<Uuid> = sqlx::query_scalar("SELECT task_id FROM runs WHERE id = $1")
        .bind(request.run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let task_id = task_id.ok_or(QueueError::NotFound("run"))?;
    let task = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, request.run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if !task.kind.automerge_permitted() {
        return Err(QueueError::Conflict("This task kind cannot be merged."));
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
    let priority = match request.priority {
        Some(priority) => {
            validate_priority(priority)?;
            priority
        }
        // Policy-required merge finalization must outrank planner-scheduled run_task commands
        // (whose top planned priority is 999_999) so autonomous merges can never starve.
        None => 1_000_000,
    };
    let default_key = format!("merge_run:{}", run.id);
    let requested_key = request
        .idempotency_key
        .as_deref()
        .map_or_else(|| default_key.clone(), |key| key.trim().to_owned());
    if let Some(existing) = command_by_key(tx, &requested_key).await? {
        if existing.kind == CommandKind::MergeRun
            && existing.run_id == Some(run.id)
            && existing.project_id == task.project_id
            && existing.task_id == Some(task.id)
            && existing.priority == priority
            && existing.payload == payload
        {
            return Ok(EnqueueOutcome {
                command: existing,
                replayed: true,
            });
        }
        return Err(QueueError::IdempotencyConflict(
            "Idempotency key was reused with a different command payload.",
        ));
    }

    let active_sql = format!(
        "SELECT {COMMAND_COLUMNS} FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' \
           AND status IN ('queued', 'claimed', 'running') FOR UPDATE NOWAIT"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(active_sql))
        .bind(run.id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(command_lock_error)?
    {
        return Ok(EnqueueOutcome {
            command: map_command_row(&row)?,
            replayed: true,
        });
    }
    let completed_sql = format!(
        "SELECT {COMMAND_COLUMNS} FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' AND status = 'completed' \
         ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(completed_sql))
        .bind(run.id)
        .fetch_optional(tx.as_mut())
        .await?
    {
        let existing = map_command_row(&row)?;
        if existing.idempotency_key == requested_key {
            return Ok(EnqueueOutcome {
                command: existing,
                replayed: true,
            });
        }
        return Err(QueueError::Conflict(
            "Run already has a completed merge command.",
        ));
    }

    let command_id = Uuid::now_v7();
    let insert_sql = format!(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
         idempotency_key, payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'merge_run', 'queued', $5, $6, $7, $8, $8) \
         RETURNING {COMMAND_COLUMNS}"
    );
    let insert_result = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(command_id)
        .bind(task.project_id)
        .bind(task.id)
        .bind(run.id)
        .bind(&requested_key)
        .bind(Json(payload))
        .bind(priority)
        .bind(request.now)
        .fetch_one(tx.as_mut())
        .await;
    let command = match insert_result {
        Ok(row) => map_command_row(&row)?,
        Err(error) if is_unique_violation(&error) => {
            return Err(QueueError::IdempotencyConflict(
                "Idempotency key or active merge command already exists.",
            ));
        }
        Err(error) => return Err(QueueError::Database(error)),
    };
    record_audit_in_tx(
        tx,
        request.actor,
        "queue.merge_run_enqueued",
        Some(command.project_id),
        "worker_command",
        command.id,
        json!({
            "run_id": run.id,
            "task_id": task.id,
            "kind": command.kind.as_str(),
            "priority": command.priority,
            "idempotency_key": command.idempotency_key,
        }),
    )
    .await?;
    Ok(EnqueueOutcome {
        command,
        replayed: false,
    })
}

/// Inserts a review decision row, emits a `review.decision` event and records an audit row.
///
/// # Errors
///
/// Returns validation errors, [`QueueError::NotFound`] for unknown runs, or database errors.
#[allow(clippy::too_many_lines)]
pub async fn insert_review_decision_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &InsertReviewDecisionInput,
) -> Result<ReviewDecisionRecord, QueueError> {
    let run_task_id: Option<Uuid> = sqlx::query_scalar("SELECT task_id FROM runs WHERE id = $1")
        .bind(input.run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let run_task_id = run_task_id.ok_or(QueueError::NotFound("run"))?;
    if run_task_id != input.task_id {
        return Err(QueueError::Validation(
            "Review decision task must match the run task.",
        ));
    }
    if input.source == crate::queue::model::ReviewDecisionSource::Human
        && input.actor_account_id.is_none()
    {
        return Err(QueueError::Validation(
            "Human review decisions require an actor account id.",
        ));
    }
    if !input.findings.is_array() {
        return Err(QueueError::Validation(
            "Review findings must be a JSON array.",
        ));
    }
    if !input.policy_snapshot.is_object() {
        return Err(QueueError::Validation(
            "Review policy snapshot must be a JSON object.",
        ));
    }
    let (findings, policy_snapshot) = decision::evidence(input)?;
    let feedback = input.feedback.as_deref().map(|text| {
        let redacted = atrium_core::redaction::RedactionConfig::default()
            .with_max_chars(16_000)
            .redact_text(text);
        atrium_core::redaction::bound_text(&redacted, 16_000)
    });
    let id = Uuid::now_v7();
    let sql = format!(
        "INSERT INTO review_decisions (id, run_id, task_id, source, actor_account_id, \
         verdict, feedback, feedback_signature, findings, policy_snapshot, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         RETURNING {REVIEW_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(input.run_id)
        .bind(input.task_id)
        .bind(input.source.as_str())
        .bind(input.actor_account_id)
        .bind(input.verdict.as_str())
        .bind(feedback.as_deref())
        .bind(input.feedback_signature.as_deref())
        .bind(Json(findings))
        .bind(Json(policy_snapshot))
        .bind(input.now)
        .fetch_one(tx.as_mut())
        .await?;
    let decision = map_review_row(&row)?;
    let project_id = task_project_id_in_tx(tx, input.task_id).await?;

    let mut payload = json!({
        "decision_id": decision.id,
        "run_id": decision.run_id,
        "task_id": decision.task_id,
        "source": decision.source.as_str(),
        "verdict": decision.verdict.as_str(),
    });
    if let Some(signature) = &decision.feedback_signature
        && let Some(object) = payload.as_object_mut()
    {
        object.insert(
            "feedback_signature".to_owned(),
            Value::String(signature.clone()),
        );
    }
    let event = NewEvent::new(
        "review.decision",
        Some(project_id),
        input.actor,
        payload,
        input.now,
    )
    .with_links(Some(input.task_id), Some(input.run_id), None)
    .with_resource("review_decision", decision.id.to_string(), Some(1));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        input.actor,
        "review.decision_recorded",
        Some(project_id),
        "review_decision",
        decision.id,
        json!({
            "run_id": decision.run_id,
            "task_id": decision.task_id,
            "source": decision.source.as_str(),
            "verdict": decision.verdict.as_str(),
        }),
    )
    .await?;
    Ok(decision)
}

/// Re-check the restriction after locking the command. The supervisor may already
/// own the loop and need this command, so skip a contended loop until the next claim.
/// Distinguish a locked row from a legacy project that has no loop row yet.
/// Non-task queues pass `None` even when their job links to a task.
pub(crate) async fn loop_permits_claim_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    loop_permits_work_in_tx(tx, project_id, task, None, now).await
}

/// A task link on a preview grants no permission to run the task, or vice versa.
pub(crate) async fn loop_permits_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    job_id: Uuid,
    attempts_used: u32,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    loop_permits_work_in_tx(tx, project_id, None, Some((job_id, attempts_used)), now).await
}

async fn loop_permits_work_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task: Option<Uuid>,
    generation: Option<(Uuid, u32)>,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id=$1 AND status='active' \
           AND deleted_at IS NULL FOR KEY SHARE SKIP LOCKED) \
           AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=$1 AND ps.enabled \
             AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$3)) \
           AND COALESCE( \
           (SELECT state = 'active' AND (deadline_at IS NULL OR deadline_at > $3) \
             AND (only_task_id IS NULL OR (only_task_id = $2 AND $2 IS NOT NULL AND deadline_at IS NOT NULL)) \
             AND (only_generation_job_id IS NULL OR (only_generation_job_id = $4 AND $4 IS NOT NULL \
               AND generation_attempts_used::bigint = $5 AND deadline_at IS NOT NULL)) \
            FROM project_loops WHERE project_id = $1 FOR SHARE SKIP LOCKED), \
           NOT EXISTS(SELECT 1 FROM project_loops WHERE project_id = $1))",
    )
    .bind(project_id).bind(task).bind(now)
    .bind(generation.map(|(job, _)| job))
    .bind(generation.map(|(_, used)| i64::from(used)))
    .fetch_one(tx.as_mut()).await?;
    Ok(allowed)
}

/// Creates a project loop row when missing (idempotent).
///
/// # Errors
///
/// Returns [`QueueError::NotFound`] for an unknown project or database errors.
pub async fn ensure_project_loop_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<ProjectLoopRecord, QueueError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = $1 AND deleted_at IS NULL)",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await?;
    if !exists {
        return Err(QueueError::NotFound("project"));
    }
    sqlx::query(
        "INSERT INTO project_loops (project_id, state, updated_at) VALUES ($1, 'active', $2) \
         ON CONFLICT (project_id) DO NOTHING",
    )
    .bind(project_id)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    fetch_project_loop_in_tx(tx, project_id)
        .await?
        .ok_or(QueueError::Internal("project loop"))
}

/// Loads a project loop row inside a transaction.
///
/// # Errors
///
/// Returns database errors or [`QueueError::CorruptRow`].
pub async fn fetch_project_loop_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<Option<ProjectLoopRecord>, QueueError> {
    let sql = format!("SELECT {LOOP_COLUMNS} FROM project_loops WHERE project_id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_loop_row).transpose()
}

/// Persists project loop state with a revision guard, emitting `loop.updated` and audit rows.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`] or database errors.
pub async fn set_project_loop_state_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &crate::queue::model::SetProjectLoopStateRequest,
) -> Result<ProjectLoopRecord, QueueError> {
    apply_project_loop_transition_in_tx(
        tx,
        request.project_id,
        request.state,
        request.expected_revision,
        request.actor_account_id,
        request.now,
        &crate::queue::model::ProjectLoopTransitionOptions::default(),
    )
    .await
}

/// Formats a database timestamp as the canonical wire timestamp string for event/audit payloads.
fn loop_timestamp_payload(value: OffsetDateTime) -> Option<String> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000).ok()?;
    atrium_contracts::time::Timestamp::from_unix_millis(millis)
        .ok()
        .map(|timestamp| timestamp.to_string())
}

/// Persists a project loop transition with optional stop metadata and deadline semantics.
///
/// `stopped` writes `stop_reason`/`stop_detail`/`stopped_at`/`stopped_by` (default reason
/// `stopped_by_human`) and keeps the deadline as history. Any non-stopped transition clears the
/// stop metadata. Transitioning to `active` sets the repeated-failure streak scope (`started_at`)
/// when coming from a non-active state, applies an explicit `deadline_at` when supplied, and
/// otherwise preserves a still-future deadline (absolute across `stopped`; shifted by the paused
/// duration for `paused`) while clearing an elapsed deadline. A restricted task keeps its absolute
/// deadline across pauses; after expiry a new deadline must be explicitly supplied before resuming
/// the selected task.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`] or database errors.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn apply_project_loop_transition_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    state: ProjectLoopState,
    expected_revision: Option<u64>,
    actor_account_id: Option<Uuid>,
    now: OffsetDateTime,
    options: &crate::queue::model::ProjectLoopTransitionOptions,
) -> Result<ProjectLoopRecord, QueueError> {
    let current = ensure_project_loop_in_tx(tx, project_id, now).await?;
    if let Some(expected) = expected_revision
        && expected != current.revision
    {
        return Err(QueueError::RevisionConflict {
            current: current.revision,
        });
    }
    let locked_sql = format!(
        "SELECT {LOOP_COLUMNS}, paused_by_schedule FROM project_loops WHERE project_id = $1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(locked_sql))
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::NotFound("project loop"))?;
    let locked = map_loop_row(&row)?;
    if let Some(expected) = expected_revision
        && expected != locked.revision
    {
        return Err(QueueError::RevisionConflict {
            current: locked.revision,
        });
    }

    let (only_task_id, only_generation_job_id, generation_attempts_used) = match options.selection {
        LoopSelection::Preserve => (
            locked.only_task_id,
            locked.only_generation_job_id,
            locked.generation_attempts_used,
        ),
        LoopSelection::Only(id) => (Some(id), None, None),
        LoopSelection::Generation(id, used) => (None, Some(id), Some(used)),
        LoopSelection::All => (None, None, None),
    };
    let restricted = only_task_id.is_some() || only_generation_job_id.is_some();
    if state == ProjectLoopState::Active
        && only_generation_job_id.is_some()
        && options.selection == LoopSelection::Preserve
    {
        // A generic resume (including Ops) cannot authorize a preview after
        // the operator stopped it. A schedule may lift only its own pause,
        // keeping the original absolute deadline and attempt limit.
        let schedule_resume = actor_account_id.is_none()
            && locked.state == ProjectLoopState::Paused
            && row.try_get::<bool, _>("paused_by_schedule")?;
        if !schedule_resume {
            return Err(QueueError::Conflict(
                "Choose the current preview again, select a task, or explicitly resume all work.",
            ));
        }
    }
    if restricted
        && options.selection == LoopSelection::Preserve
        && options.deadline_at.is_some()
        && options.deadline_at != locked.deadline_at
    {
        return Err(QueueError::Conflict(
            "Changing a restricted deadline requires a new selection with the current revision.",
        ));
    }
    if options.selection != LoopSelection::Preserve {
        if options.selection == LoopSelection::All
            && !options
                .deadline_at
                .is_some_and(|until| until > now && until <= now + time::Duration::hours(1))
        {
            return Err(QueueError::Conflict(
                "Resuming all work requires an explicit deadline within one hour.",
            ));
        }
        if state != ProjectLoopState::Active
            || actor_account_id.is_none()
            || expected_revision.is_none()
            || !matches!(
                locked.state,
                ProjectLoopState::Paused | ProjectLoopState::Stopped
            )
        {
            return Err(QueueError::Conflict(
                "Changing task scope requires a versioned operator resume.",
            ));
        }
        let busy: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM worker_commands WHERE project_id=$1 AND status IN ('claimed','running')) \
             OR EXISTS(SELECT 1 FROM autonomy_sessions WHERE project_id=$1 AND state IN ('starting','running','finalizing')) \
             OR ($2 AND (EXISTS(SELECT FROM checkout_sync_jobs WHERE project_id=$1 AND status='running') \
                OR EXISTS(SELECT FROM environment_push_observations WHERE project_id=$1 \
                           AND poll_id IS NOT NULL AND poll_until>clock_timestamp())))",
        ).bind(project_id).bind(only_generation_job_id.is_some()).fetch_one(tx.as_mut()).await?;
        if busy {
            return Err(QueueError::Conflict(
                "Wait for the project's active work to finish before changing scope.",
            ));
        }
    }

    let (next_stop_reason, next_stop_detail, next_stopped_at, next_stopped_by) = if state
        == ProjectLoopState::Stopped
    {
        let reason = options
            .stop_reason
            .unwrap_or(crate::queue::model::ProjectLoopStopReason::StoppedByHuman);
        let detail = options
            .stop_detail
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| {
                let redacted = atrium_core::redaction::RedactionConfig::default().redact_text(text);
                atrium_core::redaction::bound_text(
                    &redacted,
                    atrium_contracts::ops::MAX_LOOP_STOP_DETAIL_CHARS,
                )
            });
        (Some(reason), detail, Some(now), actor_account_id)
    } else {
        (None, None, None, None)
    };

    let next_deadline_at = match state {
        ProjectLoopState::Stopped | ProjectLoopState::Paused | ProjectLoopState::Draining => {
            locked.deadline_at
        }
        ProjectLoopState::Active => {
            if let Some(explicit) = options.deadline_at {
                Some(explicit)
            } else if restricted {
                // The operator authorized one selection until an absolute time. A pause
                // (manual or scheduled) never grants extra time or clears this limit.
                locked.deadline_at
            } else {
                let candidate = match locked.state {
                    ProjectLoopState::Paused => locked.deadline_at.map(|deadline| {
                        let paused_for = now - locked.updated_at;
                        if paused_for.is_positive() {
                            deadline + paused_for
                        } else {
                            deadline
                        }
                    }),
                    ProjectLoopState::Active
                    | ProjectLoopState::Draining
                    | ProjectLoopState::Stopped => locked.deadline_at,
                };
                candidate.filter(|deadline| *deadline > now)
            }
        }
    };

    if state == ProjectLoopState::Active
        && restricted
        && !next_deadline_at
            .is_some_and(|until| until > now && until <= now + time::Duration::days(1))
    {
        return Err(QueueError::Conflict(
            "A restricted loop needs a future deadline within 24 hours.",
        ));
    }
    let next_started_at =
        if state == ProjectLoopState::Active && locked.state != ProjectLoopState::Active {
            Some(now)
        } else {
            locked.started_at
        };

    let locking_revision =
        i64::try_from(locked.revision).map_err(|_| QueueError::Internal("revision"))?;
    let update_sql = format!(
        "UPDATE project_loops SET state = $1, pause_reason = NULL, pause_detail = NULL, consecutive_configuration_failures = 0, revision = revision + 1, updated_by = $2, \
         paused_by_schedule = false, stop_reason = $3, stop_detail = $4, stopped_at = $5, \
         stopped_by = $6, deadline_at = $7, started_at = $8, updated_at = $9, only_task_id = $12, \
         only_generation_job_id = $13, generation_attempts_used = $14, \
         active_autonomy_session_id = CASE WHEN $1 = 'active' \
             THEN active_autonomy_session_id ELSE NULL END \
         WHERE project_id = $10 AND revision = $11 \
         RETURNING {LOOP_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(state.as_str())
        .bind(actor_account_id)
        .bind(next_stop_reason.map(ProjectLoopStopReason::as_str))
        .bind(next_stop_detail.as_deref())
        .bind(next_stopped_at)
        .bind(next_stopped_by)
        .bind(next_deadline_at)
        .bind(next_started_at)
        .bind(now)
        .bind(project_id)
        .bind(locking_revision)
        .bind(only_task_id)
        .bind(only_generation_job_id)
        .bind(generation_attempts_used)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Err(QueueError::RevisionConflict {
            current: locked.revision,
        });
    };
    let updated = map_loop_row(&row)?;
    let actor = actor_account_id.map_or(QueueActor::System, QueueActor::User);
    let mut payload = json!({
        "state": updated.state.as_str(),
        "task_restricted": updated.only_task_id.is_some(),
        "generation_restricted": updated.only_generation_job_id.is_some(),
        "pause_reason": updated.pause_reason,
        "pause_detail": updated.pause_detail,
        "previous_state": locked.state.as_str(),
        "revision": updated.revision,
    });
    if let Some(object) = payload.as_object_mut() {
        if let Some(account_id) = updated.updated_by {
            object.insert(
                "updated_by".to_owned(),
                Value::String(account_id.to_string()),
            );
        }
        if let Some(reason) = updated.stop_reason {
            object.insert(
                "stop_reason".to_owned(),
                Value::String(reason.as_str().to_owned()),
            );
        }
        if let Some(detail) = updated.stop_detail.as_deref() {
            object.insert("stop_detail".to_owned(), Value::String(detail.to_owned()));
        }
        if let Some(stopped_at) = updated.stopped_at.and_then(loop_timestamp_payload) {
            object.insert("stopped_at".to_owned(), Value::String(stopped_at));
        }
        if let Some(stopped_by) = updated.stopped_by {
            object.insert(
                "stopped_by".to_owned(),
                Value::String(stopped_by.to_string()),
            );
        }
        if let Some(deadline_at) = updated.deadline_at.and_then(loop_timestamp_payload) {
            object.insert("deadline_at".to_owned(), Value::String(deadline_at));
        }
    }
    let event = NewEvent::new(
        "loop.updated",
        Some(updated.project_id),
        actor,
        payload.clone(),
        now,
    )
    .with_resource(
        "project_loop",
        updated.project_id.to_string(),
        Some(updated.revision),
    );
    append_event_in_tx(tx, &event).await?;
    let mut audit_metadata = json!({
        "state": updated.state.as_str(),
        "only_task_id": updated.only_task_id,
        "previous_only_task_id": locked.only_task_id,
        "only_generation_job_id": updated.only_generation_job_id,
        "generation_attempts_used": updated.generation_attempts_used,
        "previous_only_generation_job_id": locked.only_generation_job_id,
        "previous_state": locked.state.as_str(),
        "revision": updated.revision,
    });
    if let Some(object) = audit_metadata.as_object_mut() {
        if let Some(reason) = updated.stop_reason {
            object.insert(
                "stop_reason".to_owned(),
                Value::String(reason.as_str().to_owned()),
            );
        }
        if let Some(detail) = updated.stop_detail.as_deref() {
            object.insert("stop_detail".to_owned(), Value::String(detail.to_owned()));
        }
        if let Some(deadline_at) = updated.deadline_at.and_then(loop_timestamp_payload) {
            object.insert("deadline_at".to_owned(), Value::String(deadline_at));
        }
    }
    record_audit_in_tx(
        tx,
        actor,
        "loop.updated",
        Some(updated.project_id),
        "project_loop",
        updated.project_id,
        audit_metadata,
    )
    .await?;
    Ok(updated)
}

/// Parses and returns a persisted task kind for helper callers.
#[must_use]
pub fn task_kind_from_str(value: &str) -> Option<TaskKind> {
    parse_task_kind(value)
}

/// Parses and returns a persisted task status for helper callers.
#[must_use]
pub fn task_status_from_str(value: &str) -> Option<TaskStatus> {
    parse_task_status(value)
}
