//! Atrium Design Studio server domain (P4-06): human-only studies, briefs, rounds, variants,
//! render job orchestration via `design.render`, immutable decisions, comments and implementation
//! handoff.
//!
//! Routes live under `/api/v1/projects/{project_id}/design/...` so the shared P1-05 token policy
//! maps read routes to `design:read`, decision/handoff routes to `design:decide` and other
//! mutations to `design:write`. Design artifacts use the single shared artifact store by
//! id/hash only; design branches/study tasks never auto-merge and no design action enqueues a
//! merge command.

pub(crate) mod artifacts;
mod availability;
pub(crate) mod brief_link;
pub(crate) mod cancel;
pub(crate) mod generation;
mod generation_handlers;
mod handlers;
pub(crate) mod handoff;
pub(crate) mod live_preview;
pub(crate) mod live_preview_host;
pub(crate) mod model;
pub(crate) mod mutation;
mod notifications;
mod retry;
pub(crate) mod service;
pub(crate) mod worker;

pub(crate) use availability::manual_render;
pub use live_preview::{
    expire_live_preview_sessions, get_live_preview_status, reap_live_preview_sessions,
    resolve_host_for_state, spawn_live_preview_reaper, start_live_preview_session,
    stop_live_preview_sessions,
};
pub use live_preview_host::{
    DisabledLivePreviewHost, LIVE_PREVIEW_DB_TEMPLATE_ENV, LIVE_PREVIEW_IMAGE_ENV, LivePreviewHost,
    LivePreviewHostResult, LivePreviewLaunchRequest, LivePreviewSettings, LivePreviewStopResult,
};

use axum::Router;

use crate::AppState;

/// Returns the Design Studio router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    handlers::router().merge(generation_handlers::router())
}
