#![allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::map_unwrap_or,
    clippy::doc_markdown,
    clippy::similar_names
)]

//! HTTP handlers for Environment Management (`/api/v1/projects/{project_id}/environments...`).
//!
//! All routes are project-scoped, mapped through [`AccessPolicy`] capabilities, enforce PAT
//! scopes/read-only/project allowlists via the shared token policy middleware, reject agent/worker
//! tokens, and every mutation is audited in the same transaction as the state change.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::HEADER_IDEMPOTENT_REPLAY;
use atrium_contracts::environments::{
    CancelDeploymentRequest, CreateCandidateRequest, CreateEnvironmentRequest,
    CreateEnvironmentSecretBindingRequest, EnvironmentCandidateId, EnvironmentDeploymentId,
    EnvironmentId, ProductionDeployRequest, PromoteCandidateRequest, RollbackDeploymentRequest,
    TriggerDeploymentRequest, UpdateEnvironmentRequest,
};
use atrium_contracts::validation::Validate;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};

use crate::AppState;
use crate::api::access::{MutationCredential, authorize_project, require_project_actor};
use crate::api::http::{
    invalid_query_value, json_ok, parse_if_match, parse_path_uuid, parse_query_pairs,
    parse_query_u64, read_json_body, read_json_body_or_default, reject_unknown_query,
    single_query_value,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::environments::error::EnvironmentError;
use crate::environments::service;

/// PAT scopes accepted for environment reads.
pub const ENVIRONMENT_READ_SCOPES: &[&str] = &["environment:read", "project:read"];

/// Returns the environments router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/environments",
            get(list_environments).post(create_environment),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}",
            get(get_environment)
                .patch(update_environment)
                .delete(delete_environment),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/deployments",
            get(list_deployments).post(trigger_deployment),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/deployments/{deployment_id}/refresh",
            post(refresh_deployment),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/deployments/{deployment_id}/cancel",
            post(cancel_deployment),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/rollback",
            post(rollback_deployment),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/events",
            get(list_deployment_events),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/production-deployments",
            post(deploy_production),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/production-target",
            get(production_target),
        )
        .route(
            "/api/v1/projects/{project_id}/environments/{environment_id}/candidates/{candidate_id}/promote",
            post(promote_candidate),
        )
        .route(
            "/api/v1/projects/{project_id}/environment-candidates",
            get(list_candidates).post(create_candidate),
        )
        .route(
            "/api/v1/projects/{project_id}/environment-secret-bindings",
            get(list_secret_bindings).post(create_secret_binding),
        )
        .route(
            "/api/v1/projects/{project_id}/environment-secret-bindings/{binding_id}",
            axum::routing::delete(delete_secret_binding),
        )
        .route(
            "/api/v1/tasks/{task_id}/deployments",
            get(task_deployment_summary),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn map(error: EnvironmentError) -> crate::error::ApiError {
    error.into_api_error()
}

fn with_replay_header(mut response: Response, replayed: bool) -> Response {
    if replayed {
        response.headers_mut().insert(
            header::HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    let _ = HEADER_IDEMPOTENT_REPLAY;
    response
}

fn parse_environment_id(raw: &str) -> crate::error::ApiResult<uuid::Uuid> {
    parse_path_uuid(raw)
}

fn parse_optional_expected_revision(request: &Request) -> crate::error::ApiResult<Option<u64>> {
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["expected_revision"])?;
    let revision = parse_query_u64(&params, "expected_revision")?;
    if revision.is_some_and(|n| n == 0 || i64::try_from(n).is_err()) {
        return Err(invalid_query_value(
            "expected_revision",
            "Must be a positive signed 64-bit integer.",
        ));
    }
    Ok(revision)
}

async fn list_environments(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let page = service::list_environments(&state, project_id)
        .await
        .map_err(map)?;
    json_ok(&page, None)
}

async fn create_environment(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentManage,
        &["environment:manage"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: CreateEnvironmentRequest = read_json_body(request).await?;
    let environment = service::create_environment(&state, &actor, project_id, &body, &credential)
        .await
        .map_err(map)?;
    let revision = environment.revision;
    json_ok(&environment, Some(revision))
}

async fn get_environment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let environment = service::get_environment(&state, project_id, environment_id)
        .await
        .map_err(map)?;
    let revision = environment.revision;
    json_ok(&environment, Some(revision))
}

async fn update_environment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentManage,
        &["environment:manage"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: UpdateEnvironmentRequest = read_json_body(request).await?;
    if let Err(issues) = body.validate() {
        return Err(crate::api::http::validation_failed_error(issues));
    }
    let environment = service::update_environment(
        &state,
        &actor,
        project_id,
        environment_id,
        &body,
        if_match,
        &credential,
    )
    .await
    .map_err(map)?;
    let revision = environment.revision;
    json_ok(&environment, Some(revision))
}

async fn delete_environment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentManage,
        &["environment:manage"],
    )
    .await?;
    let expected = parse_optional_expected_revision(&request)?;
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    service::delete_environment(
        &state,
        &actor,
        project_id,
        environment_id,
        expected,
        if_match,
        &credential,
    )
    .await
    .map_err(map)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn list_deployments(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let page = service::list_deployments(&state, project_id, environment_id)
        .await
        .map_err(map)?;
    json_ok(&page, None)
}

async fn list_deployment_events(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let page = service::list_deployment_events(&state, project_id, environment_id)
        .await
        .map_err(map)?;
    json_ok(&page, None)
}

async fn trigger_deployment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentDeploy,
        &["environment:deploy"],
    )
    .await?;
    let headers = request.headers().clone();
    let body: TriggerDeploymentRequest = read_json_body(request).await?;
    let (deployment, replayed) =
        service::trigger_deployment(&state, &actor, project_id, environment_id, &body, &headers)
            .await
            .map_err(map)?;
    let revision = deployment.candidate_id.as_ref().map(|_| 1_u64).unwrap_or(1);
    let response = json_ok(&deployment, Some(revision))?;
    Ok(with_replay_header(response, replayed))
}

/// Authorizes a deployment lane operation (refresh/cancel/rollback). Non-production
/// environments use deploy rights; production is a protected lane that requires approve rights
/// held by a human manager/owner session (PATs, including deploy-only tokens, are rejected).
async fn authorize_deployment_lane_operation(
    state: &AppState,
    principal: &Principal,
    actor: &crate::api::access::Actor<'_>,
    project_id: uuid::Uuid,
    environment_id: uuid::Uuid,
) -> crate::error::ApiResult<()> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| crate::api::http::database_error(&error))?;
    let project_access =
        crate::api::access::load_project_access(&mut connection, project_id, actor.account_id)
            .await?;
    let Some((status, role)) = project_access else {
        return Err(crate::error::ApiError::not_found());
    };
    // The full environment view needs more queries and pool connections.
    // Only the lane matters here. The service rechecks it under the row lock.
    let production: bool = sqlx::query_scalar(
        "SELECT kind='production' FROM environments WHERE project_id=$1 AND id=$2",
    )
    .bind(project_id)
    .bind(environment_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| crate::api::http::database_error(&error))?
    .ok_or_else(crate::error::ApiError::not_found)?;
    let capability = if production {
        Capability::EnvironmentApprove
    } else {
        Capability::EnvironmentDeploy
    };
    let scopes: &[&str] = if capability == Capability::EnvironmentApprove {
        &["environment:approve"]
    } else {
        &["environment:deploy"]
    };
    crate::api::access::apply_policy(actor, role, status, capability)?;
    crate::api::access::check_pat_project(principal, project_id, scopes, true)?;
    if capability == Capability::EnvironmentApprove && principal.kind != PrincipalKind::Session {
        return Err(crate::api::http::forbidden_error());
    }
    Ok(())
}

async fn refresh_deployment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id, deployment_id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    let deployment_id = parse_path_uuid(&deployment_id)?;
    authorize_deployment_lane_operation(&state, &principal, &actor, project_id, environment_id)
        .await?;
    let deployment = service::refresh_deployment(
        &state,
        &actor,
        project_id,
        environment_id,
        deployment_id,
        &headers,
    )
    .await
    .map_err(map)?;
    json_ok(&deployment, None)
}

async fn cancel_deployment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id, deployment_id)): Path<(String, String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    let deployment_id = parse_path_uuid(&deployment_id)?;
    authorize_deployment_lane_operation(&state, &principal, &actor, project_id, environment_id)
        .await?;
    let headers = request.headers().clone();
    let body: CancelDeploymentRequest = read_json_body_or_default(request).await?;
    let deployment = service::cancel_deployment(
        &state,
        &actor,
        project_id,
        environment_id,
        deployment_id,
        &body,
        &headers,
    )
    .await
    .map_err(map)?;
    json_ok(&deployment, None)
}

async fn rollback_deployment(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    // Rollback on production is a protected operation requiring approve rights.
    authorize_deployment_lane_operation(&state, &principal, &actor, project_id, environment_id)
        .await?;
    let headers = request.headers().clone();
    let body: RollbackDeploymentRequest = read_json_body(request).await?;
    let (deployment, replayed) =
        service::rollback_deployment(&state, &actor, project_id, environment_id, &body, &headers)
            .await
            .map_err(map)?;
    let response = json_ok(&deployment, None)?;
    Ok(with_replay_header(response, replayed))
}

async fn deploy_production(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, environment_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let _ = &context;
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentApprove,
        &["environment:approve"],
    )
    .await?;
    // Production approval is an explicit human session action; scoped PATs (even with
    // environment:approve) and automated principals are rejected.
    if principal.kind != PrincipalKind::Session {
        return Err(crate::api::http::forbidden_error());
    }
    let headers = request.headers().clone();
    let body: ProductionDeployRequest = read_json_body(request).await?;
    let (deployment, replayed) =
        service::deploy_production(&state, &actor, project_id, environment_id, &body, &headers)
            .await
            .map_err(map)?;
    let response = json_ok(&deployment, None)?;
    Ok(with_replay_header(response, replayed))
}

async fn production_target(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let view = service::production_target(&state, project_id, environment_id)
        .await
        .map_err(map)?;
    json_ok(&view, None)
}

async fn list_candidates(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let page = service::list_candidates(&state, project_id)
        .await
        .map_err(map)?;
    json_ok(&page, None)
}

async fn create_candidate(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentDeploy,
        &["environment:deploy"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: CreateCandidateRequest = read_json_body(request).await?;
    let (candidate, replayed) =
        service::create_candidate(&state, &actor, project_id, &body, &credential)
            .await
            .map_err(map)?;
    let response = json_ok(&candidate, Some(1))?;
    Ok(with_replay_header(response, replayed))
}

async fn promote_candidate(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, environment_id, candidate_id)): Path<(String, String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let environment_id = parse_environment_id(&environment_id)?;
    let candidate_id = parse_path_uuid(&candidate_id)?;
    let _ = EnvironmentCandidateId::from_uuid(candidate_id);
    let _ = EnvironmentDeploymentId::from_uuid(candidate_id);
    let _ = EnvironmentId::from_uuid(environment_id);
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentDeploy,
        &["environment:deploy"],
    )
    .await?;
    let headers = request.headers().clone();
    let body: PromoteCandidateRequest = read_json_body_or_default(request).await?;
    let (deployment, replayed) = service::promote_candidate(
        &state,
        &actor,
        project_id,
        environment_id,
        candidate_id,
        &body,
        &headers,
    )
    .await
    .map_err(map)?;
    let response = json_ok(&deployment, None)?;
    Ok(with_replay_header(response, replayed))
}

async fn list_secret_bindings(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let page = service::list_secret_bindings(&state, project_id)
        .await
        .map_err(map)?;
    json_ok(&page, None)
}

async fn create_secret_binding(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentManage,
        &["environment:manage"],
    )
    .await?;
    if !crate::authz::AccessPolicy::is_global_admin(actor.global_role) {
        return Err(crate::api::http::forbidden_error());
    }
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: CreateEnvironmentSecretBindingRequest = read_json_body(request).await?;
    let binding = service::create_secret_binding(&state, &actor, project_id, &body, &credential)
        .await
        .map_err(map)?;
    json_ok(&binding, Some(1))
}

async fn delete_secret_binding(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, binding_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let binding_id = parse_path_uuid(&binding_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentManage,
        &["environment:manage"],
    )
    .await?;
    if !crate::authz::AccessPolicy::is_global_admin(actor.global_role) {
        return Err(crate::api::http::forbidden_error());
    }
    let credential = MutationCredential::new(&principal, &headers)?;
    service::delete_secret_binding(&state, &actor, project_id, binding_id, &credential)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn task_deployment_summary(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
) -> crate::error::ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    // Load task's project and apply the shared capability/visibility matrix.
    let project_id: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL")
            .bind(task_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| crate::api::http::database_error(&error))?;
    let Some(project_id) = project_id else {
        return Err(crate::error::ApiError::not_found());
    };
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::EnvironmentRead,
        ENVIRONMENT_READ_SCOPES,
    )
    .await?;
    let view = service::task_deployment_summary(&state, project_id, task_id)
        .await
        .map_err(map)?;
    json_ok(&view, None)
}

// Keep imports used by route/body types referenced in docs and future endpoints.
const _: () = {
    let _ = std::mem::size_of::<HeaderMap>();
    let _ = std::mem::size_of::<Body>();
    let _ = single_query_value;
};
