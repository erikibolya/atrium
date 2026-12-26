//! A proof must survive the last write and authorization. Row locks protect
//! the selected files from edits, but cannot extend their retention dates.

use super::{
    Check, CommandCompletionHook, CommandKind, CommandLeaseRow, CompleteCommandRequest,
    CompletionContext, CompletionOutcome, Delivery, Kind, QueueError, handoff, lock_task_in_tx,
};
use crate::artifacts::ArtifactStore;
use crate::design::{artifacts::Inspection, generation, worker};
use crate::runs::completion::record_unavailable_design_result;
use serde_json::Value;
use sqlx::{Acquire, Postgres, Transaction};
use time::OffsetDateTime;

pub(super) struct Publication<'a> {
    pub(super) lease: &'a CommandLeaseRow,
    pub(super) delivery: Delivery<'a>,
}

impl Publication<'_> {
    async fn authorize(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<OffsetDateTime, QueueError> {
        self.lease
            .authorize(tx, self.delivery, &["worker:result"], Check::Delivery)
            .await
    }

    /// Validate before any hook (including plan or audit processing) can
    /// consume the result. A refund replaces the proposed review, never the
    /// worker's receipt. A completed Git operation must still be recorded.
    pub(super) async fn task(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        hook: &dyn CommandCompletionHook,
        context: &CompletionContext,
    ) -> Result<OffsetDateTime, QueueError> {
        let task = lock_task_in_tx(tx, context.task_id)
            .await?
            .filter(|t| t.project_id == context.project_id)
            .ok_or(QueueError::NotFound("task"))?;
        let is_run = context.kind == CommandKind::RunTask;
        let evidence = handoff::check(
            tx,
            context.queue_config.artifact_store.as_ref(),
            &task,
            if is_run { context.run_id } else { None },
            self.delivery.now(),
        )
        .await?;
        if is_run && let Some(reason) = evidence.reason() {
            record_unavailable_design_result(tx, context, reason).await?;
        } else if let Some(deadline) = evidence.expires_at() {
            let mut effects = tx.begin().await?;
            hook.on_completed(context, &mut effects).await?;
            let checked = self.authorize(&mut effects).await?;
            if checked < deadline || !self.lease.active(checked) {
                // The caller handles lease loss, including late usage.
                effects.commit().await?;
                return Ok(checked);
            }
            if is_run {
                effects.rollback().await?;
                handoff::hold(tx, &task, checked).await?;
                record_unavailable_design_result(tx, context, handoff::UNAVAILABLE).await?;
            } else {
                effects.commit().await?;
                // Preserve the Git outcome, including conflict guidance. A
                // conflict may just have created a new builder command. It
                // cannot outlive the evidence that funded its admission.
                handoff::hold(tx, &task, checked).await?;
                super::super::tx::cancel_queued_run_in_tx(
                    tx,
                    task.id,
                    atrium_core::EscalationSkipReason::RetryLimitExhausted,
                    crate::queue::QueueActor::System,
                    checked,
                )
                .await?;
            }
        } else {
            hook.on_completed(context, tx).await?;
        }
        self.authorize(tx).await
    }

    /// Re-evaluate the exact Design receipt once at the new time after
    /// rolling back tentative variants, rebuild links, retries and spend.
    /// The normal rejection paths distinguish expired input from lost
    /// output. This performs no rendering and invokes no completion hook.
    pub(super) async fn design(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        store: Option<&ArtifactStore>,
        request: &CompleteCommandRequest,
        mut receipt: Value,
        mut now: OffsetDateTime,
    ) -> Result<(CompletionOutcome, OffsetDateTime), QueueError> {
        let store = store.ok_or(QueueError::Internal("design artifact store"))?;
        for _ in 0..2 {
            let mut effects = tx.begin().await?;
            let mut inspection = Inspection::locked(Some(store));
            let outcome = match self.lease.kind {
                Kind::Generation => {
                    Box::pin(generation::complete_generation_in_tx(
                        &mut effects,
                        &mut inspection,
                        self.lease,
                        request,
                        receipt,
                        now,
                    ))
                    .await?
                }
                Kind::Render => {
                    Box::pin(worker::complete_render_in_tx(
                        &mut effects,
                        &mut inspection,
                        self.lease,
                        request,
                        receipt,
                        now,
                    ))
                    .await?
                }
                Kind::Task(_) => return Err(QueueError::Internal("design command kind")),
            };
            let checked = self.authorize(&mut effects).await?;
            if !inspection.expired(checked) || !self.lease.active(checked) {
                effects.commit().await?;
                return Ok((outcome, checked));
            }
            effects.rollback().await?;
            receipt = outcome.stored_result;
            now = self.delivery.now();
        }
        Err(QueueError::Conflict(
            "Design evidence expired during publication.",
        ))
    }
}
