//! Budget limits, spend ledger, budget gate and temporary boosts (P3-04).
//!
//! # Routes
//!
//! - `GET|PUT /api/v1/projects/{project_id}/budgets` — project/daily/per-task limits with
//!   revision/ETag optimistic concurrency (manager/global admin write, member read, PAT
//!   `project:read|write`, archived 409, audit + `budget.updated` event in the same transaction).
//! - `GET /api/v1/projects/{project_id}/budgets/status` — read-only remaining project/daily/task
//!   budget, active reservations, unknown-cost counts and open wait reasons for the Hub (AT-S02).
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
//! - **AT-S02 AI model budget**: [`ai`] estimates agent + reviewer calls before launch (explicit
//!   zero vs unknown price preserved), reserves atomically through the existing project/day/task
//!   gate, validates the active run reservation on the real queue claim path (blocking delayed
//!   execution after reservation expiry), settles actual usage idempotently (agent + reviewer
//!   phase metadata, including late results rejected after lease expiry/cancellation), and
//!   releases on cancel/timeout; [`status::BudgetStatusService`] feeds Hub remaining-budget/wait
//!   display.

pub mod ai;
pub mod boosts;
pub mod error;
pub mod gate;
mod handlers;
pub mod hook;
pub mod ledger;
pub mod limits;
pub mod settings;
pub mod status;

pub use ai::{
    DEFAULT_CALL_RESERVATION_TTL, ModelCallReservationRequest, ModelCallSettlement,
    ModelCallSettlementReport, ModelCallSettlementRequest, bind_run_reservation_to_run_in_tx,
    cancel_model_call_in_tx, design_generation_reservation_key,
    design_generation_reservation_valid_for_claim_in_tx, ensure_run_admission_reservation_in_tx,
    estimate_and_reserve_run_in_tx, estimate_call_in_tx, estimate_design_generation_in_tx,
    estimate_run_in_tx, estimate_summary_json,
    extend_design_generation_reservation_for_lease_in_tx, load_ai_budget_config_in_tx,
    model_call_reservation_valid_in_tx, release_design_generation_reservations_in_tx,
    reserve_design_generation_in_tx, reserve_model_call_in_tx, run_phase_reservation_valid_in_tx,
    settle_model_call_in_tx, settle_model_call_report_in_tx,
};
pub use boosts::{
    BoostRecord, BoostService, BoostWindowSummary, GrantBoostInput, RevokeBoostInput,
    RevokeBoostOutcome,
};
pub use error::{BudgetActor, BudgetError};
pub use gate::{
    AUDIT_BUDGET_WAIT_CLEARED, AUDIT_BUDGET_WAIT_STARTED, BudgetGateService, BudgetWakeSchedule,
    DEFAULT_RESERVATION_TTL, GateOutcome, GateRequest, evaluate_gate_in_tx, gate_and_reserve_in_tx,
    reconcile_waits_in_tx, release_expired_reservations, release_reservation_in_tx,
    release_reservations_for_run_in_tx, release_reservations_for_scope_in_tx,
    release_reservations_for_task_in_tx, wake_schedule_in_tx,
};
pub use hook::{BudgetSpendCompletionHook, record_spend_after_run_completion};
pub use ledger::{
    DailySpendTotal, NewSpendEntry, RunPhaseUsage, RunSpendRecord, SOURCE_DESIGN_GENERATION_USAGE,
    SOURCE_RUN_USAGE, SpendLedgerEntry, SpendLedgerService, SpendRecordOutcome, SpendTotals,
    TaskSpendTotal, append_spend_entry_in_tx, record_design_generation_usage_in_tx,
    record_run_phase_usage_in_tx, record_run_phase_usage_scoped_in_tx, record_run_spend_in_tx,
    record_run_spend_with_usage_in_tx,
};
pub use limits::{
    AUDIT_BUDGET_LIMITS_UPDATED, BudgetLimitService, BudgetLimitsRecord, ReplaceBudgetLimitsInput,
    TaskBudgetLimitRecord, fetch_limits_in_conn, replace_limits_in_tx,
};
pub use status::{
    BudgetStatusService, BudgetStatusView, BudgetWaitStatusView, budget_status_in_tx,
};

use axum::Router;

use crate::AppState;

/// Returns the budgets router merged by `build_router`.
pub fn router() -> Router<AppState> {
    handlers::router()
}
