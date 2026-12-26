//! Design Studio HTTP handlers (`/api/v1/projects/{project_id}/design/...`).

use std::collections::BTreeMap;

use crate::AppState;
use crate::api::access::{authorize_project, require_project_actor as require_actor};
use crate::api::http::{
    body_validation_failed, database_error, invalid_query_value, json_ok, parse_if_match,
    parse_path_uuid, parse_query_pairs, parse_query_u32, query_validation_failed, read_json_body,
    read_json_body_or_default, reject_unknown_query, single_query_value,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::design::live_preview_host::LivePreviewSettings;
use crate::design::service::{
    create_comment, create_handoff, create_study, create_study_from_brief, decision_actor_for,
    get_handoff, get_render_job, get_study, get_study_brief_link, list_comments, list_decisions,
    list_render_jobs, list_rounds, list_studies, list_variants, load_activity, record_decision,
    request_render, retry_render, update_brief,
};
use crate::design::{
    get_live_preview_status, resolve_host_for_state, start_live_preview_session,
    stop_live_preview_sessions,
};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::preview::live_proxy::attach_live_preview_url;
use atrium_contracts::HEADER_IDEMPOTENT_REPLAY;
use atrium_contracts::common::CursorPage;
use atrium_contracts::design::{
    CreateDesignCommentRequest, CreateDesignDecisionRequest, CreateDesignHandoffRequest,
    CreateDesignStudyRequest, DesignJobActionRequest, DesignStudyStatus,
    RequestDesignRenderRequest, UpdateDesignBriefRequest, VariantDecisionRequest,
};
use atrium_contracts::design_brief_link::CreateBriefDesignStudyRequest;
use atrium_contracts::preview::StartLivePreviewRequest;
use atrium_contracts::validation::Validate;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;

const DEFAULT_LIST_LIMIT: u32 = 50;
const MAX_QUERY_TEXT_CHARS: usize = 200;

/// Returns the Design Studio router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/design/studies",
            get(list_studies_handler).post(create_study_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/design-studies",
            post(create_study_from_brief_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/activity",
            get(activity_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}",
            get(get_study_handler).patch(update_brief_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/brief-link",
            get(get_study_brief_link_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/rounds",
            get(list_rounds_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/variants",
            get(list_variants_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/live-preview",
            get(get_live_preview_handler)
                .post(start_live_preview_handler)
                .delete(stop_live_preview_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/decisions",
            get(list_decisions_handler).post(create_decision_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/variants/{variant_id}/decisions",
            post(create_variant_decision_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/renders",
            get(list_renders_handler).post(request_render_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/renders/{job_id}",
            get(get_render_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/renders/{job_id}/retry",
            post(retry_render_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/comments",
            get(list_comments_handler).post(create_comment_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/design/studies/{study_id}/decision-handoff",
            get(get_handoff_handler).post(create_handoff_handler),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn parse_limit(params: &BTreeMap<String, Vec<String>>) -> ApiResult<u32> {
    Ok(parse_query_u32(params, "limit")?.unwrap_or(DEFAULT_LIST_LIMIT))
}

fn parse_cursor(params: &BTreeMap<String, Vec<String>>) -> ApiResult<Option<String>> {
    Ok(single_query_value(params, "cursor")?.map(str::to_owned))
}

fn parse_query_text(
    params: &BTreeMap<String, Vec<String>>,
    name: &str,
    max_chars: usize,
) -> ApiResult<Option<String>> {
    let Some(value) = single_query_value(params, name)? else {
        return Ok(None);
    };
    if value.chars().count() > max_chars {
        return Err(invalid_query_value(name, "Query value is too long."));
    }
    Ok(Some(value.to_owned()))
}

pub(crate) fn idempotency_key_header(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get("idempotency-key") else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        body_validation_failed(vec![atrium_contracts::validation::ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be text.",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 300 {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::header(
                "/Idempotency-Key",
                "invalid_format",
                "Idempotency-Key must be 1..=300 characters.",
            ),
        ]));
    }
    Ok(Some(trimmed.to_owned()))
}

pub(crate) fn with_replay_header(mut response: Response, replayed: bool) -> Response {
    if replayed {
        response.headers_mut().insert(
            header::HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    let _ = HEADER_IDEMPOTENT_REPLAY;
    response
}

async fn list_studies_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignRead,
        &["design:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor", "status", "q"])?;
    let limit = parse_limit(&params)?;
    if limit == 0 || limit > 200 {
        return Err(query_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::query(
                "/limit",
                "out_of_range",
                "Must be between 1 and 200.",
            ),
        ]));
    }
    let cursor = parse_cursor(&params)?;
    let q = parse_query_text(&params, "q", MAX_QUERY_TEXT_CHARS)?;
    let status = single_query_value(&params, "status")?.map(str::to_owned);
    if let Some(status) = status.as_deref()
        && serde_json::from_value::<DesignStudyStatus>(json!(status)).is_err()
    {
        return Err(invalid_query_value(
            "status",
            "Unknown design study status.",
        ));
    }
    let page = list_studies(&state, project_id, limit, status, q, cursor).await?;
    json_ok(&page, None)
}

async fn create_study_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    let key = idempotency_key_header(request.headers())?;
    let body: CreateDesignStudyRequest = read_json_body(request).await?;
    let (outcome, replayed) =
        create_study(&state, &actor, &context, project_id, &body, key.as_deref()).await?;
    Ok(with_replay_header(
        json_ok(&outcome.study, Some(outcome.revision))?,
        replayed,
    ))
}

async fn create_study_from_brief_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, brief_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        crate::brief::READ_SCOPES,
    )
    .await?;
    let key = idempotency_key_header(request.headers())?;
    let body: CreateBriefDesignStudyRequest = read_json_body(request).await?;
    let (outcome, revision, replayed) = create_study_from_brief(
        &state,
        &actor,
        &context,
        project_id,
        brief_id,
        &body,
        key.as_deref(),
    )
    .await?;
    Ok(with_replay_header(
        json_ok(&outcome, Some(revision))?,
        replayed,
    ))
}

async fn get_study_brief_link_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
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
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        crate::brief::READ_SCOPES,
    )
    .await?;
    let link = get_study_brief_link(&state, project_id, study_id)
        .await?
        .ok_or_else(crate::error::ApiError::not_found)?;
    json_ok(&link, None)
}

async fn get_study_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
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
    let outcome = get_study(&state, project_id, study_id).await?;
    json_ok(&outcome.study, Some(outcome.revision))
}

async fn update_brief_handler(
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
    let body: UpdateDesignBriefRequest = read_json_body(request).await?;
    let outcome = update_brief(
        &state, &actor, &context, project_id, study_id, &body, if_match,
    )
    .await?;
    json_ok(&outcome.study, Some(outcome.revision))
}

async fn list_rounds_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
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
    let rounds = list_rounds(&state, project_id, study_id).await?;
    json_ok(&CursorPage::from_items(rounds), None)
}

async fn list_variants_handler(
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
    let cursor = parse_cursor(&params)?;
    let page = list_variants(&state, project_id, study_id, limit, cursor).await?;
    json_ok(&page, None)
}

async fn list_decisions_handler(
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
    let cursor = parse_cursor(&params)?;
    let page = list_decisions(&state, project_id, study_id, limit, cursor).await?;
    json_ok(&page, None)
}

#[allow(clippy::too_many_lines)]
async fn get_live_preview_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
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
    let enabled = state.config().preview_config().live_preview_available();
    let status = get_live_preview_status(state.pool(), project_id, study_id, enabled).await?;
    let status = attach_live_preview_url(&state, status);
    json_ok(&status, None)
}

async fn start_live_preview_handler(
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
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    let body: StartLivePreviewRequest = read_json_body(request).await?;
    let study_exists: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM design_studies WHERE id = $1 AND project_id = $2")
            .bind(study_id)
            .bind(project_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
    if study_exists.is_none() {
        return Err(ApiError::not_found());
    }
    let variant_exists: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM design_variants WHERE id = $1 AND study_id = $2")
            .bind(body.variant_id.as_uuid())
            .bind(study_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
    if variant_exists.is_none() {
        return Err(ApiError::not_found());
    }
    let config = state.config().preview_config();
    if !config.live_preview_available() {
        let reason = if config.live_preview_enabled {
            "live_preview_not_configured"
        } else {
            "live_preview_disabled"
        };
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Live preview is disabled or not configured.",
        )
        .with_details(json!({
            "reason": reason,
            "enabled": config.live_preview_enabled,
        })));
    }
    let (settings, host): (
        LivePreviewSettings,
        std::sync::Arc<dyn crate::design::LivePreviewHost>,
    ) = resolve_host_for_state(&state);
    if !settings.host_available() || !host.is_available() {
        return Err(ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview host is not available.",
        )
        .with_details(json!({
            "reason": "live_preview_host_unavailable",
            "enabled": true,
        })));
    }
    let status = start_live_preview_session(
        state.pool(),
        host.as_ref(),
        &settings,
        project_id,
        study_id,
        body.variant_id.as_uuid(),
        actor.account_id,
        state.auth().now(),
    )
    .await?;
    let status = attach_live_preview_url(&state, status);
    json_ok(&status, None)
}

async fn stop_live_preview_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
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
    let enabled = state.config().preview_config().live_preview_available();
    let (_settings, host) = resolve_host_for_state(&state);
    stop_live_preview_sessions(
        state.pool(),
        host.as_ref(),
        project_id,
        study_id,
        state.auth().now(),
    )
    .await?;
    let status = get_live_preview_status(state.pool(), project_id, study_id, enabled).await?;
    let status = attach_live_preview_url(&state, status);
    json_ok(&status, None)
}

async fn create_decision_handler(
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
        Capability::DesignDecide,
        &["design:decide"],
    )
    .await?;
    let decision_actor = decision_actor_for(&principal, actor.account_id, true);
    let if_match = parse_if_match(request.headers())?;
    let body: CreateDesignDecisionRequest = read_json_body(request).await?;
    let outcome = record_decision(
        &state,
        &actor,
        &context,
        &decision_actor,
        project_id,
        study_id,
        &body,
        if_match,
        None,
    )
    .await?;
    json_ok(&outcome.response, Some(outcome.study_revision))
}

async fn create_variant_decision_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, study_id, variant_id)): Path<(String, String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let study_id = parse_path_uuid(&study_id)?;
    let variant_id = parse_path_uuid(&variant_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignDecide,
        &["design:decide"],
    )
    .await?;
    let decision_actor = decision_actor_for(&principal, actor.account_id, true);
    let if_match = parse_if_match(request.headers())?;
    let body: VariantDecisionRequest = read_json_body(request).await?;
    if let Err(issues) = body.validate() {
        return Err(body_validation_failed(issues));
    }
    let mapped = CreateDesignDecisionRequest {
        decision: body.decision,
        variant_id: Some(atrium_contracts::ids::DesignVariantId::from_uuid(
            variant_id,
        )),
        feedback: body.feedback,
        expected_revision: body.expected_revision,
    };
    let outcome = record_decision(
        &state,
        &actor,
        &context,
        &decision_actor,
        project_id,
        study_id,
        &mapped,
        if_match,
        Some(variant_id),
    )
    .await?;
    json_ok(&outcome.response, Some(outcome.study_revision))
}

async fn request_render_handler(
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
    let body: RequestDesignRenderRequest = read_json_body(request).await?;
    let response = request_render(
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

async fn list_renders_handler(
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
    let cursor = parse_cursor(&params)?;
    let page = list_render_jobs(&state, project_id, study_id, limit, cursor).await?;
    json_ok(&page, None)
}

async fn get_render_handler(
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
    let job = get_render_job(&state, project_id, study_id, job_id).await?;
    json_ok(&job, None)
}

async fn retry_render_handler(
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
    let response = retry_render(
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
    let revision = response.study.revision;
    Ok(with_replay_header(
        json_ok(&response, Some(revision))?,
        response.replayed,
    ))
}

async fn create_comment_handler(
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
        Capability::CommentWrite,
        &["design:write"],
    )
    .await?;
    let body: CreateDesignCommentRequest = read_json_body(request).await?;
    let comment = create_comment(&state, &actor, &context, project_id, study_id, &body).await?;
    json_ok(&comment, None)
}

async fn list_comments_handler(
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
    let cursor = parse_cursor(&params)?;
    let page = list_comments(&state, project_id, study_id, limit, cursor).await?;
    json_ok(&page, None)
}

#[allow(clippy::too_many_lines)]
async fn create_handoff_handler(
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
        Capability::DesignDecide,
        &["design:decide"],
    )
    .await?;
    let decision_actor = decision_actor_for(&principal, actor.account_id, true);
    let if_match = parse_if_match(request.headers())?;
    let idempotency_key = idempotency_key_header(request.headers())?;
    let body: CreateDesignHandoffRequest = read_json_body(request).await?;
    let response = create_handoff(
        &state,
        &actor,
        &context,
        &decision_actor,
        project_id,
        study_id,
        &body,
        idempotency_key.as_deref(),
        if_match,
    )
    .await?;
    let replayed = response.replayed;
    let response = json_ok(&response, None)?;
    Ok(with_replay_header(response, replayed))
}

async fn get_handoff_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, study_id)): Path<(String, String)>,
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
    let response = get_handoff(&state, project_id, study_id).await?;
    json_ok(&response, None)
}

async fn activity_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::DesignRead,
        &["design:read"],
    )
    .await?;
    let now = state.auth().now();
    let activity = load_activity(&state, project_id, now).await?;
    json_ok(&activity, None)
}
