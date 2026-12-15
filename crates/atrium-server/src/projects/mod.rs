//! Projects, memberships, roles, agent instances and project-scoped RBAC routes (P1-04).
//!
//! P1-04 owns this module and mounts its routes through [`router`]. Shared server wiring lives in
//! `lib.rs` and must not be edited concurrently by this module's owner.

use axum::Router;

use crate::AppState;

/// Returns the projects/memberships/roles/agents router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
}
