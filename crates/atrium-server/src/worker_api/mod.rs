//! Worker protocol v1 HTTP routes (`/api/v1/worker/*`, P2-02).
//!
//! All routes require an agent-token Bearer credential (enforced by the shared token policy
//! middleware: agent tokens are accepted only under `/api/v1/worker/*`, PAT/session credentials
//! are rejected there, and matching `worker:*` scopes are required per route). Handlers enforce
//! the token's bound `worker_id`, project allowlist (for claims), worker revocation and lease
//! ownership on top of the durable queue service.
//!
//! Routes:
//! - `POST /api/v1/worker/register` (`worker:register`)
//! - `POST /api/v1/worker/heartbeat` (`worker:heartbeat`)
//! - `POST /api/v1/worker/commands/claim` and alias `POST /api/v1/worker/claim` (`worker:claim`;
//!   short-poll: returns `200 {"command": ...}` or `204` immediately; `wait_ms` is accepted for
//!   forward compatibility with long-poll/wake signals in P3)
//! - `POST /api/v1/worker/leases/{lease_id}/heartbeat` and alias
//!   `POST /api/v1/worker/leases/{lease_id}/extend` (`worker:lease`)
//! - `POST /api/v1/worker/commands/{command_id}/events` and alias `.../event`
//!   (`worker:events` or `worker:event`; idempotent batch ack)
//! - `POST /api/v1/worker/commands/{command_id}/result` (`worker:result`; idempotent result with
//!   the installed [`crate::queue::CommandCompletionHook`], default no-op until P2-06 installs the
//!   run/review hook via [`crate::AppState::with_worker_completion_hook`])

mod conversation;
mod handlers;
pub(crate) mod http;
mod payload;
pub(crate) mod proof;

use axum::Router;
use axum::routing::post;

use crate::AppState;
use crate::queue::DEFAULT_LEASE_TTL;

/// Default heartbeat interval advertised to workers (10 seconds).
pub const DEFAULT_HEARTBEAT_INTERVAL_MS: u64 = 10_000;
/// Default maximum claim poll wait advertised to workers (short-poll in P2).
pub const DEFAULT_CLAIM_WAIT_MAX_MS: u64 = atrium_contracts::worker::DEFAULT_CLAIM_WAIT_MAX_MS;

/// Default lease TTL advertised to workers, derived from the queue service default.
#[must_use]
pub fn lease_ttl_ms() -> u64 {
    u64::try_from(DEFAULT_LEASE_TTL.whole_milliseconds().max(1)).unwrap_or(120_000)
}

/// Returns the worker protocol router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/worker/capture-chat/claim",
            post(conversation::claim),
        )
        .route(
            "/api/v1/worker/capture-chat/result",
            post(conversation::finish),
        )
        .route("/api/v1/worker/register", post(handlers::register))
        .route("/api/v1/worker/heartbeat", post(handlers::heartbeat))
        .route("/api/v1/worker/claim", post(handlers::claim))
        .route("/api/v1/worker/commands/claim", post(handlers::claim))
        .route(
            "/api/v1/worker/leases/{lease_id}/heartbeat",
            post(handlers::lease_heartbeat),
        )
        .route(
            "/api/v1/worker/leases/{lease_id}/extend",
            post(handlers::lease_heartbeat),
        )
        .route(
            "/api/v1/worker/commands/{command_id}/events",
            post(handlers::command_events),
        )
        .route(
            "/api/v1/worker/commands/{command_id}/event",
            post(handlers::command_events),
        )
        .route(
            "/api/v1/worker/commands/{command_id}/result",
            post(handlers::command_result),
        )
        .merge(proof::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}
