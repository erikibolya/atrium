//! Transaction-scoped persistence helpers for tasks, runs, commands, events, review decisions and
//! project loops.
//!
//! All helpers take an existing `sqlx::Transaction` so state transitions, append-only events,
//! audit rows and follow-up queue commands commit or roll back atomically. Public helpers are
//! intended for P2-06 completion hooks and P2-07 HTTP handlers; they never duplicate state-machine
//! rules, which are delegated to `atrium-core`.

use std::collections::BTreeSet;

use atrium_core::{
    FailureReason, ParentGoalStatusRule, RunStateMachine, RunStatus, TaskKind, TaskStateMachine,
    TaskStatus, classify_failure,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditRecord, AuditRepository};
use crate::queue::dependencies::{
    hydrate_task_dependency, sync_task_dependencies_in_tx, validate_task_dependency_ids,
};
use crate::queue::error::{QueueError, is_unique_violation};
use crate::queue::model::{
    CancelTaskRequest, CommandKind, CommandStatus, CreateTaskInput, EnqueueMergeRunRequest,
    EnqueueOutcome, EnqueueRunTaskRequest, EventRecord, InsertReviewDecisionInput,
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
/// existing row with identical type and payload, the existing row is returned (idempotent replay);
/// a differing payload is a typed [`QueueError::IdempotencyConflict`].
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
    if let Some(key) = dedupe_key {
        if key.is_empty() || key.len() > 256 {
            return Err(QueueError::Validation(
                "Dedupe key must be 1..=256 characters.",
            ));
        }
        if let Some(existing) = find_event_by_dedupe_key_in_tx(tx, key).await? {
            if event_matches_replay(&existing, event, &payload) {
                return Ok(existing);
            }
            return Err(QueueError::IdempotencyConflict(
                "Dedupe key was reused with a different event payload.",
            ));
        }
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
         RETURNING {EVENT_COLUMNS}"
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
        .bind(Json(payload.clone()))
        .bind(dedupe_key)
        .bind(event.occurred_at)
        .fetch_one(tx.as_mut())
        .await;
    match result {
        Ok(row) => map_event_row(&row),
        Err(error) if is_unique_violation(&error) => {
            if let Some(key) = dedupe_key
                && let Some(existing) = find_event_by_dedupe_key_in_tx(tx, key).await?
            {
                if event_matches_replay(&existing, event, &payload) {
                    return Ok(existing);
                }
                return Err(QueueError::IdempotencyConflict(
                    "Dedupe key was reused with a different event payload.",
                ));
            }
            Err(QueueError::Conflict("Event could not be appended."))
        }
        Err(error) => Err(QueueError::Database(error)),
    }
}

fn event_matches_replay(existing: &EventRecord, event: &NewEvent, payload: &Value) -> bool {
    existing.event_type == event.event_type
        && existing.payload == *payload
        && existing.project_id == event.project_id
        && existing.task_id == event.task_id
        && existing.run_id == event.run_id
        && existing.worker_id == event.worker_id
        && existing.command_id == event.command_id
        && existing.worker_seq == event.worker_seq
}

async fn find_event_by_dedupe_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
) -> Result<Option<EventRecord>, QueueError> {
    let sql = format!("SELECT {EVENT_COLUMNS} FROM events WHERE dedupe_key = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_event_row).transpose()
}

/// Records an audit event inside the caller's transaction.
///
/// # Errors
///
/// Returns [`QueueError::Internal`] when audit validation or persistence fails; the caller's
/// transaction must be rolled back so state changes and audit cannot diverge.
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
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|_| QueueError::Internal("audit write failed"))?;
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
    pub record: WorkerCommandRecord,
    pub lease_token_hash: Option<String>,
}

pub(crate) async fn lock_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
) -> Result<Option<LockedCommand>, QueueError> {
    let sql = format!(
        "SELECT {COMMAND_COLUMNS}, lease_token_hash FROM worker_commands WHERE id = $1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(LockedCommand {
        record: map_command_row(&row)?,
        lease_token_hash: row.try_get("lease_token_hash")?,
    }))
}

pub(crate) async fn load_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
) -> Result<Option<WorkerCommandRecord>, QueueError> {
    let sql = format!("SELECT {COMMAND_COLUMNS} FROM worker_commands WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_command_row).transpose()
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
#[allow(clippy::too_many_lines)]
pub async fn transition_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &TaskTransitionInput,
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
    let next = TaskStateMachine::transition(task.status, input.to, task.kind)
        .map_err(|_| QueueError::Conflict("Task transition is not allowed."))?;
    if next != input.to {
        return Err(QueueError::Conflict("Task transition is not allowed."));
    }
    let reason = normalize_reason(input.reason.as_deref());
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
    if next.is_closed()
        && let Some(parent_id) = task.parent_id
    {
        reconcile_ancestor_goals_after_child_closed_in_tx(
            tx,
            Some(parent_id),
            task.id,
            next,
            input.actor,
            input.now,
        )
        .await?;
    }
    Ok(updated)
}

/// Completes ancestor goals whose children are all closed after a task reaches a terminal state.
async fn reconcile_ancestor_goals_after_child_closed_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    mut parent_id: Option<Uuid>,
    trigger_task_id: Uuid,
    trigger_status: TaskStatus,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let mut depth = 0_u32;
    let mut child_status = trigger_status;
    while let Some(id) = parent_id {
        depth += 1;
        if depth > 128 {
            return Err(QueueError::Internal("goal ancestor depth"));
        }
        let Some(parent) = lock_task_in_tx(tx, id).await? else {
            break;
        };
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
        let Some(next) = ParentGoalStatusRule::next(parent.status, &child_statuses) else {
            break;
        };
        let sql = format!(
            "UPDATE tasks SET status = $2, revision = revision + 1, \
             updated_by = COALESCE($3, updated_by), updated_at = $4 \
             WHERE id = $1 AND deleted_at IS NULL RETURNING {TASK_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(parent.id)
            .bind(next.as_str())
            .bind(actor.account_id())
            .bind(now)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(QueueError::NotFound("task"))?;
        let updated = map_task_row(&row)?;
        let payload = json!({
            "from_status": parent.status.as_str(),
            "to_status": next.as_str(),
            "reason": "child_closed",
            "trigger_task_id": trigger_task_id,
            "trigger_status": child_status.as_str(),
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
        parent_id = updated.parent_id;
        child_status = next;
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
    let normalized_message = normalize_verify_output(input.failure_message.as_deref());
    let terminal = next.is_terminal();

    let sql = "UPDATE runs SET status = $1, failure_class = $2, failure_reason = $3, \
         verify_output = COALESCE($4, verify_output), \
         finished_at = CASE WHEN $5 THEN $6 ELSE finished_at END, \
         revision = revision + 1, updated_at = $6 \
         WHERE id = $7 AND status = $8 AND revision = $9 \
         RETURNING id";
    let updated_id: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(next.as_str())
        .bind(failure_class.map(atrium_core::FailureClass::as_str))
        .bind(failure_reason.map(FailureReason::as_str))
        .bind(normalized_message.as_deref())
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
#[allow(clippy::too_many_lines)]
pub async fn create_task_with_dependencies_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateTaskInput,
    depends_on_task_ids: &[Uuid],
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
    if let Some(parent_id) = input.parent_id {
        let parent_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL")
                .bind(parent_id)
                .fetch_optional(tx.as_mut())
                .await?;
        if parent_project != Some(input.project_id) {
            return Err(QueueError::Validation(
                "Parent task must exist in the same project.",
            ));
        }
    }

    let id = Uuid::now_v7();
    let created_by = input.actor.account_id();
    let sql = format!(
        "INSERT INTO tasks (id, project_id, parent_id, team_id, required_capabilities, title, \
         description, kind, status, priority, role_key, acceptance_criteria, retry_guidance, \
         created_by, updated_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'backlog', $9, $10, $11, $12, $13, $13, $14, $14) \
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
        .bind(input.role_key.as_deref())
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
        }),
    )
    .await?;
    Ok(task)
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
    let normalized_capabilities = match &input.required_capabilities {
        Some(tags) => Some(validate_capability_requirements(tags)?),
        None => None,
    };
    if let Some(team_id) = input.team_id {
        validate_task_team_scope_in_tx(tx, task.project_id, team_id).await?;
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
        if parent_id == task.id {
            return Err(QueueError::Validation("A task cannot be its own parent."));
        }
        let parent_project: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL")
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

/// Cancels a task, its active commands and their active runs atomically and idempotently.
///
/// # Errors
///
/// Returns [`QueueError::NotFound`], [`QueueError::RevisionConflict`], or
/// [`QueueError::Conflict`] for already-terminal tasks that are not cancelled.
#[allow(clippy::too_many_lines)]
pub async fn cancel_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &CancelTaskRequest,
) -> Result<crate::queue::model::TaskCancelOutcome, QueueError> {
    let task = lock_task_in_tx(tx, request.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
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
            replayed: true,
        });
    }
    if task.status == TaskStatus::Done {
        return Err(QueueError::Conflict("Completed tasks cannot be cancelled."));
    }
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

    let active_command_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM worker_commands \
         WHERE task_id = $1 AND status IN ('queued', 'claimed', 'running') \
         ORDER BY created_at ASC, id ASC FOR UPDATE",
    )
    .bind(task.id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut cancelled_commands = Vec::with_capacity(active_command_ids.len());
    for command_id in active_command_ids {
        let command = load_command_in_tx(tx, command_id)
            .await?
            .ok_or(QueueError::Internal("command reload"))?;
        if let Some(run_id) = command.run_id {
            let run = lock_run_in_tx(tx, run_id).await?;
            if let Some(run) = run
                && !run.status.is_terminal()
                && RunStateMachine::can_transition(run.status, RunStatus::Cancelled)
            {
                let transition = RunTransitionInput {
                    run_id: run.id,
                    expected_status: Some(run.status),
                    expected_revision: Some(run.revision),
                    to: RunStatus::Cancelled,
                    failure_reason: None,
                    failure_feedback: None,
                    failure_message: None,
                    actor: request.actor,
                    now: request.now,
                };
                transition_run_in_tx(tx, &transition).await?;
            }
        }
        let update_sql = format!(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $2, \
             lease_token_hash = NULL \
             WHERE id = $3 AND status IN ('queued', 'claimed', 'running') \
             RETURNING {COMMAND_COLUMNS}"
        );
        let updated = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(request.now)
            .bind(request.now)
            .bind(command.id)
            .fetch_optional(tx.as_mut())
            .await?;
        if let Some(row) = updated {
            cancelled_commands.push(map_command_row(&row)?);
        }
    }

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
            "cancelled_command_count": cancelled_commands.len(),
        }),
    )
    .await?;
    if let Some(parent_id) = task.parent_id {
        reconcile_ancestor_goals_after_child_closed_in_tx(
            tx,
            Some(parent_id),
            task.id,
            TaskStatus::Cancelled,
            request.actor,
            request.now,
        )
        .await?;
    }

    Ok(crate::queue::model::TaskCancelOutcome {
        task: updated_task,
        cancelled_commands,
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
    let locked = lock_command_in_tx(tx, command_id)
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
    let sql = format!(
        "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $2, \
         lease_token_hash = NULL \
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
#[allow(clippy::too_many_lines)]
pub async fn enqueue_run_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &EnqueueRunTaskRequest,
) -> Result<EnqueueOutcome, QueueError> {
    if let Some(key) = request.idempotency_key.as_deref()
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(QueueError::Validation(
            "Idempotency key must be 1..=300 characters.",
        ));
    }
    let payload = normalize_object_payload(&request.payload, MAX_PAYLOAD_BYTES)?;
    let task = lock_task_in_tx(tx, request.task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    if task.status != TaskStatus::Ready {
        return Err(QueueError::Conflict(
            "Task must be ready before a run can be enqueued.",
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

    if let Some(key) = request.idempotency_key.as_deref() {
        let sql = format!(
            "SELECT {COMMAND_COLUMNS} FROM worker_commands WHERE idempotency_key = $1 FOR UPDATE"
        );
        if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(key.trim())
            .fetch_optional(tx.as_mut())
            .await?
        {
            let existing = map_command_row(&row)?;
            if existing.kind == CommandKind::RunTask
                && existing.project_id == task.project_id
                && existing.task_id == task.id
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
        return Ok(EnqueueOutcome {
            command: map_command_row(&row)?,
            replayed: true,
        });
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
#[allow(clippy::too_many_lines)]
pub async fn enqueue_merge_run_in_tx(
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
    if let Some(key) = request.idempotency_key.as_deref() {
        let sql = format!(
            "SELECT {COMMAND_COLUMNS} FROM worker_commands WHERE idempotency_key = $1 FOR UPDATE"
        );
        if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(key.trim())
            .fetch_optional(tx.as_mut())
            .await?
        {
            let existing = map_command_row(&row)?;
            if existing.kind == CommandKind::MergeRun
                && existing.run_id == Some(run.id)
                && existing.project_id == task.project_id
                && existing.task_id == task.id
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
    } else {
        let sql = format!(
            "SELECT {COMMAND_COLUMNS} FROM worker_commands WHERE idempotency_key = $1 FOR UPDATE"
        );
        if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&requested_key)
            .fetch_optional(tx.as_mut())
            .await?
        {
            let existing = map_command_row(&row)?;
            if existing.kind == CommandKind::MergeRun
                && existing.run_id == Some(run.id)
                && existing.project_id == task.project_id
                && existing.task_id == task.id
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
    }

    let active_sql = format!(
        "SELECT {COMMAND_COLUMNS} FROM worker_commands \
         WHERE run_id = $1 AND kind = 'merge_run' \
           AND status IN ('queued', 'claimed', 'running') FOR UPDATE"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(active_sql))
        .bind(run.id)
        .fetch_optional(tx.as_mut())
        .await?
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
    let findings = crate::queue::model::normalize_json_value(&input.findings, 131_072)?;
    let policy_snapshot = normalize_object_payload(&input.policy_snapshot, MAX_PAYLOAD_BYTES)?;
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
/// otherwise preserves a still-future deadline (shifted by the paused duration for `paused`) while
/// clearing an elapsed deadline so a resume never immediately re-trips the deadline gate.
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
    let locked_sql =
        format!("SELECT {LOOP_COLUMNS} FROM project_loops WHERE project_id = $1 FOR UPDATE");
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
                    ProjectLoopState::Active | ProjectLoopState::Draining => locked.deadline_at,
                    ProjectLoopState::Stopped => None,
                };
                candidate.filter(|deadline| *deadline > now)
            }
        }
    };

    let next_started_at =
        if state == ProjectLoopState::Active && locked.state != ProjectLoopState::Active {
            Some(now)
        } else {
            locked.started_at
        };

    let locking_revision =
        i64::try_from(locked.revision).map_err(|_| QueueError::Internal("revision"))?;
    let update_sql = format!(
        "UPDATE project_loops SET state = $1, revision = revision + 1, updated_by = $2, \
         paused_by_schedule = false, stop_reason = $3, stop_detail = $4, stopped_at = $5, \
         stopped_by = $6, deadline_at = $7, started_at = $8, updated_at = $9, \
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
