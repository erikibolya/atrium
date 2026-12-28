//! HTTP handlers for P3-02 feedback history, retry guidance, unblock and split routes.
//!
//! Routes:
//! - `GET /api/v1/tasks/{task_id}/feedback`
//! - `PATCH /api/v1/tasks/{task_id}/feedback`
//! - `POST /api/v1/tasks/{task_id}/unblock`
//! - `POST /api/v1/tasks/{task_id}/split`
//!
//! Authorization uses the shared P1-04 `AccessPolicy` and P1-05 PAT policy helpers; CSRF and
//! agent-token denial are enforced by the shared extractor/middleware. Handler code only parses
//! strict DTOs, maps errors and calls the transactional feedback service.

use atrium_contracts::feedback::{
    FeedbackHistoryQuery, RetryGuidanceResponse, SplitTaskRequest, UnblockRequest,
    UpdateRetryGuidanceRequest,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::response::Response;
use axum::routing::{get, post};

use crate::AppState;
use crate::api::access::{
    MutationCredential, load_task_authorized, lock_task_authorized, map_queue_error, require_actor,
};
use crate::api::http::{
    database_error, json_ok, parse_if_match, parse_path_uuid, parse_query_pairs, parse_query_u32,
    query_validation_failed, read_json_body, read_json_body_or_default, reject_unknown_query,
    revision_conflict_error, single_query_value, validate_body,
};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::ApiResult;
use crate::feedback::error::FeedbackError;
use crate::feedback::service::{
    FeedbackService, split_response_from_outcome, task_view_from_record,
    unblock_response_from_outcome, validate_idempotency_key,
};

const IDEMPOTENCY_KEY_HEADER: &str = "idempotency-key";
const IDEMPOTENT_REPLAY_HEADER: &str = "x-atrium-idempotent-replay";

/// Returns the P3-02 feedback router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/tasks/{task_id}/feedback",
            get(get_feedback).patch(update_retry_guidance),
        )
        .route("/api/v1/tasks/{task_id}/unblock", post(unblock_task))
        .route("/api/v1/tasks/{task_id}/split", post(split_task))
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn idempotency_key_from_headers(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(IDEMPOTENCY_KEY_HEADER) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        FeedbackError::Validation(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )])
        .into_api_error()
    })?;
    validate_idempotency_key(Some(raw)).map_err(FeedbackError::into_api_error)
}

fn check_revision_inputs(
    body_expected: Option<u64>,
    if_match: Option<u64>,
    current: u64,
) -> ApiResult<()> {
    if let (Some(body), Some(header)) = (body_expected, if_match)
        && body != header
    {
        return Err(revision_conflict_error(current));
    }
    Ok(())
}

fn with_replay_header(mut response: Response, replayed: bool) -> Response {
    if replayed {
        response.headers_mut().insert(
            HeaderName::from_static(IDEMPOTENT_REPLAY_HEADER),
            HeaderValue::from_static("true"),
        );
    }
    response
}

async fn get_feedback(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id_raw)?;
    let _ = load_task_authorized(
        &state,
        &actor,
        task_id,
        Capability::TaskRead,
        &["task:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor"])?;
    let query = FeedbackHistoryQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
    };
    query.validate().map_err(query_validation_failed)?;
    let service = FeedbackService::new(state.pool().clone());
    let view = service
        .feedback_history(task_id, &query)
        .await
        .map_err(FeedbackError::into_api_error)?;
    let revision = view.task_revision;
    json_ok(&view, Some(revision))
}

async fn update_retry_guidance(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id_raw)?;
    let if_match = parse_if_match(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_authorized(
        &mut tx,
        &actor,
        task_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: UpdateRetryGuidanceRequest = read_json_body(request).await?;
    validate_body(&body)?;
    check_revision_inputs(body.expected_revision, if_match, task.revision)?;
    let expected_revision = body.expected_revision.or(if_match);
    let now = state.auth().now();
    let outcome = FeedbackService::update_retry_guidance_in_tx(
        &mut tx,
        task_id,
        &body,
        actor.queue_actor(),
        expected_revision,
        now,
    )
    .await
    .map_err(FeedbackError::into_api_error)?;
    credential
        .access(&state, tx.as_mut(), task.project_id, Capability::TaskWrite)
        .await?
        .edit(&outcome.task)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let response = RetryGuidanceResponse {
        task: task_view_from_record(&outcome.task).map_err(FeedbackError::into_api_error)?,
    };
    json_ok(&response, Some(outcome.task.revision))
}

async fn unblock_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id_raw)?;
    let if_match = parse_if_match(request.headers())?;
    let idempotency_key = idempotency_key_from_headers(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_authorized(
        &mut tx,
        &actor,
        task_id,
        Capability::TaskReview,
        &["task:write", "task:review"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: UnblockRequest = read_json_body_or_default(request).await?;
    validate_body(&body)?;
    check_revision_inputs(body.expected_revision, if_match, task.revision)?;
    let expected_revision = body.expected_revision.or(if_match);
    let now = state.auth().now();
    let write = FeedbackService::unblock_authenticated_in_tx(
        &mut tx,
        task_id,
        &body,
        actor.queue_actor(),
        principal.kind == atrium_contracts::auth::PrincipalKind::Session,
        Some(state.artifact_store()),
        expected_revision,
        idempotency_key.as_deref(),
        now,
    )
    .await
    .map_err(FeedbackError::into_api_error)?;
    write.verify_files().await?;
    let checked = credential
        .check(&state, tx.as_mut(), task.project_id, Capability::TaskReview)
        .await?;
    let outcome = write.commit(tx, checked).await.map_err(map_queue_error)?;
    let response =
        unblock_response_from_outcome(&outcome).map_err(FeedbackError::into_api_error)?;
    let revision = outcome.task.revision;
    let response = json_ok(&response, Some(revision))?;
    Ok(with_replay_header(response, outcome.replayed))
}

async fn split_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id_raw)?;
    let if_match = parse_if_match(request.headers())?;
    let idempotency_key = idempotency_key_from_headers(request.headers())?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_authorized(
        &mut tx,
        &actor,
        task_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: SplitTaskRequest = read_json_body(request).await?;
    validate_body(&body)?;
    check_revision_inputs(body.expected_revision, if_match, task.revision)?;
    let expected_revision = body.expected_revision.or(if_match);
    let now = state.auth().now();
    let outcome = FeedbackService::split_task_in_tx(
        &mut tx,
        task_id,
        &body,
        actor.queue_actor(),
        expected_revision,
        idempotency_key.as_deref(),
        now,
    )
    .await
    .map_err(FeedbackError::into_api_error)?;
    let access = credential
        .access(&state, tx.as_mut(), task.project_id, Capability::TaskWrite)
        .await?;
    if !outcome.replayed {
        for (_, child) in &outcome.children {
            access.submission(child)?;
        }
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    let revision = outcome.parent.revision;
    let response = split_response_from_outcome(&outcome).map_err(FeedbackError::into_api_error)?;
    let response = json_ok(&response, Some(revision))?;
    Ok(with_replay_header(response, outcome.replayed))
}
