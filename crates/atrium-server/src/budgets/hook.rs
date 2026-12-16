//! P2-06 completion hook integration: persists run usage to the spend ledger inside the worker
//! result transaction without editing P2-06-owned files.
//!
//! `BudgetSpendCompletionHook` wraps [`crate::runs::RunsCompletionHook`], runs the full P2-06
//! run/review/merge lifecycle first, then appends idempotent spend ledger rows for `run_task`
//! completions. The orchestrator can install this as the `AppState` default hook (replacing the
//! plain `RunsCompletionHook`) or copy the single [`record_spend_after_run_completion`] call into
//! `runs/evidence.rs` during serialised wiring.

use atrium_contracts::common::TokenUsage;
use atrium_core::ReviewFeedbackLimits;
use serde_json::Value;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::audit::AuditActor;
use crate::budgets::error::BudgetActor;
use crate::budgets::ledger::{RunSpendRecord, record_run_spend_in_tx};
use crate::queue::{
    CommandCompletionHook, CommandKind, CompletionContext, CompletionHookFuture, QueueActor,
    QueueError,
};
use crate::runs::RunsCompletionHook;

/// Transactional completion hook that wraps P2-06's run/review lifecycle and records spend.
#[derive(Debug, Clone, Default)]
pub struct BudgetSpendCompletionHook {
    inner: RunsCompletionHook,
}

impl BudgetSpendCompletionHook {
    /// Creates the hook with default P2-06 review limits.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: RunsCompletionHook::new(),
        }
    }

    /// Overrides the review-feedback limits forwarded to the wrapped P2-06 hook.
    #[must_use]
    pub const fn with_review_limits(mut self, limits: ReviewFeedbackLimits) -> Self {
        self.inner = self.inner.with_review_limits(limits);
        self
    }

    /// Returns the wrapped P2-06 hook configuration.
    #[must_use]
    pub const fn config(&self) -> crate::review::policy::ReviewPolicyConfig {
        self.inner.config()
    }
}

fn usage_from_stored_result(value: &Value) -> Result<Option<TokenUsage>, QueueError> {
    if let Some(raw) = value.get("usage").filter(|value| !value.is_null()) {
        return serde_json::from_value::<TokenUsage>(raw.clone())
            .map(Some)
            .map_err(|_| QueueError::Validation("Malformed usage object."));
    }
    if let Some(raw) = value
        .pointer("/result/agent/usage")
        .filter(|value| !value.is_null())
    {
        return serde_json::from_value::<TokenUsage>(raw.clone())
            .map(Some)
            .map_err(|_| QueueError::Validation("Malformed agent usage object."));
    }
    Ok(None)
}

/// Records run usage spend for a completed `run_task` command inside the completion transaction.
///
/// Returns the stored ledger entry id (new or replayed) and whether the append replayed an
/// identical existing row. Non-run-task commands and commands without a run id are ignored.
///
/// # Errors
///
/// Returns [`QueueError`] when handoff, task/run consistency or ledger persistence fails.
pub async fn record_spend_after_run_completion(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
) -> Result<Option<(Uuid, bool)>, QueueError> {
    if context.kind != CommandKind::RunTask {
        return Ok(None);
    }
    let Some(run_id) = context.run_id else {
        return Ok(None);
    };
    let attempt: Option<i32> = sqlx::query_scalar("SELECT attempt_number FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(attempt) = attempt else {
        return Ok(None);
    };
    let attempt =
        u32::try_from(attempt).map_err(|_| QueueError::CorruptRow("run attempt number"))?;
    let usage = usage_from_stored_result(&context.stored_result)?;
    let actor = context
        .worker_id
        .map_or_else(BudgetActor::system, |id| BudgetActor {
            audit_actor: AuditActor::worker(id),
            queue_actor: QueueActor::Worker(id),
            request_context: None,
        });
    let outcome = record_run_spend_in_tx(
        tx,
        RunSpendRecord {
            project_id: context.project_id,
            task_id: context.task_id,
            run_id,
            attempt,
            usage,
            occurred_at: context.recorded_at,
            source: None,
            actor: Some(actor),
        },
    )
    .await?;
    Ok(Some((outcome.entry.id, outcome.replayed)))
}

impl CommandCompletionHook for BudgetSpendCompletionHook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            self.inner.on_completed(context, tx).await?;
            let _ = record_spend_after_run_completion(tx, context).await?;
            Ok(())
        })
    }
}
