//! P3-09 checkout sync, expected platform build policy, stale-build reporting and signed worker
//! self-update orchestration.
//!
//! # Routes (mounted by [`crate::build_router`] through [`router`])
//!
//! Admin/ops routes under `/api/v1/ops/updates`:
//! - `POST /api/v1/ops/updates` — schedule signed update jobs for one or more workers
//!   (owner/admin session + CSRF, or PAT `ops:admin`; `Idempotency-Key` replay supported).
//! - `GET /api/v1/ops/updates` — list update jobs (owner/admin session or PAT `ops:admin|ops:read`).
//! - `GET /api/v1/ops/updates/{job_id}` — get one update job.
//! - `GET /api/v1/ops/updates/stale-builds` — stale-build/stale-renderer snapshot for Ops/P3-08.
//! - `POST /api/v1/ops/updates/stale-builds/refresh` — evaluate registered workers, persist
//!   typed status and emit `worker.stale_build` event/audit transitions (ops:admin).
//! - `GET /api/v1/ops/updates/checkout-sync` — list checkout-sync jobs and remote evidence.
//!
//! Worker protocol-compatible routes under `/api/v1/worker/*` (bound agent token; PAT/session
//! rejected by the global worker-path policy):
//! - `POST /api/v1/worker/update-jobs/claim` (`worker:update`) — claim/re-deliver the active signed
//!   update job for the bound worker (200 dispatch or 204 none).
//! - `POST /api/v1/worker/update-jobs/{job_id}/state` (`worker:update`) — idempotent typed state
//!   report (`verified|draining|installed|restarted|failed`).
//! - `POST /api/v1/worker/checkout-sync/claim` (`worker:execute`) — claim a queued sync job
//!   scoped to the token project allowlist (200 dispatch with lease credential or 204 none).
//! - `POST /api/v1/worker/checkout-sync/{job_id}/result` (`worker:execute`) — idempotent terminal
//!   result with remote ref/head evidence or typed infrastructure/needs-attention failure.
//!
//! # Integration surfaces
//!
//! - **P2-06 merge completion:** [`hook::UpdatesCompletionHook`] wraps
//!   `budgets::BudgetSpendCompletionHook` and calls
//!   [`sync_jobs::record_checkout_sync_after_merge_completion`] in the same transaction; install
//!   with `AppState::with_worker_completion_hook` or copy the single helper call into
//!   `runs/completion.rs` during serialised wiring.
//! - **P3-01/P2-02 heartbeat `desired_state`:** [`update_jobs::UpdateJobService::heartbeat_state`]
//!   returns the desired state and cancel list for a worker using the typed drain/update state and
//!   explicit clock; `worker_api` heartbeat/register handlers should call it during orchestrator
//!   wiring (`worker_api` is owned by P2-02 and not edited here).
//! - **P3-08 Ops metrics:** [`stale::StaleBuildService::snapshot`] /
//!   [`stale::StaleBuildService::persisted_status`] expose typed stale-build/stale-renderer views
//!   and the persisted `worker_build_status` read model.
//! - **P3-01 drain:** deploy drain should set external desired state `drain`; update jobs take
//!   precedence (`update`) until restarted/failed.
//! - **P1-07/contracts schema handoff:** additive DTOs live in `atrium_contracts::updates`; the
//!   orchestrator should register them in the contracts schema export, events catalog and
//!   `docs/CONTRACTS.md` change control.

pub mod error;
pub mod hook;
mod http;
pub mod stale;
pub mod sync_jobs;
pub mod update_jobs;

use axum::Router;

use crate::AppState;

pub use error::UpdateError;
pub use hook::{UpdatesCompletionHook, record_checkout_sync_after_merge};
pub use stale::{
    EXPECTED_COMMIT_ENV, EXPECTED_RENDERERS_ENV, EXPECTED_VERSION_ENV, ExpectedConfigError,
    StaleBuildService, platform_expectation_from_env, platform_expectation_from_lookup,
    validate_expected_platform,
};
pub use sync_jobs::{
    CheckoutSyncConfig, CheckoutSyncRecordOutcome, CheckoutSyncService, ClaimCheckoutSyncRequest,
    ClaimedCheckoutSyncJob, CompleteCheckoutSyncInput, CompleteCheckoutSyncOutcome,
    EnqueueCheckoutSyncRequest, record_checkout_sync_after_merge_completion,
    record_checkout_sync_in_tx,
};
pub use update_jobs::{
    EVENT_UPDATE_DRAINING, EVENT_UPDATE_FAILED, EVENT_UPDATE_INSTALLED, EVENT_UPDATE_REQUESTED,
    EVENT_UPDATE_RESTARTED, EVENT_UPDATE_VERIFIED, HeartbeatStateDecision, ScheduleUpdateOutcome,
    UpdateJobService,
};

/// Returns the P3-09 updates router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    http::router()
}
