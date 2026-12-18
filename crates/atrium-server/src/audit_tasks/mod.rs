//! Read-only audit reports and remediation task generation (P3-06).
//!
//! # Routes (see [`handlers`])
//!
//! - `GET /api/v1/projects/{project_id}/audit-reports` — project report list (cursor-paginated,
//!   filter by `task_id`, `run_id`, `severity`, `created_after`/`created_before`);
//! - `GET /api/v1/audit-reports/{report_id}` — report detail with redacted findings/artifact refs
//!   and remediation links;
//! - `GET /api/v1/tasks/{task_id}/audit-reports` and `GET /api/v1/runs/{run_id}/audit-reports` —
//!   reports by task/run;
//! - `POST /api/v1/audit-reports/{report_id}/remediation-tasks` — explicit `mode = all` or
//!   `mode = selected` generation of normal Implementation tasks in `Backlog` in the same
//!   project, linked uniquely by `(report_id, finding_key)` with `Idempotency-Key` replay.
//!
//! # Completion integration
//!
//! P2-06's [`crate::runs::RunsCompletionHook`] already completes a clean `TaskKind::Audit` run
//! directly `Running -> Done` via the core read-only rule (never `Review`, never merge). The
//! P3-06 [`AuditReportCompletionHook`] wraps the completion chain and, before that transition,
//! requires a valid structured report, persists it transactionally in `audit_reports` with
//! `audit.report_created` event/audit rows, and converts missing/malformed reports into a typed
//! `audit_report_invalid` configuration block (no fake Done). The orchestrator installs it in
//! `AppState`:
//!
//! ```ignore
//! // crates/atrium-server/src/lib.rs
//! worker_completion_hook: Arc::new(audit_tasks::AuditReportCompletionHook::new()),
//! ```
//!
//! which wraps P3-04's `BudgetSpendCompletionHook` (and therefore P2-06's run/review hook) so
//! spend ledger accounting keeps working. Alternatively call
//! [`record_audit_report_after_completion`] inside the shared completion hook before the P2-06
//! audit Done branch.

pub mod completion;
mod handlers;
pub mod model;
pub mod requests;
pub mod service;

use axum::Router;

use crate::AppState;

pub use completion::{AuditReportCompletionHook, audit_task_kind};
pub use handlers::AUDIT_REPORT_READ_SCOPES;
pub use model::{
    AuditFindingStateRecord, AuditRemediationLinkRecord, AuditReportRecord, AuditTaskError,
    RemediationLinkWithTask,
};
pub use requests::{
    AuditRequestCreateContext, AuditRequestRecord, AuditRequestWriteOutcome,
    ListAuditRequestsFilter, create_audit_request, list_audit_requests,
};
pub use service::{
    AuditCompletionRecord, AuditRequestMeta, AuditTaskService, FindingActionContext,
    FindingStatusWriteOutcome, ListReportsFilter, RemediationContext, RemediationIdempotency,
    RemediationWriteOutcome, persist_audit_report_in_tx, record_audit_report_after_completion,
};

/// Returns the audit tasks router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    handlers::router()
}
