//! Close an ineligible merge without losing its approval, evidence or attempt
//! history. Both paths hold the command, project, task and run in that order.

use atrium_core::{AttemptBudget, ReviewFeedbackPolicy, TaskKind};
use serde_json::json;

use super::{
    FailureReason, OffsetDateTime, Postgres, QueueActor, QueueError, RunRecord, RunStatus,
    RunTransitionInput, TaskRecord, TaskStatus, TaskTransitionInput, Transaction, Uuid,
    cancel_stale_queued_command, lock_run_in_tx, transition_run_in_tx,
};
use crate::queue::tx::{backs_study, block_unconfirmed_merge_in_tx, require_unstarted_merge};

pub(super) struct Block {
    pub attention: &'static str,
    pub failure: FailureReason,
    pub budget: Option<AttemptBudget>,
}

pub(super) async fn block(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    run: &RunRecord,
    cause: Block,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<(TaskRecord, RunRecord), QueueError> {
    let task = block_unconfirmed_merge_in_tx(
        tx,
        &TaskTransitionInput {
            task_id: task.id,
            expected_status: Some(TaskStatus::Review),
            expected_revision: Some(task.revision),
            to: TaskStatus::Blocked,
            reason: Some(cause.attention.to_owned()),
            attempt_budget: cause.budget,
            actor,
            now,
        },
    )
    .await?;
    let run = transition_run_in_tx(
        tx,
        &RunTransitionInput {
            run_id: run.id,
            expected_status: Some(run.status),
            expected_revision: Some(run.revision),
            to: RunStatus::Failed,
            failure_reason: Some(cause.failure),
            failure_feedback: None,
            failure_message: None,
            actor,
            now,
        },
    )
    .await?;
    Ok((task, run))
}

#[derive(Clone, Copy)]
pub(super) enum Rejection {
    Forbidden,
    VerificationChanged,
}

/// A pre-upgrade or stale command may be the only remaining work for an
/// approved run. Cancelling just the command would strand the agent.
pub(super) async fn retire(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    command: Uuid,
    reason: Rejection,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let outcome = match reason {
        Rejection::Forbidden => "merge_not_allowed",
        Rejection::VerificationChanged => "verify_existing_changed",
    };
    let cancelled = cancel_stale_queued_command(tx, command, outcome, now).await?;
    let Some(id) = cancelled
        .run_id
        .filter(|_| task.status == TaskStatus::Review)
    else {
        return Ok(());
    };
    let Some(run) = lock_run_in_tx(tx, id)
        .await?
        .filter(|run| run.task_id == task.id && !run.status.is_terminal())
    else {
        return Ok(());
    };
    let cause = match require_unstarted_merge(tx, &[id]).await {
        // Standalone Design studies can still be approved by a human.
        Ok(())
            if matches!(reason, Rejection::Forbidden)
                && task.kind == TaskKind::DesignStudy
                && run.status == RunStatus::WaitingForApproval
                && !backs_study(tx, task).await? =>
        {
            return Ok(());
        }
        Ok(()) => Block {
            attention: outcome,
            failure: FailureReason::ConfigurationFailed,
            budget: None,
        },
        // The lost lease already consumed its infrastructure attempt.
        Err(QueueError::MergeStarted) => Block {
            attention: ReviewFeedbackPolicy::MERGE_RECONCILIATION_REQUIRED,
            failure: FailureReason::LeaseLost,
            budget: None,
        },
        Err(error) => return Err(error),
    };
    let (blocked, failed) = block(tx, task, &run, cause, QueueActor::System, now).await?;
    crate::runs::evidence::append_run_event_in_tx(
        tx, task.project_id, task.id, failed.id, None, "merge.failed",
        json!({
            "outcome": outcome,
            "attention_reason": blocked.needs_attention_reason,
            "failure_reason": failed.failure_reason.map(FailureReason::as_str),
            "failure_class": failed.failure_class.map(atrium_core::FailureClass::as_str),
            "task_status": blocked.status.as_str(),
            "run_status": failed.status.as_str(),
            "next_step": if failed.failure_reason == Some(FailureReason::LeaseLost) {
                "Check the target branch for the approved commit and record the result before starting another run."
            } else if matches!(reason, Rejection::VerificationChanged) {
                "Approval, commit or project verification settings changed. Verify the selected commit again."
            } else {
                "No worker started the merge. Review the saved results."
            },
        }),
        QueueActor::System, now, Some(failed.revision),
    ).await
}
