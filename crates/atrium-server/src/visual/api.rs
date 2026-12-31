//! HTTP handlers and router for visual captures, rounds, proof compare, intake, comments,
//! notifications, confirm/STOP and needs-attention (P5-02 / P5-07).
//!
//! Every route uses the shared contract error envelope, project visibility/role matrix
//! (`AccessPolicy`), PAT scope/allowlist/read-only checks, cookie CSRF (via `Principal`) and
//! agent-token denial (global token policy middleware). Non-members receive 404, archived project
//! mutations 409, missing PAT scopes 403 `insufficient_scope`.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::capture::{CaptureKind, CaptureSource, RoundKind};
use atrium_contracts::ids::{CaptureId, RoundId, RunId, TaskId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_contracts::visual::{
    AttachCaptureRequest, CaptureListQuery, CommentListQuery, CommentTargetKind,
    ConfirmProofRequest, ConfirmProofResponse, CreateCommentRequest, CreateRoundRequest,
    CreateTaskFromCaptureRequest, CreateTaskFromCaptureResponse, DerivationSummaryView,
    NotificationListQuery, NotificationMarkAllReadRequest, NotificationMarkAllReadResponse,
    NotificationReadResponse, NotificationUnreadCountView, RoundListQuery, StopTaskRequest,
    UpdateCommentRequest, UploadInitRequest, UploadInitResponse,
};
use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, header};
use axum::response::Response;
use axum::routing::{get, post};
use serde::Serialize;
use time::Duration;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, MutationCredential, authorize_project, require_actor};
use crate::api::http::{
    body_validation_failed, database_error, insufficient_scope_error, invalid_query_value, json_ok,
    parse_if_match, parse_path_uuid, parse_query_pairs, parse_query_u32, parse_query_uuid,
    query_validation_failed, read_json_body, read_json_body_or_default, reject_unknown_query,
    single_query_value, validate_body,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::QueueService;
use crate::tokens::principal_has_scope;
use crate::visual::media::{read_capture_multipart, visual_config};
use crate::visual::repo;
use crate::visual::service::{
    self, attach_capture_to_task, confirm_proof, create_capture_upload, create_comment,
    create_task_from_capture, delete_comment, edit_comment, is_project_manager,
    load_needs_attention,
};
use crate::visual::write::CaptureWrite;

/// Returns the visual router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/captures/{capture_id}/conversation/{turn_id}/cancel",
            post(super::conversation::cancel),
        )
        .route(
            "/api/v1/projects/{project_id}/captures/{capture_id}/conversation",
            get(super::conversation::history).post(super::conversation::ask),
        )
        .route(
            "/api/v1/projects/{project_id}/captures",
            get(list_captures).post(upload_capture),
        )
        .route(
            "/api/v1/projects/{project_id}/captures/uploads",
            post(init_capture_upload),
        )
        .route("/api/v1/captures/{capture_id}", get(get_capture))
        .route(
            "/api/v1/captures/{capture_id}/task",
            post(create_task_from_capture_handler),
        )
        .route(
            "/api/v1/captures/{capture_id}/attach",
            post(attach_capture_handler),
        )
        .route(
            "/api/v1/captures/{capture_id}/derivations",
            get(get_capture_derivations),
        )
        .route(
            "/api/v1/tasks/{task_id}/rounds",
            get(list_rounds).post(create_round_for_task),
        )
        .route("/api/v1/rounds/{round_id}", get(get_round))
        .route("/api/v1/tasks/{task_id}/visual/compare", get(compare_task))
        .route(
            "/api/v1/tasks/{task_id}/confirm",
            post(confirm_proof_handler),
        )
        .route("/api/v1/tasks/{task_id}/stop", post(stop_task_handler))
        .route(
            "/api/v1/tasks/{task_id}/comments",
            get(list_task_comments).post(create_task_comment),
        )
        .route(
            "/api/v1/captures/{capture_id}/comments",
            get(list_capture_comments).post(create_capture_comment),
        )
        .route(
            "/api/v1/rounds/{round_id}/comments",
            get(list_round_comments).post(create_round_comment),
        )
        .route(
            "/api/v1/runs/{run_id}/comments",
            get(list_run_comments).post(create_run_comment),
        )
        .route(
            "/api/v1/comments/{comment_id}",
            axum::routing::patch(edit_comment_handler).delete(delete_comment_handler),
        )
        .route("/api/v1/me/notifications", get(list_notifications))
        .route(
            "/api/v1/me/notifications/unread-count",
            get(get_unread_notification_count),
        )
        .route(
            "/api/v1/me/notifications/read-all",
            post(mark_all_notifications_read_handler),
        )
        .route(
            "/api/v1/me/notifications/{notification_id}/read",
            post(mark_notification_read_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/needs-attention",
            get(get_needs_attention),
        )
        .layer(DefaultBodyLimit::disable())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

fn require_visual_actor(principal: &Principal) -> ApiResult<Actor<'_>> {
    require_actor(principal)
}

fn require_pat_has_all_scopes(actor: &Actor<'_>, required: &[&str]) -> ApiResult<()> {
    if actor.principal.kind != PrincipalKind::Pat {
        return Ok(());
    }
    for scope in required {
        if !principal_has_scope(actor.principal, scope) {
            return Err(insufficient_scope_error("Token lacks the required scope."));
        }
    }
    Ok(())
}

fn parse_idempotency_key(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(atrium_contracts::HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 || trimmed.chars().any(char::is_control)
    {
        return Err(body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )]));
    }
    Ok(Some(trimmed.to_owned()))
}

fn json_response_replay<T: Serialize>(
    body: &T,
    replayed: bool,
    revision: Option<u64>,
) -> ApiResult<Response> {
    let mut response = json_ok(body, revision)?;
    if replayed {
        response.headers_mut().insert(
            HeaderName::from_static("x-atrium-idempotent-replay"),
            HeaderValue::from_static("true"),
        );
    }
    Ok(response)
}

fn parse_query_flag(
    params: &std::collections::BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<bool>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    match raw {
        "true" => Ok(Some(true)),
        "false" => Ok(Some(false)),
        _ => Err(invalid_query_value(name, "Must be true or false.")),
    }
}

fn parse_query_timestamp(
    params: &std::collections::BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<Timestamp>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    Timestamp::parse(raw)
        .map(Some)
        .map_err(|_| invalid_query_value(name, "Must be an RFC 3339 timestamp."))
}

fn parse_query_capture_kind(raw: &str) -> ApiResult<CaptureKind> {
    match raw {
        "screenshot" => Ok(CaptureKind::Screenshot),
        "video" => Ok(CaptureKind::Video),
        "trace" => Ok(CaptureKind::Trace),
        _ => Err(invalid_query_value("kind", "Unknown capture kind.")),
    }
}

fn parse_query_capture_source(raw: &str) -> ApiResult<CaptureSource> {
    match raw {
        "extension" => Ok(CaptureSource::Extension),
        "desktop" => Ok(CaptureSource::Desktop),
        "agent_proof" => Ok(CaptureSource::AgentProof),
        _ => Err(invalid_query_value("source", "Unknown capture source.")),
    }
}

fn parse_query_round_kind(raw: &str) -> ApiResult<RoundKind> {
    match raw {
        "intake" => Ok(RoundKind::Intake),
        "proof" => Ok(RoundKind::Proof),
        "revision" => Ok(RoundKind::Revision),
        _ => Err(invalid_query_value("kind", "Unknown round kind.")),
    }
}

fn check_upload_rate_limit(state: &AppState, actor: &Actor<'_>) -> ApiResult<()> {
    let caps = &visual_config().caps;
    let policy = crate::auth::RateLimitPolicy::new(
        caps.max_uploads_per_window.max(1),
        Duration::seconds(i64::try_from(caps.upload_window_secs).unwrap_or(3600)),
    );
    let key = format!("visual_upload:account:{}", actor.account_id);
    let now = state.auth().now();
    if let Err(exceeded) = state.auth().rate_limiter().check(&key, policy, now) {
        let retry_after_ms = exceeded.retry_after_ms();
        return Err(
            ApiError::new(ErrorCode::RateLimited, "Upload rate limit exceeded.")
                .with_retry_after_ms(retry_after_ms),
        );
    }
    state
        .auth()
        .rate_limiter()
        .record_failure(&key, policy, now);
    Ok(())
}

async fn load_task_project(state: &AppState, task_id: Uuid) -> ApiResult<Uuid> {
    let service = QueueService::new(state.pool().clone());
    let task = service
        .get_task(task_id)
        .await
        .map_err(crate::api::access::map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    Ok(task.project_id)
}

async fn init_capture_upload(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::CaptureWrite,
        &["capture:write"],
    )
    .await?;
    let body: UploadInitRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let response: UploadInitResponse = visual_config().upload_init_response(body.kind);
    json_ok(&response, None)
}

async fn upload_capture(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::CaptureWrite,
        &["capture:write"],
    )
    .await?;
    check_upload_rate_limit(&state, &actor)?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let write = CaptureWrite::new(&state, &actor, &context, project_id, request.headers())?;
    let config = visual_config();
    let upload = read_capture_multipart(&state, request, config).await?;
    if upload.metadata.task_id.is_some() {
        authorize_project(
            &state,
            &actor,
            project_id,
            Capability::TaskWrite,
            &["task:write"],
        )
        .await?;
    }
    let now = state.auth().now();
    let route = format!("POST /api/v1/projects/{project_id}/captures");
    let outcome = create_capture_upload(&write, None, upload, idempotency_key, &route, now).await?;
    json_response_replay(&outcome.value, outcome.replayed, None)
}

async fn list_captures(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::CaptureRead,
        &["capture:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(
        &params,
        &[
            "limit",
            "cursor",
            "task_id",
            "run_id",
            "round_id",
            "kind",
            "source",
            "created_after",
            "created_before",
        ],
    )?;
    let query = CaptureListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        task_id: parse_query_uuid(&params, "task_id")?.map(TaskId::from_uuid),
        run_id: parse_query_uuid(&params, "run_id")?.map(RunId::from_uuid),
        round_id: parse_query_uuid(&params, "round_id")?.map(RoundId::from_uuid),
        kind: single_query_value(&params, "kind")?
            .map(parse_query_capture_kind)
            .transpose()?,
        source: single_query_value(&params, "source")?
            .map(parse_query_capture_source)
            .transpose()?,
        created_after: parse_query_timestamp(&params, "created_after")?,
        created_before: parse_query_timestamp(&params, "created_before")?,
    };
    query.validate().map_err(query_validation_failed)?;
    let page = service::list_captures(&state, project_id, &query).await?;
    json_ok(&page, None)
}

async fn get_capture(
    State(state): State<AppState>,
    principal: Principal,
    Path(capture_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let capture_id = parse_path_uuid(&capture_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_capture_row(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::CaptureRead,
        &["capture:read", "task:read"],
    )
    .await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let mut view = repo::load_capture_view(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    super::derivation::verify(&state, &mut connection, &mut view.derivation).await?;
    json_ok(&view, None)
}

async fn get_capture_derivations(
    State(state): State<AppState>,
    principal: Principal,
    Path(capture_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let capture_id = parse_path_uuid(&capture_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_capture_row(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::CaptureRead,
        &["capture:read", "task:read"],
    )
    .await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let view = repo::load_capture_view(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let mut summary: DerivationSummaryView = view.derivation;
    super::derivation::verify(&state, &mut connection, &mut summary).await?;
    json_ok(&summary, None)
}

async fn create_task_from_capture_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(capture_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let capture_id = parse_path_uuid(&capture_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_capture_row(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::TaskWrite,
        &["task:write", "capture:write"],
    )
    .await?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let write = CaptureWrite::new(&state, &actor, &context, row.project_id, request.headers())?;
    let body: CreateTaskFromCaptureRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    if body.queue {
        authorize_project(
            &state,
            &actor,
            row.project_id,
            Capability::TaskQueue,
            &["task:queue"],
        )
        .await?;
    }
    let mut required_scopes = vec!["task:write", "capture:write"];
    if body.queue {
        required_scopes.push("task:queue");
    }
    require_pat_has_all_scopes(&actor, &required_scopes)?;
    let now = state.auth().now();
    let route = format!("POST /api/v1/captures/{capture_id}/task");
    let outcome =
        create_task_from_capture(&write, capture_id, &body, idempotency_key, &route, now).await?;
    let response: CreateTaskFromCaptureResponse = outcome.value;
    json_response_replay(&response, outcome.replayed, Some(response.task.revision))
}

async fn attach_capture_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(capture_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let capture_id = parse_path_uuid(&capture_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_capture_row(&mut connection, capture_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::TaskWrite,
        &["task:write", "capture:write"],
    )
    .await?;
    require_pat_has_all_scopes(&actor, &["task:write", "capture:write"])?;
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let write = CaptureWrite::new(&state, &actor, &context, row.project_id, request.headers())?;
    let body: AttachCaptureRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let task_id = body.task_id.as_uuid();
    let task_project = load_task_project(&state, task_id).await?;
    if task_project != row.project_id {
        return Err(ApiError::not_found());
    }
    let create_round = CreateRoundRequest {
        capture_id: CaptureId::from_uuid(capture_id),
        kind: body.kind,
        summary: body.summary,
    };
    let now = state.auth().now();
    let route = format!("POST /api/v1/captures/{capture_id}/attach");
    let outcome =
        attach_capture_to_task(&write, task_id, &create_round, idempotency_key, &route, now)
            .await?;
    json_response_replay(&outcome.value, outcome.replayed, None)
}

async fn create_round_for_task(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let project_id = load_task_project(&state, task_id).await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskWrite,
        &["task:write", "capture:write"],
    )
    .await?;
    require_pat_has_all_scopes(&actor, &["task:write", "capture:write"])?;
    let write = CaptureWrite::new(&state, &actor, &context, project_id, request.headers())?;
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let now = state.auth().now();
    if content_type.starts_with("multipart/form-data") {
        check_upload_rate_limit(&state, &actor)?;
        let idempotency_key = parse_idempotency_key(request.headers())?;
        let config = visual_config();
        let upload = read_capture_multipart(&state, request, config).await?;
        if let Some(meta_task) = upload.metadata.task_id
            && meta_task.as_uuid() != task_id
        {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/task_id",
                "conflict",
                "Metadata task_id must match the route task.",
            )]));
        }
        let route = format!("POST /api/v1/tasks/{task_id}/rounds");
        let outcome =
            create_capture_upload(&write, Some(task_id), upload, idempotency_key, &route, now)
                .await?;
        return json_response_replay(&outcome.value, outcome.replayed, None);
    }
    let idempotency_key = parse_idempotency_key(request.headers())?;
    let body: CreateRoundRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let route = format!("POST /api/v1/tasks/{task_id}/rounds");
    let outcome =
        attach_capture_to_task(&write, task_id, &body, idempotency_key, &route, now).await?;
    json_response_replay(&outcome.value, outcome.replayed, None)
}

async fn list_rounds(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let project_id = load_task_project(&state, task_id).await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        &["capture:read", "task:read", "run:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor", "kind"])?;
    let query = RoundListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        kind: single_query_value(&params, "kind")?
            .map(parse_query_round_kind)
            .transpose()?,
    };
    query.validate().map_err(query_validation_failed)?;
    let page = service::list_rounds_for_task(&state, task_id, &query).await?;
    json_ok(&page, None)
}

async fn get_round(
    State(state): State<AppState>,
    principal: Principal,
    Path(round_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let round_id = parse_path_uuid(&round_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_round_row(&mut connection, round_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::CaptureRead,
        &["capture:read", "task:read", "run:read"],
    )
    .await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let mut view = repo::load_round_view(&mut connection, round_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    super::derivation::verify(&state, &mut connection, &mut view.derivation).await?;
    json_ok(&view, None)
}

async fn compare_task(
    State(state): State<AppState>,
    principal: Principal,
    Path(task_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let project_id = load_task_project(&state, task_id).await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::RunRead,
        &["task:read", "run:read", "capture:read"],
    )
    .await?;
    let summary = service::load_proof_compare_summary(&state, task_id).await?;
    json_ok(&summary, None)
}

async fn confirm_proof_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let project_id = load_task_project(&state, task_id).await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::RunAction,
        service::CONFIRM_SCOPES,
    )
    .await?;
    let write = CaptureWrite::new(&state, &actor, &context, project_id, request.headers())?;
    let body: ConfirmProofRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let response: ConfirmProofResponse = confirm_proof(&write, task_id, &body).await?;
    json_ok(&response, None)
}

async fn stop_task_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let project_id = load_task_project(&state, task_id).await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::RunAction,
        &["task:queue", "task:write", "run:cancel", "run:write"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: StopTaskRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let response = service::stop_task(
        &state,
        &actor,
        &context,
        task_id,
        &body,
        if_match,
        &credential,
    )
    .await?;
    let revision = response.task.revision;
    json_ok(&response, Some(revision))
}

async fn list_comments_impl(
    state: &AppState,
    principal: &Principal,
    path_id: &str,
    target_kind: CommentTargetKind,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(principal)?;
    let target_id = parse_path_uuid(path_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let target = service::resolve_comment_target(&mut connection, target_kind, target_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        state,
        &actor,
        target.project_id,
        Capability::TaskRead,
        &["task:read", "capture:read", "run:read", "project:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor"])?;
    let query = CommentListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
    };
    query.validate().map_err(query_validation_failed)?;
    let page =
        service::list_comments_page(state, target.project_id, target_kind, target_id, &query)
            .await?;
    json_ok(&page, None)
}

async fn create_comment_impl(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    path_id: &str,
    target_kind: CommentTargetKind,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(principal)?;
    let target_id = parse_path_uuid(path_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let target = service::resolve_comment_target(&mut connection, target_kind, target_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        state,
        &actor,
        target.project_id,
        Capability::CommentWrite,
        &["task:write", "capture:write"],
    )
    .await?;
    let write = CaptureWrite::new(state, &actor, context, target.project_id, request.headers())?;
    let body: CreateCommentRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let now = state.auth().now();
    let view = create_comment(&write, target_kind, target_id, &target, &body, now).await?;
    let revision = view.revision;
    json_ok(&view, Some(revision))
}

async fn list_task_comments(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    list_comments_impl(&state, &principal, &id, CommentTargetKind::Task, request).await
}

async fn create_task_comment(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    create_comment_impl(
        &state,
        &principal,
        &context,
        &id,
        CommentTargetKind::Task,
        request,
    )
    .await
}

async fn list_capture_comments(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    list_comments_impl(&state, &principal, &id, CommentTargetKind::Capture, request).await
}

async fn create_capture_comment(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    create_comment_impl(
        &state,
        &principal,
        &context,
        &id,
        CommentTargetKind::Capture,
        request,
    )
    .await
}

async fn list_round_comments(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    list_comments_impl(&state, &principal, &id, CommentTargetKind::Round, request).await
}

async fn create_round_comment(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    create_comment_impl(
        &state,
        &principal,
        &context,
        &id,
        CommentTargetKind::Round,
        request,
    )
    .await
}

async fn list_run_comments(
    State(state): State<AppState>,
    principal: Principal,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    list_comments_impl(&state, &principal, &id, CommentTargetKind::Run, request).await
}

async fn create_run_comment(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    create_comment_impl(
        &state,
        &principal,
        &context,
        &id,
        CommentTargetKind::Run,
        request,
    )
    .await
}

async fn edit_comment_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(comment_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let comment_id = parse_path_uuid(&comment_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_comment_row(&mut connection, comment_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::CommentWrite,
        &["task:write", "capture:write"],
    )
    .await?;
    if row.author_account_id != Some(actor.account_id) {
        return Err(crate::api::http::forbidden_error());
    }
    let write = CaptureWrite::new(&state, &actor, &context, row.project_id, request.headers())?;
    let body: UpdateCommentRequest = read_json_body(request).await?;
    body.validate().map_err(body_validation_failed)?;
    let now = state.auth().now();
    let view = edit_comment(&write, comment_id, &body, now).await?;
    let revision = view.revision;
    json_ok(&view, Some(revision))
}

async fn delete_comment_handler(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(comment_id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let comment_id = parse_path_uuid(&comment_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|e| database_error(&e))?;
    let row = repo::load_comment_row(&mut connection, comment_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    drop(connection);
    authorize_project(
        &state,
        &actor,
        row.project_id,
        Capability::CommentWrite,
        &["task:write", "capture:write"],
    )
    .await?;
    if row.author_account_id != Some(actor.account_id)
        && !is_project_manager(&state, &actor, row.project_id).await?
    {
        return Err(crate::api::http::forbidden_error());
    }
    let now = state.auth().now();
    let write = CaptureWrite::new(&state, &actor, &context, row.project_id, &headers)?;
    let view = delete_comment(&write, comment_id, now).await?;
    let revision = view.revision;
    json_ok(&view, Some(revision))
}

async fn list_notifications(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor", "unread_only"])?;
    let query = NotificationListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        unread_only: parse_query_flag(&params, "unread_only")?,
    };
    query.validate().map_err(query_validation_failed)?;
    let page = service::list_notifications_page(&state, &actor, &query).await?;
    json_ok(&page, None)
}

async fn get_unread_notification_count(
    State(state): State<AppState>,
    principal: Principal,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let unread_count = service::notification_unread_count(&state, &actor).await?;
    json_ok(&NotificationUnreadCountView { unread_count }, None)
}

async fn mark_notification_read_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(notification_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let notification_id = parse_path_uuid(&notification_id)?;
    let now = state.auth().now();
    let notification =
        service::mark_notification_read(&state, &actor, &credential, notification_id, now)
            .await?
            .ok_or_else(ApiError::not_found)?;
    json_ok(&NotificationReadResponse { notification }, None)
}

async fn mark_all_notifications_read_handler(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: NotificationMarkAllReadRequest = read_json_body_or_default(request).await?;
    let now = state.auth().now();
    let marked_count =
        service::mark_all_notifications_read(&state, &actor, &credential, body.up_to, now).await?;
    json_ok(&NotificationMarkAllReadResponse { marked_count }, None)
}

async fn get_needs_attention(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_visual_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        &["task:read", "project:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &[])?;
    let now = state.auth().now();
    let view = load_needs_attention(&state, project_id, now).await?;
    json_ok(&view, None)
}
