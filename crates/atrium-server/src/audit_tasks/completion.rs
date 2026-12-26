//! Transactional audit completion hook (P3-06).
//!
//! [`AuditReportCompletionHook`] checks the read-only report after usage settlement
//! and before the run lifecycle can mark an audit task Done:
//!
//! - non-audit tasks and audit failure/dirty results delegate unchanged to the wrapped hook
//!   (shared `RunFailureClassifier` handles infrastructure retries, configuration blocks and
//!   task-attributable feedback gates);
//! - a claimed-successful audit result must carry a valid, redacted, bounded structured report;
//!   it is persisted transactionally with `audit.report_created` event/audit rows and then the
//!   wrapped P2-06 hook completes the audit task directly `Running -> Done` via core rules (never
//!   `Review`, never a merge command);
//! - a missing/malformed/oversized report is converted into a typed
//!   `audit_report_invalid` failure and delegated to the wrapped hook, which applies the core
//!   configuration classification (refunds the claimed agent attempt, blocks the task for
//!   attention, never marks Done).
//!
//! The orchestrator installs its own outer settlement step and supplies the
//! run lifecycle to [`AuditReportCompletionHook::with_inner`].

use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};

use crate::budgets::BudgetSpendCompletionHook;
use crate::queue::{
    CommandCompletionHook, CommandCompletionStatus, CompletionContext, CompletionHookFuture,
    QueueError,
};

use super::service::{AuditCompletionRecord, record_audit_report_after_completion};

/// Completion hook wrapper enforcing structured audit reports before P2-06 audit completion.
pub struct AuditReportCompletionHook {
    chain: Arc<dyn CommandCompletionHook>,
}

struct ValidateReport {
    inner: Arc<dyn CommandCompletionHook>,
}

impl std::fmt::Debug for AuditReportCompletionHook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("AuditReportCompletionHook")
    }
}

impl AuditReportCompletionHook {
    /// Settle the original receipt before classifying a missing or invalid audit report.
    #[must_use]
    pub fn new() -> Self {
        Self {
            chain: Arc::new(BudgetSpendCompletionHook::wrapping(ValidateReport {
                inner: Arc::new(crate::runs::RunsCompletionHook::new()),
            })),
        }
    }

    /// Wraps an explicit inner completion hook. The caller owns settlement.
    #[must_use]
    pub fn with_inner(inner: Arc<dyn CommandCompletionHook>) -> Self {
        Self {
            chain: Arc::new(ValidateReport { inner }),
        }
    }
}

impl Default for AuditReportCompletionHook {
    fn default() -> Self {
        Self::new()
    }
}

fn invalid_report_context(context: &CompletionContext, message: &str) -> CompletionContext {
    let mut failed = context.clone();
    failed.status = CommandCompletionStatus::Failed;
    let mut stored = context.stored_result.clone();
    if let Some(object) = stored.as_object_mut() {
        // Remove the unusable result payload so the wrapped hook parses the classified failure
        // even when the original result shape was malformed.
        object.remove("result");
        object.insert("status".to_owned(), Value::String("failed".to_owned()));
        object.insert(
            "error".to_owned(),
            json!({
                "code": "audit_report_invalid",
                "classification": "infrastructure",
                "retryable": false,
                "message": message,
                "details": {},
            }),
        );
    }
    failed.stored_result = stored;
    failed
}

impl CommandCompletionHook for AuditReportCompletionHook {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        self.chain.on_completed(context, tx)
    }
}

impl CommandCompletionHook for ValidateReport {
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut Transaction<'_, Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            match record_audit_report_after_completion(tx, context).await? {
                AuditCompletionRecord::Invalid { message } => {
                    let failed = invalid_report_context(context, &message);
                    self.inner.on_completed(&failed, tx).await
                }
                AuditCompletionRecord::NotAudit
                | AuditCompletionRecord::Delegate
                | AuditCompletionRecord::Persisted(_) => self.inner.on_completed(context, tx).await,
            }
        })
    }
}

/// Helper validating that a stored result envelope shape is governed by the audit hook.
///
/// Exposed for orchestrator integration tests and for callers checking whether a completion
/// context belongs to an audit task without re-implementing the SQL predicate.
///
/// # Errors
///
/// Returns a queue database error when the task lookup fails.
pub async fn audit_task_kind(
    tx: &mut Transaction<'_, Postgres>,
    task_id: uuid::Uuid,
) -> Result<Option<String>, QueueError> {
    Ok(sqlx::query_scalar("SELECT kind FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_optional(tx.as_mut())
        .await?)
}
