//! Accounts, owner bootstrap, invites and password reset routes (P1-03).
//!
//! P1-03 owns this module and mounts its routes through [`router`]. Shared server wiring lives in
//! `lib.rs` and must not be edited concurrently by this module's owner.

use axum::Router;

use crate::AppState;

/// Returns the accounts/invites/reset router merged into the application by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
}
