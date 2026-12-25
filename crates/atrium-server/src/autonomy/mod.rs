//! Scheduled autonomy: schedules, sessions, proposals, immutable reports and decisions.
//!
//! Routes live under `/api/v1/projects/{project_id}/autonomy` and are built by [`router`]. The
//! deterministic scheduler runs inside the supervisor tick (via
//! [`apply_autonomy_in_tx`]) and can also be invoked directly through [`tick`] with an explicit
//! server timestamp for tests and tooling.

pub mod handlers;
pub mod model;
pub mod proposals;
pub mod service;

use axum::Router;

use crate::AppState;

pub use model::{
    AutonomyCadence, AutonomyFeatureDecisionView, AutonomyFeatureView, AutonomyProposalView,
    AutonomyReportView, AutonomyScheduleState, AutonomyScheduleView, AutonomySessionView,
    CreateAutonomyScheduleRequest, FeatureDecision, FeatureDecisionRequest,
    FeatureDecisionResponse, HUMAN_REVIEW_REQUIRED_MESSAGE, ListView, RejectProposalRequest,
    ReviewReportRequest, ScheduleActionRequest, StopSessionRequest, UpdateAutonomyScheduleRequest,
};
pub use service::{apply_autonomy_in_tx, tick};

/// Returns the autonomy router merged by `build_router`.
pub fn router() -> Router<AppState> {
    handlers::router()
}
