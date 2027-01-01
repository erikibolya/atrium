#![allow(clippy::all, clippy::pedantic)]
//! HTTP handlers for the autonomy schedule/session/proposal/report/decision API.

use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde::Deserialize;

use crate::AppState;
use crate::api::access::{
    MutationCredential, authorize_project, lock_and_authorize_project, require_actor,
};
use crate::api::http::{
    database_error, json_ok, parse_if_match, parse_path_uuid, parse_query_pairs, parse_query_u32,
    parse_query_uuid, query_validation_failed, read_json_body, read_json_body_or_default,
    reject_unknown_query, single_query_value,
};
use crate::auth::Principal;
use crate::auth::RequestContext;
use crate::authz::Capability;
use crate::autonomy::model::{
    CreateAutonomyScheduleRequest, FeatureDecisionRequest, ListView, RejectProposalRequest,
    ReviewReportRequest, ScheduleActionRequest, StopSessionRequest, UpdateAutonomyScheduleRequest,
};
use crate::autonomy::service;
use crate::review::ReviewService;

pub(crate) fn deserialize_double_string<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

pub(crate) fn deserialize_double_timestamp<'de, D>(
    deserializer: D,
) -> Result<Option<Option<Timestamp>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<Timestamp>::deserialize(deserializer)?))
}

pub(crate) fn deserialize_double_u32<'de, D>(
    deserializer: D,
) -> Result<Option<Option<u32>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<u32>::deserialize(deserializer)?))
}

/// Returns the autonomy router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/autonomy/schedules",
            get(list_schedules).post(create_schedule),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/schedules/{schedule_id}",
            get(get_schedule).patch(update_schedule),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/schedules/{schedule_id}/enable",
            post(enable_schedule),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/schedules/{schedule_id}/pause",
            post(pause_schedule),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/schedules/{schedule_id}/resume",
            post(resume_schedule),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/schedules/{schedule_id}/cancel",
            post(cancel_schedule),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions",
            get(list_sessions),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}",
            get(get_session),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}/stop",
            post(stop_session),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}/report",
            get(get_report),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}/report/reviewed",
            post(mark_report_reviewed),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}/report/regenerate",
            post(regenerate_report),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}/features",
            get(list_features),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/sessions/{session_id}/features/{task_id}/decision",
            post(decide_feature),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/proposals",
            get(list_proposals),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/proposals/{proposal_id}",
            get(get_proposal),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/proposals/{proposal_id}/approve",
            post(approve_proposal),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/proposals/{proposal_id}/reject",
            post(reject_proposal),
        )
        .route(
            "/api/v1/projects/{project_id}/autonomy/decisions",
            get(list_decisions),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn parse_limit_query(
    uri: &axum::http::Uri,
    allowed: &[&str],
) -> crate::error::ApiResult<std::collections::BTreeMap<String, Vec<String>>> {
    let params = parse_query_pairs(uri);
    reject_unknown_query(&params, allowed)?;
    Ok(params)
}

async fn list_schedules(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let params = parse_limit_query(request.uri(), &["state", "cadence"])?;
    let state_filter = single_query_value(&params, "state")?.map(str::to_owned);
    let cadence_filter = single_query_value(&params, "cadence")?.map(str::to_owned);
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let rows = service::list_schedule_rows(&mut conn, project_id).await?;
    let mut items = Vec::new();
    for row in &rows {
        if let Some(filter) = state_filter.as_deref()
            && row.state.as_str() != filter
        {
            continue;
        }
        if let Some(filter) = cadence_filter.as_deref()
            && row.cadence.as_str() != filter
        {
            continue;
        }
        items.push(service::schedule_view(row)?);
    }
    json_ok(&ListView { items }, None)
}

async fn create_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let body: CreateAutonomyScheduleRequest = read_json_body(request).await?;
    let now = state.auth().now();
    let row =
        service::create_schedule_in_tx(&mut tx, project_id, Some(actor.account_id), &body, now)
            .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = service::schedule_view(&row)?;
    json_ok(&view, Some(row.revision))
}

async fn get_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, schedule_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let schedule_id = parse_path_uuid(&schedule_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let row = service::fetch_schedule(&mut conn, project_id, schedule_id)
        .await?
        .ok_or_else(crate::error::ApiError::not_found)?;
    json_ok(&service::schedule_view(&row)?, Some(row.revision))
}

async fn update_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, schedule_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let schedule_id = parse_path_uuid(&schedule_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateAutonomyScheduleRequest = read_json_body(request).await?;
    let now = state.auth().now();
    let row = service::update_schedule_in_tx(
        &mut tx,
        project_id,
        schedule_id,
        Some(actor.account_id),
        body.expected_revision,
        if_match,
        &body,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::schedule_view(&row)?, Some(row.revision))
}

async fn run_schedule_action(
    state: &AppState,
    principal: &Principal,
    project_id: &str,
    schedule_id: &str,
    request: Request,
    action: &str,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(principal)?;
    let project_id = parse_path_uuid(project_id)?;
    let schedule_id = parse_path_uuid(schedule_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let body: ScheduleActionRequest = read_json_body_or_default(request).await?;
    let now = state.auth().now();
    let row = service::schedule_action_in_tx(
        &mut tx,
        project_id,
        schedule_id,
        Some(actor.account_id),
        action,
        body.expected_revision,
        if_match,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::schedule_view(&row)?, Some(row.revision))
}

async fn enable_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, schedule_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    run_schedule_action(
        &state,
        &principal,
        &project_id,
        &schedule_id,
        request,
        "enable",
    )
    .await
}

async fn pause_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, schedule_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    run_schedule_action(
        &state,
        &principal,
        &project_id,
        &schedule_id,
        request,
        "pause",
    )
    .await
}

async fn resume_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, schedule_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    run_schedule_action(
        &state,
        &principal,
        &project_id,
        &schedule_id,
        request,
        "resume",
    )
    .await
}

async fn cancel_schedule(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, schedule_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    run_schedule_action(
        &state,
        &principal,
        &project_id,
        &schedule_id,
        request,
        "cancel",
    )
    .await
}

async fn list_sessions(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let params = parse_limit_query(request.uri(), &["schedule_id", "state", "limit"])?;
    let schedule_id = parse_query_uuid(&params, "schedule_id")?;
    let state_filter = single_query_value(&params, "state")?.map(str::to_owned);
    if let Some(value) = state_filter.as_deref()
        && !matches!(
            value,
            "scheduled"
                | "starting"
                | "running"
                | "finalizing"
                | "completed"
                | "stopped"
                | "failed"
                | "skipped"
                | "cancelled"
                | "expired"
        )
    {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/state",
            "invalid_enum",
            "Unknown session state.",
        )]));
    }
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let rows = service::list_session_rows(
        &mut conn,
        project_id,
        schedule_id,
        state_filter.as_deref(),
        limit,
    )
    .await?;
    let items = rows
        .iter()
        .map(service::session_view)
        .collect::<crate::error::ApiResult<Vec<_>>>()?;
    json_ok(&ListView { items }, None)
}

async fn get_session(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, session_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let row = service::fetch_session(&mut conn, project_id, session_id)
        .await?
        .ok_or_else(crate::error::ApiError::not_found)?;
    let mut view = service::session_view(&row)?;
    let page = service::feature_page_in_conn(&mut conn, project_id, session_id, None, 200).await?;
    view.features = Some(page.items);
    view.features_next_cursor = page.next_cursor;
    json_ok(&view, None)
}

async fn list_features(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, session_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    if service::fetch_session(&mut conn, project_id, session_id)
        .await?
        .is_none()
    {
        return Err(crate::error::ApiError::not_found());
    }
    let params = parse_limit_query(request.uri(), &["cursor", "limit"])?;
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(200);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Limit must be between 1 and 200.",
        )]));
    }
    let cursor = single_query_value(&params, "cursor")?;
    let page =
        service::feature_page_in_conn(&mut conn, project_id, session_id, cursor, limit).await?;
    json_ok(&page, None)
}

async fn decide_feature(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, session_id, task_id)): Path<(String, String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    let task_id = parse_path_uuid(&task_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::TaskReview,
        &["task:review"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: FeatureDecisionRequest = read_json_body(request).await?;
    let now = state.auth().now();
    let review_service =
        ReviewService::new(state.pool().clone()).with_artifact_store(state.artifact_store());
    let write = service::decide_feature_in_tx(
        &mut tx,
        &review_service,
        project_id,
        session_id,
        task_id,
        actor.account_id,
        &body,
        crate::review::HumanReviewContext {
            request_id: Some(context.request_id),
            allowed_team_ids: actor.allowed_team_ids(),
            ip_address: context.ip_address.clone(),
            user_agent: context.user_agent.clone(),
            token_id: actor
                .principal
                .token_id
                .map(atrium_contracts::PatId::as_uuid),
        },
        now,
    )
    .await?;
    write.verify_files().await?;
    let checked = credential
        .check(&state, tx.as_mut(), project_id, Capability::TaskReview)
        .await?;
    let response = write.commit(tx, checked).await?;
    json_ok(&response, None)
}

async fn stop_session(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, session_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let body: StopSessionRequest = read_json_body_or_default(request).await?;
    let now = state.auth().now();
    let row = service::stop_session_in_tx(
        &mut tx,
        project_id,
        session_id,
        actor.account_id,
        body.detail.as_deref(),
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::session_view(&row)?, None)
}

async fn get_report(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, session_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let params = parse_limit_query(request.uri(), &["version"])?;
    let version = parse_query_u32(&params, "version")?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let row = service::fetch_report(&mut conn, project_id, session_id, version)
        .await?
        .ok_or_else(crate::error::ApiError::not_found)?;
    let payload_valid = row.report.get("schema").and_then(|value| value.as_str())
        == Some("autonomy-report/v1")
        && row
            .report
            .get("session_id")
            .and_then(|value| value.as_str())
            == Some(row.session_id.to_string().as_str());
    if !payload_valid {
        return Err(crate::error::ApiError::new(
            crate::error::ErrorCode::Conflict,
            "Stored autonomy report payload is invalid; regenerate it.",
        ));
    }
    json_ok(&service::report_view(&row)?, None)
}

async fn regenerate_report(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, session_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let now = state.auth().now();
    let row =
        service::regenerate_report_in_tx(&mut tx, project_id, session_id, actor.account_id, now)
            .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::report_view(&row)?, None)
}

async fn mark_report_reviewed(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, session_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let session_id = parse_path_uuid(&session_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let body: ReviewReportRequest = read_json_body_or_default(request).await?;
    let now = state.auth().now();
    let row = service::review_report_version_in_tx(
        &mut tx,
        project_id,
        session_id,
        actor.account_id,
        body.expected_version,
        body.note.as_deref(),
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::report_view(&row)?, None)
}

async fn list_proposals(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let params = parse_limit_query(request.uri(), &["session_id", "state"])?;
    let session_id = parse_query_uuid(&params, "session_id")?;
    let state_filter = single_query_value(&params, "state")?.map(str::to_owned);
    if let Some(value) = state_filter.as_deref()
        && !matches!(value, "proposed" | "promoted" | "rejected" | "expired")
    {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/state",
            "invalid_enum",
            "Unknown proposal state.",
        )]));
    }
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let rows =
        service::list_proposal_rows(&mut conn, project_id, session_id, state_filter.as_deref())
            .await?;
    let items = rows
        .iter()
        .map(service::proposal_view)
        .collect::<crate::error::ApiResult<Vec<_>>>()?;
    json_ok(&ListView { items }, None)
}

async fn get_proposal(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, proposal_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let proposal_id = parse_path_uuid(&proposal_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let row = service::fetch_proposal(&mut conn, project_id, proposal_id)
        .await?
        .ok_or_else(crate::error::ApiError::not_found)?;
    json_ok(&service::proposal_view(&row)?, None)
}

async fn approve_proposal(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, proposal_id)): Path<(String, String)>,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let proposal_id = parse_path_uuid(&proposal_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let now = state.auth().now();
    let row =
        service::approve_proposal_in_tx(&mut tx, project_id, proposal_id, actor.account_id, now)
            .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::proposal_view(&row)?, None)
}

async fn reject_proposal(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, proposal_id)): Path<(String, String)>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let proposal_id = parse_path_uuid(&proposal_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectLoopManage,
        &["project:write"],
    )
    .await?;
    let body: RejectProposalRequest = read_json_body(request).await?;
    let now = state.auth().now();
    let row = service::reject_proposal_in_tx(
        &mut tx,
        project_id,
        proposal_id,
        actor.account_id,
        &body.feedback,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&service::proposal_view(&row)?, None)
}

async fn list_decisions(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> crate::error::ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let params = parse_limit_query(request.uri(), &[])?;
    let _ = params;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let items = service::list_decision_rows(&mut conn, project_id).await?;
    json_ok(&ListView { items }, None)
}
