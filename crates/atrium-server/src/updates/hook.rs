//! P2-06 completion hook wrapper recording checkout-sync jobs after reviewed merges (P3-09).
//!
//! P2-06's `RunsCompletionHook` updates run/task state and merge evidence; P3-04 wraps it with
//! spend recording; this wrapper calls [`BudgetSpendCompletionHook`] first and then records the
//! durable idempotent checkout-sync job in the same transaction when a `merge_run` completed
//! successfully. Orchestrator wiring can install [`UpdatesCompletionHook`] through
//! `AppState::with_worker_completion_hook` (or call
//! [`record_checkout_sync_after_merge_completion`] from the completion hook).

use sqlx::{Postgres, Transaction};

use crate::budgets::BudgetSpendCompletionHook;
use crate::queue::{CommandCompletionHook, CompletionContext, CompletionHookFuture, QueueError};
use crate::updates::sync_jobs::{
    CheckoutSyncRecordOutcome, record_checkout_sync_after_merge_completion,
};

/// Completion hook wrapper adding idempotent checkout-sync job recording on merge success.
#[derive(Debug, Clone, Default)]
pub struct UpdatesCompletionHook<H = BudgetSpendCompletionHook> {
    inner: H,
}

impl<H> UpdatesCompletionHook<H> {
    pub(crate) const fn wrapping(inner: H) -> Self {
        Self { inner }
    }
}

impl UpdatesCompletionHook {
    /// Creates the hook wrapping the P2-06 + P3-04 completion behavior.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the wrapped spend/run completion hook configuration.
    #[must_use]
    pub const fn config(&self) -> crate::review::policy::ReviewPolicyConfig {
        self.inner.config()
    }
}

impl<H: CommandCompletionHook> CommandCompletionHook for UpdatesCompletionHook<H> {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            self.inner.on_completed(context, tx).await?;
            let _ = record_checkout_sync_after_merge_completion(tx, context).await?;
            Ok(())
        })
    }
}

/// Records the checkout-sync outbox row for a completed merge inside the caller transaction.
///
/// Exposed for orchestrators that prefer to call the helper directly instead of installing
/// [`UpdatesCompletionHook`].
///
/// # Errors
///
/// Returns [`QueueError`] when sync job persistence/event/audit fails (rolling back completion).
pub async fn record_checkout_sync_after_merge(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
) -> Result<Option<CheckoutSyncRecordOutcome>, QueueError> {
    record_checkout_sync_after_merge_completion(tx, context).await
}
