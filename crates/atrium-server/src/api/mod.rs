//! Minimal P2-07 HTTP API composition under `/api/v1`.
//!
//! The API module exposes task, run, loop, review-placeholder and minimal artifact endpoints on
//! top of the P1 auth/tokens/RBAC modules and the P2-01 queue/event repository. Every route uses
//! the shared contract error envelope, request-id correlation middleware, strict DTO validation,
//! project visibility/role checks via [`crate::authz::AccessPolicy`], PAT scopes/read-only/
//! project allowlist enforcement and the P1-05 agent-token route restriction. Project/task
//! mutations and enqueue actions emit append-only events/audit through the P2-01 helpers.

mod acceptance;
pub(crate) mod access;
pub(crate) mod http;
mod loops;
pub mod recovery;
mod runs;
pub(crate) mod submission;
pub(crate) mod tasks;
pub(crate) mod team_scope;
mod verify_existing;

use axum::Router;

use crate::AppState;

pub(crate) use runs::{run_view, usage_view};
pub use tasks::enqueue_ready_task_trigger;

/// Returns the P2-07 JSON API router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .merge(acceptance::router())
        .merge(tasks::router())
        .merge(runs::router())
        .merge(loops::router())
        .merge(crate::openai_signin::router())
        .merge(crate::artifacts::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}
