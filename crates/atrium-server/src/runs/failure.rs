//! Non-review failure handling for run completion: infrastructure retries on the separate budget
//! and configuration blocks without consuming a task attempt.
//!
//! All decisions flow through `atrium_core::AttemptBudget` / `FailureReason` classification;
//! this module persists the resulting statuses with the P2-01 guarded transaction helpers and
//! emits events/audit atomically.

use atrium_core::{AttemptBudget, FailureReason, RunFailureClassifier, RunStatus, TaskStatus};
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::QueueActor;
use crate::queue::parse_failure_reason;
use crate::queue::rows::{TASK_COLUMNS, map_task_row};
use crate::queue::tx::{
    enqueue_run_task_in_tx, lock_run_in_tx, lock_task_in_tx, record_audit_in_tx,
    transition_run_in_tx, transition_task_in_tx,
};
use crate::queue::{
    EnqueueRunTaskRequest, NewEvent, QueueError, RunTransitionInput, TaskRecord,
    TaskTransitionInput, append_event_in_tx,
};
use crate::runs::evidence::{append_run_event_in_tx, redact_bounded};

/// Classifies a persisted failed/timed-out/cancelled run using the shared core classifier.
///
/// Infrastructure-shaped failures (worker/OpenCode offline, worktree repair, locked worktree DLL
/// verify copies `MSB3026`/`MSB3027`, timeouts, lease expiry/loss) are excluded from the repeated
/// failure streak in both the supervisor loop and autonomy mid-session gates. A persisted
/// `failure_class = infrastructure` marker always wins; unknown legacy reasons are not
/// infrastructure.
#[must_use]
pub(crate) fn persisted_run_is_task_attributable(
    failure_reason: Option<&str>,
    failure_class: Option<&str>,
    feedback: Option<&str>,
) -> bool {
    if failure_class == Some(atrium_core::FailureClass::Infrastructure.as_str()) {
        return false;
    }
    match failure_reason {
        Some(raw) => match parse_failure_reason(raw) {
            Some(reason) => RunFailureClassifier::is_task_attributable(reason, feedback),
            None => true,
        },
        None => true,
    }
}

/// Blocks a task/run for a configuration failure without consuming the claimed agent attempt.
///
/// `AttemptBudget::refund_agent_attempt` restores the attempt spent at claim time; the core
/// `apply_failure` then returns the typed configuration block and maintains the infrastructure
/// counter. The run transitions to `Failed` with the configuration failure classification.
///
/// # Errors
///
/// Returns conflict/not-found/database errors from the locking/transition helpers.
#[allow(clippy::too_many_lines)]
pub(crate) async fn apply_configuration_block_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    task_id: Uuid,
    reason: FailureReason,
    message: Option<&str>,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let task = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if run.task_id != task.id {
        return Err(QueueError::Validation(
            "Failure run must belong to the task.",
        ));
    }
    if task.status != TaskStatus::Running {
        return Err(QueueError::Conflict("Task is not running."));
    }
    if run.status.is_terminal() {
        return Err(QueueError::Conflict("Run already finished."));
    }
    let refunded = task.attempt_budget().refund_agent_attempt();
    let resolution = refunded.apply_failure(reason, message);
    if !resolution.is_blocked() {
        return Err(QueueError::Internal(
            "configuration failure did not resolve to a block",
        ));
    }
    let updated_task = transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Running),
            expected_revision: Some(task.revision),
            to: resolution.next_status,
            reason: Some(reason.as_str().to_owned()),
            attempt_budget: Some(resolution.budget),
            actor,
            now,
        },
    )
    .await?;
    let diagnostic = message.map(|text| redact_bounded(text, 1_000));
    let updated_run = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: RunStatus::Failed,
            failure_reason: Some(reason),
            failure_feedback: message.map(str::to_owned),
            failure_message: diagnostic.clone(),
            actor,
            now,
        },
    )
    .await?;
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        run.worker_id,
        "run.configuration_blocked",
        json!({
            "failure_reason": reason.as_str(),
            "failure_class": "configuration",
            "message": diagnostic,
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
            "attempt_refunded": true,
            "task_status": updated_task.status.as_str(),
        }),
        actor,
        now,
        Some(updated_run.revision),
    )
    .await?;
    record_audit_in_tx(
        tx,
        actor,
        "run.configuration_blocked",
        Some(task.project_id),
        "run",
        run.id,
        json!({
            "task_id": task.id,
            "failure_reason": reason.as_str(),
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
        }),
    )
    .await?;
    Ok(())
}

/// Applies an infrastructure-shaped failure on the separate infrastructure budget.
///
/// `AttemptBudget::apply_failure` refunds the claimed agent attempt, increments the
/// infrastructure counter and returns the task to `Ready` until that budget is exhausted, then
/// blocks with `infrastructure_exhausted`. A replacement `run_task` command is enqueued
/// idempotently when the task returns to `Ready`. The run transitions to the supplied terminal
/// status (`Failed` for failed results, `Cancelled` for worker-cancelled results).
///
/// # Errors
///
/// Returns conflict/not-found/database/enqueue errors.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) async fn apply_infrastructure_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    task_id: Uuid,
    reason: FailureReason,
    feedback: Option<&str>,
    message: Option<&str>,
    run_terminal: RunStatus,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if !matches!(run_terminal, RunStatus::Failed | RunStatus::Cancelled) {
        return Err(QueueError::Internal(
            "infrastructure failure requires a terminal run status",
        ));
    }
    let task = lock_task_in_tx(tx, task_id)
        .await?
        .ok_or(QueueError::NotFound("task"))?;
    let run = lock_run_in_tx(tx, run_id)
        .await?
        .ok_or(QueueError::NotFound("run"))?;
    if run.task_id != task.id {
        return Err(QueueError::Validation(
            "Failure run must belong to the task.",
        ));
    }
    if task.status != TaskStatus::Running {
        return Err(QueueError::Conflict("Task is not running."));
    }
    if run.status.is_terminal() {
        return Err(QueueError::Conflict("Run already finished."));
    }
    let resolution = task.attempt_budget().apply_failure(reason, feedback);
    if !resolution.failure_class.is_infrastructure() {
        return Err(QueueError::Internal(
            "infrastructure failure was classified as non-infrastructure",
        ));
    }
    let transition_reason = if resolution.next_status == TaskStatus::Blocked {
        "infrastructure_exhausted".to_owned()
    } else {
        reason.as_str().to_owned()
    };
    let updated_task = transition_task_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Running),
            expected_revision: Some(task.revision),
            to: resolution.next_status,
            reason: Some(transition_reason),
            attempt_budget: Some(resolution.budget),
            actor,
            now,
        },
    )
    .await?;
    let diagnostic = message.map(|text| redact_bounded(text, 1_000));
    let updated_run = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: run_terminal,
            failure_reason: (run_terminal == RunStatus::Failed).then_some(reason),
            failure_feedback: feedback.map(str::to_owned),
            failure_message: diagnostic.clone(),
            actor,
            now,
        },
    )
    .await?;
    let mut next_command_id = None;
    if updated_task.status == TaskStatus::Ready {
        let enqueue = enqueue_run_task_in_tx(
            tx,
            &EnqueueRunTaskRequest {
                task_id: updated_task.id,
                idempotency_key: None,
                payload: json!({}),
                priority: None,
                actor,
                now,
            },
        )
        .await?;
        next_command_id = Some(enqueue.command.id);
    }
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        run.worker_id,
        "run.infrastructure_failure",
        json!({
            "failure_reason": reason.as_str(),
            "failure_class": "infrastructure",
            "message": diagnostic,
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
            "infra_budget_exhausted": resolution.is_blocked(),
            "task_status": updated_task.status.as_str(),
            "run_status": updated_run.status.as_str(),
            "next_command_id": next_command_id,
        }),
        actor,
        now,
        Some(updated_run.revision),
    )
    .await?;
    record_audit_in_tx(
        tx,
        actor,
        "run.infrastructure_failure",
        Some(task.project_id),
        "run",
        run.id,
        json!({
            "task_id": task.id,
            "failure_reason": reason.as_str(),
            "task_status": updated_task.status.as_str(),
            "run_status": updated_run.status.as_str(),
            "attempts_used": updated_task.attempts_used,
            "infra_attempts": updated_task.infra_attempts,
            "next_command_id": next_command_id,
        }),
    )
    .await?;
    Ok(())
}

/// Persists an infrastructure-budget increment for a merge retry while the task stays in
/// `Review` (a merge failure never refunds the already-spent successful run attempt).
///
/// # Errors
///
/// Returns revision/database errors; emits `task.updated` and audit rows.
pub(crate) async fn record_merge_infra_attempt_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    budget: AttemptBudget,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<TaskRecord, QueueError> {
    let infra_attempts = i32::try_from(budget.infrastructure_attempts)
        .map_err(|_| QueueError::Internal("infra attempts"))?;
    let sql = format!(
        "UPDATE tasks SET infra_attempts = $1, revision = revision + 1, \
         updated_by = COALESCE($2, updated_by), updated_at = $3 \
         WHERE id = $4 AND revision = $5 RETURNING {TASK_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(infra_attempts)
        .bind(actor.account_id())
        .bind(now)
        .bind(task.id)
        .bind(i64::try_from(task.revision).map_err(|_| QueueError::Internal("revision"))?)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::RevisionConflict {
            current: task.revision,
        })?;
    let updated = map_task_row(&row)?;
    let event = NewEvent::new(
        "task.updated",
        Some(task.project_id),
        actor,
        json!({ "changed_fields": ["infra_attempts"], "infra_attempts": updated.infra_attempts }),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(updated.revision));
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        "task.infra_attempt_recorded",
        Some(task.project_id),
        "task",
        task.id,
        json!({
            "infra_attempts": updated.infra_attempts,
            "max_infra_attempts": updated.max_infra_attempts,
        }),
    )
    .await?;
    Ok(updated)
}
