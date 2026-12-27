//! Persisted-event SSE stream (`GET /api/v1/events`, `GET /api/v1/me/events` and the project alias
//! `GET /api/v1/projects/{project_id}/events`).
//!
//! Authentication accepts session cookies or PATs with `events:read`; agent tokens are rejected by
//! the shared token policy middleware and again here. Project visibility/membership and PAT
//! allowlists are enforced before reading any event; unfiltered/account streams are restricted to
//! the principal's visible non-deleted projects plus only the caller's own `account:<id>` stream
//! (never other accounts' account events, including for global admins); project-scoped streams
//! deliver only that project's events. Replay uses `Last-Event-ID` (or the documented
//! `?last_event_id=`/`?after_seq=` fallback) with `seq > last` ordering, then live tailing with no
//! duplicates or gaps. Each frame is `id: <seq>\nevent: <type>\ndata: <envelope JSON>\n\n` with
//! `retry: 3000` on connect and `: keepalive` comments. Check credentials and project visibility
//! after fetching each batch and periodically while idle. Changed access closes the stream.

mod stream;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use atrium_contracts::auth::PrincipalKind as WirePrincipalKind;
use atrium_contracts::events::{
    RawEventEnvelope, StreamId, format_sse_event, format_sse_keepalive, format_sse_retry,
    parse_sse_frames,
};
use atrium_contracts::ids::AccountId;
use atrium_contracts::validation::{ValidationIssue, ValidationLocation, sort_issues};
use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{authorize_project, map_queue_error, require_actor};
use crate::api::http::{
    insufficient_scope_error, parse_path_uuid, parse_query_pairs, parse_query_uuid,
    reject_unknown_query, single_query_value,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::events_api::stream::{
    EventScope, SSE_CHANNEL_CAPACITY, accessible_project_ids, envelope_from_record, fetch_events,
    fetch_head, stream_access_still_valid,
};
use crate::queue::QueueService;
use crate::tokens::principal_has_any_scope;

/// Environment variable overriding the SSE keepalive interval in milliseconds.
pub const SSE_KEEPALIVE_MS_ENV: &str = "ATRIUM_SSE_KEEPALIVE_MS";
/// Environment variable overriding the SSE database poll interval in milliseconds.
pub const SSE_POLL_MS_ENV: &str = "ATRIUM_SSE_POLL_MS";
/// Environment variable overriding the SSE auth/membership re-check interval in milliseconds.
pub const SSE_AUTH_RECHECK_MS_ENV: &str = "ATRIUM_SSE_AUTH_RECHECK_MS";

/// Default SSE keepalive interval (15 seconds per `docs/CONTRACTS.md` §4.2).
pub const DEFAULT_SSE_KEEPALIVE: Duration = Duration::from_secs(15);
/// Default SSE database tail poll interval.
pub const DEFAULT_SSE_POLL: Duration = Duration::from_millis(200);
/// Default interval between session/PAT/membership re-checks while streaming.
pub const DEFAULT_SSE_AUTH_RECHECK: Duration = Duration::from_secs(2);

/// SSE timing/batch configuration (tests inject short timings).
#[derive(Debug, Clone, Copy)]
pub struct SseConfig {
    /// Interval between `: keepalive` comment frames.
    pub keepalive: Duration,
    /// Interval between persisted-event tail polls.
    pub poll_interval: Duration,
    /// Interval between auth/membership re-checks.
    pub auth_recheck_interval: Duration,
    /// Maximum events fetched per replay/tail batch.
    pub batch_size: u32,
}

impl Default for SseConfig {
    fn default() -> Self {
        Self {
            keepalive: DEFAULT_SSE_KEEPALIVE,
            poll_interval: DEFAULT_SSE_POLL,
            auth_recheck_interval: DEFAULT_SSE_AUTH_RECHECK,
            batch_size: 200,
        }
    }
}

impl SseConfig {
    /// Loads SSE timing overrides from environment variables, falling back to safe defaults.
    #[must_use]
    pub fn from_env() -> Self {
        let default = Self::default();
        Self {
            keepalive: env_duration(SSE_KEEPALIVE_MS_ENV).unwrap_or(default.keepalive),
            poll_interval: env_duration(SSE_POLL_MS_ENV).unwrap_or(default.poll_interval),
            auth_recheck_interval: env_duration(SSE_AUTH_RECHECK_MS_ENV)
                .unwrap_or(default.auth_recheck_interval),
            batch_size: default.batch_size,
        }
    }
}

fn env_duration(name: &str) -> Option<Duration> {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .map(Duration::from_millis)
}

/// Returns the SSE router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/events", get(stream_events))
        .route("/api/v1/me/events", get(stream_events))
        .route(
            "/api/v1/projects/{project_id}/events",
            get(stream_project_events),
        )
        .layer(axum::middleware::from_fn(sse_request_context_middleware))
}

async fn stream_events(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    stream_events_inner(&state, &principal, &context, request, None).await
}

async fn stream_project_events(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let project_id = parse_path_uuid(&project_id)?;
    stream_events_inner(&state, &principal, &context, request, Some(project_id)).await
}

fn malformed_with_issue(location: ValidationLocation, path: &str, message: &str) -> ApiError {
    let mut issues = vec![ValidationIssue::new(
        location,
        path,
        "invalid_format",
        message,
    )];
    sort_issues(&mut issues);
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": issues }))
}

fn parse_sequence(raw: &str, location: ValidationLocation, path: &str) -> ApiResult<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(malformed_with_issue(
            location,
            path,
            "Cursor must be a non-negative integer sequence.",
        ));
    }
    trimmed.parse::<u64>().map_err(|_| {
        malformed_with_issue(
            location,
            path,
            "Cursor must be a non-negative integer sequence.",
        )
    })
}

struct ParsedStreamRequest {
    project_id: Option<Uuid>,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    event_type: Option<String>,
    cursor: Option<u64>,
}

fn parse_event_stream_request(
    request: &Request,
    path_project: Option<Uuid>,
) -> ApiResult<ParsedStreamRequest> {
    let params: BTreeMap<String, Vec<String>> = parse_query_pairs(request.uri());
    reject_unknown_query(
        &params,
        &[
            "project_id",
            "task_id",
            "run_id",
            "last_event_id",
            "after_seq",
            "event_type",
        ],
    )?;
    let query_project = parse_query_uuid(&params, "project_id")?;
    let project_id = match (path_project, query_project) {
        (Some(path), Some(query)) if path != query => {
            return Err(malformed_with_issue(
                ValidationLocation::Query,
                "/project_id",
                "project_id must match the path project.",
            ));
        }
        (Some(path), _) => Some(path),
        (None, query) => query,
    };
    let task_id = parse_query_uuid(&params, "task_id")?;
    let run_id = parse_query_uuid(&params, "run_id")?;
    let event_type = single_query_value(&params, "event_type")?.map(str::to_owned);
    if let Some(raw) = event_type.as_deref()
        && atrium_contracts::events::EventType::parse(raw).is_err()
    {
        return Err(malformed_with_issue(
            ValidationLocation::Query,
            "/event_type",
            "Event type must be lowercase dotted identifier text.",
        ));
    }
    let mut query_cursor: Option<u64> = None;
    if let Some(raw) = single_query_value(&params, "last_event_id")? {
        query_cursor = Some(parse_sequence(
            raw,
            ValidationLocation::Query,
            "/last_event_id",
        )?);
    }
    if let Some(raw) = single_query_value(&params, "after_seq")? {
        let after = parse_sequence(raw, ValidationLocation::Query, "/after_seq")?;
        if query_cursor.is_none() {
            query_cursor = Some(after);
        }
    }
    let header_cursor = match request
        .headers()
        .get(atrium_contracts::HEADER_LAST_EVENT_ID)
    {
        None => None,
        Some(value) => {
            let text = value.to_str().map_err(|_| {
                malformed_with_issue(
                    ValidationLocation::Header,
                    "/Last-Event-ID",
                    "Last-Event-ID must be a non-negative integer sequence.",
                )
            })?;
            Some(parse_sequence(
                text,
                ValidationLocation::Header,
                "/Last-Event-ID",
            )?)
        }
    };
    Ok(ParsedStreamRequest {
        project_id,
        task_id,
        run_id,
        event_type,
        cursor: header_cursor.or(query_cursor),
    })
}

async fn resolve_scope(
    state: &AppState,
    principal: &Principal,
    digest: &str,
    project_id: Option<Uuid>,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    event_type: Option<String>,
) -> ApiResult<EventScope> {
    let actor = require_actor(principal)?;
    let mut resolved_project = project_id;
    let mut authorized_project: Option<Uuid> = None;
    let service = QueueService::new(state.pool().clone());
    if let Some(task_id) = task_id {
        let task = service
            .get_task(task_id)
            .await
            .map_err(map_queue_error)?
            .ok_or_else(ApiError::not_found)?;
        if resolved_project.is_some_and(|explicit| explicit != task.project_id) {
            return Err(ApiError::not_found());
        }
        authorize_project(
            state,
            &actor,
            task.project_id,
            Capability::ProjectEventsRead,
            &["events:read"],
        )
        .await?;
        authorized_project = Some(task.project_id);
        resolved_project = Some(task.project_id);
    }
    if let Some(run_id) = run_id {
        let run = service
            .get_run(run_id)
            .await
            .map_err(map_queue_error)?
            .ok_or_else(ApiError::not_found)?;
        if let Some(task_id) = task_id
            && run.task_id != task_id
        {
            return Err(ApiError::not_found());
        }
        let task = service
            .get_task(run.task_id)
            .await
            .map_err(map_queue_error)?
            .ok_or_else(ApiError::not_found)?;
        if resolved_project.is_some_and(|explicit| explicit != task.project_id) {
            return Err(ApiError::not_found());
        }
        if authorized_project != Some(task.project_id) {
            authorize_project(
                state,
                &actor,
                task.project_id,
                Capability::ProjectEventsRead,
                &["events:read"],
            )
            .await?;
        }
        authorized_project = Some(task.project_id);
        resolved_project = Some(task.project_id);
    }
    if let Some(project_id) = resolved_project
        && authorized_project != Some(project_id)
    {
        authorize_project(
            state,
            &actor,
            project_id,
            Capability::ProjectEventsRead,
            &["events:read"],
        )
        .await?;
    }
    if resolved_project.is_none()
        && principal.kind == WirePrincipalKind::Pat
        && !principal_has_any_scope(principal, &["events:read"])
    {
        return Err(insufficient_scope_error("Token lacks the required scope."));
    }
    let visible_project_ids =
        accessible_project_ids(state, principal, digest, resolved_project).await?;
    let account_stream_id = if resolved_project.is_some() {
        None
    } else {
        Some(format!("account:{}", actor.account_id))
    };
    Ok(EventScope {
        project_id: resolved_project,
        task_id,
        run_id,
        event_type,
        visible_project_ids,
        account_stream_id,
    })
}

#[allow(clippy::too_many_lines)]
async fn stream_events_inner(
    state: &AppState,
    principal: &Principal,
    _context: &RequestContext,
    request: Request,
    path_project: Option<Uuid>,
) -> ApiResult<Response> {
    let parsed = parse_event_stream_request(&request, path_project)?;
    let digest = principal.credential_digest(request.headers())?;
    drop(request);
    let scope = resolve_scope(
        state,
        principal,
        &digest,
        parsed.project_id,
        parsed.task_id,
        parsed.run_id,
        parsed.event_type,
    )
    .await?;
    let head = fetch_head(state, &scope).await?;
    if !stream_access_still_valid(state, principal, &digest, &scope).await {
        return Err(ApiError::not_found());
    }
    let start_cursor = parsed.cursor.unwrap_or_else(|| head.unwrap_or(0));
    let account_id = principal
        .account_id()
        .ok_or_else(|| insufficient_scope_error("Account-backed authentication is required."))?;
    let fallback_stream_id = StreamId::account(AccountId::from_uuid(account_id));
    let config = *state.sse_config();
    let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(SSE_CHANNEL_CAPACITY);
    let task_state = state.clone();
    let task_principal = principal.clone();
    let task_scope = scope;
    tokio::spawn(async move {
        if tx.send(Ok(Bytes::from(format_sse_retry()))).await.is_err() {
            return;
        }
        let mut cursor = start_cursor;
        let mut last_keepalive = Instant::now();
        let mut last_auth = Instant::now();
        let batch = config.batch_size.max(1);
        loop {
            match fetch_events(&task_state, &task_scope, cursor, batch).await {
                Ok(events) => {
                    let fetched = events.len();
                    for (index, record) in events.into_iter().enumerate() {
                        if record.seq <= cursor {
                            continue;
                        }
                        let envelope = match envelope_from_record(&record, fallback_stream_id) {
                            Ok(envelope) => envelope,
                            Err(error) => {
                                tracing::error!(
                                    error = %crate::audit::redact_log_message(&error.to_string()),
                                    "failed to build SSE event envelope"
                                );
                                return;
                            }
                        };
                        let Ok(frame) = format_sse_event(&envelope) else {
                            return;
                        };
                        // Validate after any backpressure wait. Even full replay
                        // batches and unfiltered subscriptions must pass this gate.
                        let blocked = tx.capacity() == 0;
                        let Ok(slot) = tx.reserve().await else {
                            return;
                        };
                        if index == 0
                            || blocked
                            || last_auth.elapsed() >= config.auth_recheck_interval
                        {
                            if !stream_access_still_valid(
                                &task_state,
                                &task_principal,
                                &digest,
                                &task_scope,
                            )
                            .await
                            {
                                return;
                            }
                            last_auth = Instant::now();
                        }
                        slot.send(Ok(Bytes::from(frame)));
                        cursor = record.seq;
                    }
                    if fetched >= usize::try_from(batch).unwrap_or(usize::MAX) {
                        continue;
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        error = %crate::audit::redact_log_message(&error.to_string()),
                        "SSE event fetch failed"
                    );
                }
            }
            if last_auth.elapsed() >= config.auth_recheck_interval {
                if !stream_access_still_valid(&task_state, &task_principal, &digest, &task_scope)
                    .await
                {
                    return;
                }
                last_auth = Instant::now();
            }
            if last_keepalive.elapsed() >= config.keepalive {
                if tx
                    .send(Ok(Bytes::from(format_sse_keepalive())))
                    .await
                    .is_err()
                {
                    return;
                }
                last_keepalive = Instant::now();
            }
            let until_keepalive = config.keepalive.saturating_sub(last_keepalive.elapsed());
            let wait = config
                .poll_interval
                .min(until_keepalive)
                .min(
                    config
                        .auth_recheck_interval
                        .saturating_sub(last_auth.elapsed()),
                )
                .max(Duration::from_millis(5));
            tokio::select! {
                () = tx.closed() => return,
                () = tokio::time::sleep(wait) => {}
            }
        }
    });
    let stream = ReceiverStream::new(rx);
    let mut response = Response::new(Body::from_stream(stream));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/event-stream; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    headers.insert(
        header::HeaderName::from_static("x-atrium-stream-seq"),
        HeaderValue::from_str(&head.unwrap_or(0).to_string())
            .map_err(|_| ApiError::internal_error())?,
    );
    Ok(response)
}

async fn sse_request_context_middleware(mut request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    let context = RequestContext::from_parts(&parts);
    let request_id_string = context.request_id.to_string();
    parts.extensions.insert(context);
    request = Request::from_parts(parts, body);
    let mut response = next.run(request).await;
    let is_error = response.status().is_client_error() || response.status().is_server_error();
    if is_error {
        let is_json = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("application/json"));
        if is_json {
            response = patch_error_request_id(response, &request_id_string).await;
        }
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    if let Ok(value) = HeaderValue::from_str(&request_id_string) {
        response
            .headers_mut()
            .insert(header::HeaderName::from_static("x-request-id"), value);
    }
    response
}

async fn patch_error_request_id(response: Response, request_id: &str) -> Response {
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, 1024 * 1024).await else {
        return ApiError::internal_error().into_response();
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if let Some(error) = value.get_mut("error").and_then(Value::as_object_mut) {
        error.insert(
            "request_id".to_owned(),
            Value::String(request_id.to_owned()),
        );
    }
    let Ok(new_bytes) = serde_json::to_vec(&value) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    parts.headers.remove(header::CONTENT_LENGTH);
    if let Ok(length) = HeaderValue::from_str(&new_bytes.len().to_string()) {
        parts.headers.insert(header::CONTENT_LENGTH, length);
    }
    Response::from_parts(parts, Body::from(new_bytes))
}

/// Re-exported pure framing helpers used by tests/CLI clients without duplicating SSE code.
#[must_use]
pub fn parse_sse_stream_text(input: &str) -> Vec<atrium_contracts::events::SseFrame> {
    parse_sse_frames(input)
}

/// Builds an SSE frame for an envelope (pure convenience re-export).
///
/// # Errors
///
/// Returns a serialization error when the envelope cannot be serialized.
pub fn frame_for_envelope(envelope: &RawEventEnvelope) -> Result<String, serde_json::Error> {
    format_sse_event(envelope)
}
