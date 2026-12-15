//! Personal access tokens and agent tokens, plus bearer authentication extraction (P1-05).
//!
//! P1-05 owns this module and mounts its routes through [`router`]. Shared server wiring lives in
//! `lib.rs` and must not be edited concurrently by this module's owner.

use axum::Router;

use crate::AppState;

/// Returns the PAT/agent-token management router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
}
