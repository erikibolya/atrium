//! Design generation job HTTP handlers (`.../design/studies/{study_id}/generations...`).

use std::collections::BTreeMap;

use crate::AppState;
use crate::api::access::{authorize_project, require_project_actor as require_actor};
use crate::api::http::{
    json_ok, parse_if_match, parse_path_uuid, parse_query_pairs, parse_query_u32,
    query_validation_failed, read_json_body_or_default, reject_unknown_query,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::design::generation::{
    cancel_generation, get_generation_job, list_generation_jobs, request_generation,
    retry_generation,
};
use crate::design::handlers::{idempotency_key_header, with_replay_header};
use crate::error::ApiResult;
use atrium_contracts::design::{DesignJobActionRequest, RequestDesignGenerationRequest};
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};

const DEFAULT_LIST_LIMIT: u32 = 50;

/// Returns the generation router merged by the Design Studio router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/generations",
            get(list_generations_handler).post(request_generation_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/generations/{job_id}",
            get(get_generation_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/generations/{job_id}/retry",
            post(retry_generation_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/generations/{job_id}/cancel",
            post(cancel_generation_handler),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn parse_limit(params: &BTreeMap<String, Vec<String>>) -> ApiResult<u32> {
    Ok(parse_query_u32(params, "limit")?.unwrap_or(DEFAULT_LIST_LIMIT))
}

async fn list_generations_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let study_id = parse_path_uuid(&study_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignRead,
        &["design:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor"])?;
    let limit = parse_limit(&params)?;
    if limit == 0 || limit > 200 {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let cursor = crate::api::http::single_query_value(&params, "cursor")?.map(str::to_owned);
    let page = list_generation_jobs(&state, project_id, study_id, limit, cursor).await?;
    json_ok(&page, None)
}

async fn get_generation_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id, job_id)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let study_id = parse_path_uuid(&study_id)?;
    let job_id = parse_path_uuid(&job_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignRead,
        &["design:read"],
    )
    .await?;
    let job = get_generation_job(&state, project_id, study_id, job_id).await?;
    json_ok(&job, None)
}

async fn request_generation_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, study_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let study_id = parse_path_uuid(&study_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let idempotency_key = idempotency_key_header(request.headers())?;
    let body: RequestDesignGenerationRequest = read_json_body_or_default(request).await?;
    let response = request_generation(
        &state,
        &actor,
        &context,
        project_id,
        study_id,
        &body,
        idempotency_key.as_deref(),
        if_match,
    )
    .await?;
    let revision = response.study.revision;
    let replayed = response.replayed;
    let response = json_ok(&response, Some(revision))?;
    Ok(with_replay_header(response, replayed))
}

async fn retry_generation_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, study_id, job_id)): Path<(String, String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let study_id = parse_path_uuid(&study_id)?;
    let job_id = parse_path_uuid(&job_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let key = idempotency_key_header(request.headers())?;
    let body: DesignJobActionRequest = read_json_body_or_default(request).await?;
    let response = retry_generation(
        &state,
        &actor,
        &context,
        project_id,
        study_id,
        job_id,
        &super::retry::RetryRequest {
            expected_revision: body.expected_revision,
            if_match,
            key,
        },
    )
    .await?;
    Ok(with_replay_header(
        json_ok(&response, Some(response.study.revision))?,
        response.replayed,
    ))
}

async fn cancel_generation_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, study_id, job_id)): Path<(String, String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let study_id = parse_path_uuid(&study_id)?;
    let job_id = parse_path_uuid(&job_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let body: DesignJobActionRequest = read_json_body_or_default(request).await?;
    let response = cancel_generation(
        &state,
        &actor,
        &context,
        project_id,
        study_id,
        job_id,
        body.expected_revision,
        if_match,
    )
    .await?;
    json_ok(&response, Some(response.study.revision))
}
