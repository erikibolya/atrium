//! Server-side run lifecycle, evidence persistence, result ingestion and merge services (P2-06).
//!
//! [`RunsCompletionHook`] is installed as the default [`crate::queue::CommandCompletionHook`] in
//! `AppState` and receives every stored worker result transactionally:
//!
//! - `run_task` results persist redacted/bounded run evidence (columns + `run.event`),
//!   reviewer decisions, verify/reviewer failure handling, deterministic review-feedback retries
//!   or blocks, infrastructure-budget retries without consuming agent attempts, and policy-gated
//!   `merge_run` enqueue (only `Implementation` under `FullAutonomy` with verify pass, reviewer
//!   approval and clean tree).
//! - `merge_run` results mark the run `succeeded` and task `done` only with a verified
//!   `merged=true`/`merge_commit` result targeting the non-protected project default branch; merge
//!   conflicts block the task with `merge_conflict` and leave the target untouched; merge
//!   infrastructure failures retry on the separate infrastructure budget.
//!
//! [`load_task_feedback_for_run`] exposes the persisted feedback access used by worker payload
//! construction and P2-07/CLI, while [`crate::review::submit_human_review`] exposes the human
//! review decision service. Append-only events/audit rows are emitted from the same transaction
//! through the P2-01 helpers; identical duplicate result submissions never re-run the hook.

pub mod completion;
pub(crate) mod evidence;
pub(crate) mod failure;
pub mod feedback;
pub(crate) mod projection;
pub(crate) mod result;

pub use completion::RunsCompletionHook;
pub use feedback::{TaskFeedbackContext, load_task_feedback_for_run};

/// Builds the visible run escalation context from persisted run columns.
pub(crate) fn run_escalation_view(
    run: &crate::queue::RunRecord,
) -> Option<atrium_contracts::runs::RunEscalationView> {
    let reason = run.escalation_reason.clone()?;
    let hypothesis = run.escalation_hypothesis.clone()?;
    let model = run.escalation_model.clone()?;
    Some(atrium_contracts::runs::RunEscalationView {
        reason,
        failure_reason: run
            .escalation_failure_reason
            .map(atrium_contracts::domain::FailureReason::from),
        hypothesis,
        model,
        estimated_cost_micros: run.escalation_estimated_cost_micros.unwrap_or(0),
        trigger_run_id: run
            .escalation_trigger_run_id
            .map(atrium_contracts::ids::RunId::from_uuid),
    })
}
