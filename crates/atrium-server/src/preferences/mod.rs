//! Per-account preferences and custom theme sync API (P6-03).
//!
//! Routes:
//! - `GET /api/v1/me/preferences` — returns the authenticated account's preferences, revision and
//!   weak `ETag: W/"<revision>"`; accounts without a stored row receive the defaults at revision
//!   `0`. Sessions and PATs (including read-only PATs) may read; agent tokens are rejected by the
//!   global token policy and by [`require_actor`].
//! - `PUT /api/v1/me/preferences` — full-replacement update for the authenticated account's own
//!   preferences. Session authentication requires the cookie CSRF token via the shared extractor;
//!   PATs with `read_only = true` are rejected with `403 insufficient_scope`; agent tokens are
//!   denied. Body validation follows `atrium_contracts::preferences` (strict schema, caps, safe
//!   color/token parsing, P0-09 custom theme schema, secret rejection). `If-Match` or
//!   `expected_revision` protects against lost updates and stale revisions return
//!   `409 revision_conflict` with `details.revision`. Each successful write updates the row and
//!   records an additive `preferences.updated` audit row plus an additive `preferences.updated`
//!   account-stream event (`account:<account_id>`, `project_id` NULL, bounded summary payload) in
//!   the same transaction; neither ever includes custom theme bodies or credentials.

mod service;

use atrium_contracts::preferences::{AccountPreferencesView, UpdatePreferencesRequest};
use atrium_contracts::validation::Validate;
use axum::Router;
use axum::extract::{Request, State};
use axum::response::Response;
use axum::routing::get;

use crate::AppState;
use crate::api::access::require_actor;
use crate::api::http::{
    body_validation_failed, json_ok, parse_if_match, parse_query_pairs, read_json_body,
    reject_unknown_query,
};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::preferences::service::{load_preferences, save_preferences};

/// Returns the preferences router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/me/preferences",
            get(get_preferences).put(put_preferences),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

async fn get_preferences(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &[])?;
    let stored = load_preferences(state.pool(), actor.account_id).await?;
    let view = stored.to_view()?;
    json_ok(&view, Some(view.revision))
}

async fn put_preferences(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    if principal.read_only {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Token is read-only.",
        ));
    }
    let if_match = parse_if_match(request.headers())?;
    let body: UpdatePreferencesRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let stored = save_preferences(
        state.pool(),
        &actor,
        &context,
        &body,
        if_match,
        state.auth().now(),
    )
    .await?;
    let view: AccountPreferencesView = stored.to_view()?;
    let revision = view.revision;
    json_ok(&view, Some(revision))
}
