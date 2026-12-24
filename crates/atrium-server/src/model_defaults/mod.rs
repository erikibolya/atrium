//! Instance-wide default `OpenCode` models per canonical role (AT-S09).
//!
//! Routes under the versioned `/api/v1` base:
//! - `GET /api/v1/settings/model-defaults` — returns the four role defaults, revision and weak
//!   `ETag: W/"<revision>"`. Any active account-backed principal (session or PAT, including
//!   read-only PATs) may read; agent tokens are rejected by the global token policy and
//!   [`require_actor`].
//! - `PUT /api/v1/settings/model-defaults` — full replacement of all four role defaults.
//! - `PATCH /api/v1/settings/model-defaults` — partial update of one or more role defaults.
//!
//! Both mutations require a global `owner`/`admin` account (a project `manager` without global
//! rights is rejected with `403 forbidden`), cookie CSRF protection via the shared extractor, and
//! a PAT with the `ops:admin` scope (read-only PATs are rejected). A revision precondition is
//! mandatory: `expected_revision` and/or `If-Match: W/"<revision>"` must be supplied and stale
//! revisions return `409 revision_conflict` with `details.revision`. Reads return roles and
//! revision from one database snapshot. Each successful write updates the four persisted role
//! rows and records an additive `instance.model_defaults.updated` audit row in the same
//! transaction. Only model references and optional variants are stored or audited; provider
//! credentials are never accepted, stored or logged.

pub(crate) mod availability;
mod service;

pub(crate) use service::{
    resolve_agent_model_in, resolve_claim_phase_in, resolve_phase_model_for_project,
    resolve_role_model_in,
};

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::model_defaults::{
    InstanceModelDefaultsView, PatchInstanceModelDefaultsRequest,
    UpdateInstanceModelDefaultsRequest,
};
use atrium_contracts::validation::Validate;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::get;

use crate::AppState;
use crate::api::access::{Actor, require_actor};
use crate::api::http::{
    body_validation_failed, forbidden_error, insufficient_scope_error, json_ok, parse_if_match,
    parse_path_uuid, parse_query_pairs, read_json_body, reject_unknown_query, single_query_value,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, Capability};
use crate::model_defaults::service::{
    ModelDefaultsWrite, load_model_defaults, save_model_defaults,
};
use crate::tokens::principal_has_any_scope;

/// Returns the model defaults router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/settings/model-defaults",
            get(get_model_defaults)
                .put(put_model_defaults)
                .patch(patch_model_defaults),
        )
        .route(
            "/api/v1/projects/{project_id}/model-availability",
            get(get_project_model_availability),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn require_model_defaults_admin(principal: &Principal) -> crate::error::ApiResult<Actor<'_>> {
    let actor = require_actor(principal)?;
    if !AccessPolicy::is_global_admin(actor.global_role) {
        return Err(forbidden_error());
    }
    if matches!(principal.kind, PrincipalKind::Pat) {
        if !principal_has_any_scope(principal, &["ops:admin"]) {
            return Err(insufficient_scope_error(
                "Token lacks the required ops:admin scope.",
            ));
        }
        if principal.read_only {
            return Err(insufficient_scope_error("Token is read-only."));
        }
    }
    Ok(actor)
}

async fn get_project_model_availability(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = crate::projects::access::require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| crate::api::http::database_error(&error))?;
    crate::projects::access::authorize_read(
        &mut connection,
        project_id,
        &actor,
        Capability::AgentRead,
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["include_resolved"])?;
    let include_resolved = match single_query_value(&params, "include_resolved")? {
        Some("true") => true,
        None | Some("false") => false,
        Some(_) => {
            return Err(crate::api::http::invalid_query_value(
                "include_resolved",
                "Must be true or false.",
            ));
        }
    };
    let view = availability::list_project_pauses(
        &mut connection,
        project_id,
        &principal
            .team_ids
            .iter()
            .map(|id| id.as_uuid())
            .collect::<Vec<_>>(),
        include_resolved,
        state.auth().now(),
    )
    .await?;
    json_ok(&view, None)
}

async fn get_model_defaults(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let _actor = require_actor(&principal)?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &[])?;
    let stored = load_model_defaults(state.pool()).await?;
    let view: InstanceModelDefaultsView = stored.to_view()?;
    json_ok(&view, Some(view.revision))
}

async fn put_model_defaults(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_model_defaults_admin(&principal)?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateInstanceModelDefaultsRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let stored = save_model_defaults(
        state.pool(),
        &actor,
        &context,
        ModelDefaultsWrite::Full(&body),
        if_match,
        state.auth().now(),
    )
    .await?;
    let view = stored.to_view()?;
    json_ok(&view, Some(view.revision))
}

async fn patch_model_defaults(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_model_defaults_admin(&principal)?;
    let if_match = parse_if_match(request.headers())?;
    let body: PatchInstanceModelDefaultsRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let stored = save_model_defaults(
        state.pool(),
        &actor,
        &context,
        ModelDefaultsWrite::Patch(&body),
        if_match,
        state.auth().now(),
    )
    .await?;
    let view = stored.to_view()?;
    json_ok(&view, Some(view.revision))
}
