//! Budget limits, spend ledger, budget gate and temporary boosts (P3-04).
//!
//! # Routes
//!
//! - `GET|PUT /api/v1/projects/{project_id}/budgets` — project/daily/per-task limits with
//!   revision/ETag optimistic concurrency (manager/global admin write, member read, PAT
//!   `project:read|write`, archived 409, audit + `budget.updated` event in the same transaction).
//! - `GET|POST /api/v1/projects/{project_id}/boosts` — list/grant temporary capacity boosts.
//! - `GET /api/v1/projects/{project_id}/boosts/{boost_id}` — read one boost.
//! - `POST /api/v1/projects/{project_id}/boosts/{boost_id}/revoke` — revoke with required reason;
//!   idempotent replay emits no duplicate release event/audit; expired boosts return 409.
//!
//! # Integration surfaces
//!
//! - **P2-06 run completion**: [`record_run_spend_in_tx`] or [`BudgetSpendCompletionHook`] (wrapper
//!   around `RunsCompletionHook`, installable with `AppState::with_worker_completion_hook`) records
//!   worker usage idempotently in the same transaction as run completion.
//! - **P3-01 supervisor**: [`BudgetGateService`] / [`gate_and_reserve_in_tx`] /
//!   [`evaluate_gate_in_tx`] return allow/wait/block with typed reasons, remaining headroom, wake
//!   schedule and active boosts; [`BoostService::active_capacity`] combines active boosts under an
//!   explicit global/worker cap.
//! - **P3-08 metrics**: [`SpendLedgerService`] exposes project/day/task totals, per-task/per-day
//!   aggregates and cursor-paginated ledger entries over the canonical append-only ledger.

pub mod boosts;
pub mod error;
pub mod gate;
mod handlers;
pub mod hook;
pub mod ledger;
pub mod limits;

pub use boosts::{
    BoostRecord, BoostService, BoostWindowSummary, GrantBoostInput, RevokeBoostInput,
    RevokeBoostOutcome,
};
pub use error::{BudgetActor, BudgetError};
pub use gate::{
    AUDIT_BUDGET_WAIT_CLEARED, AUDIT_BUDGET_WAIT_STARTED, BudgetGateService, BudgetWakeSchedule,
    DEFAULT_RESERVATION_TTL, GateOutcome, GateRequest, evaluate_gate_in_tx, gate_and_reserve_in_tx,
    reconcile_waits_in_tx, release_reservation_in_tx, wake_schedule_in_tx,
};
pub use hook::{BudgetSpendCompletionHook, record_spend_after_run_completion};
pub use ledger::{
    DailySpendTotal, NewSpendEntry, RunSpendRecord, SOURCE_RUN_USAGE, SpendLedgerEntry,
    SpendLedgerService, SpendRecordOutcome, SpendTotals, TaskSpendTotal, append_spend_entry_in_tx,
    record_run_spend_in_tx,
};
pub use limits::{
    AUDIT_BUDGET_LIMITS_UPDATED, BudgetLimitService, BudgetLimitsRecord, ReplaceBudgetLimitsInput,
    TaskBudgetLimitRecord, fetch_limits_in_conn, replace_limits_in_tx,
};

use axum::Router;

use crate::AppState;

/// Returns the budgets router merged by `build_router`.
pub fn router() -> Router<AppState> {
    handlers::router()
}
