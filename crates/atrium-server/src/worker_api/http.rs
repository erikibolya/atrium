//! Shared HTTP helpers for the `/api/v1/worker/*` protocol handlers.
//!
//! Every error uses the shared REST envelope; validation errors are deterministic and never echo
//! request secrets. Worker requests are strict JSON with bounded bodies and a checked
//! `X-Atrium-Protocol` header/version.

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::common::HEADER_ATRIUM_PROTOCOL;
use atrium_contracts::ids::WorkerId;
use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};
use atrium_contracts::worker::WORKER_PROTOCOL_VERSION;
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::audit::redact_log_message;
use crate::auth::Principal;
use crate::error::{ApiError, ApiResult, ErrorCode};

/// An existing lease authenticates the assignment. An agent token can be
/// narrowed later, including while its worker is submitting evidence.
pub(crate) async fn check_command_teams(
    pool: &sqlx::PgPool,
    principal: &Principal,
    command: uuid::Uuid,
) -> ApiResult<()> {
    let Some(teams) = principal.allowed_team_ids() else {
        return Ok(());
    };
    let mut conn = pool
        .acquire()
        .await
        .map_err(|error| internal_error("worker team lookup failed", &error))?;
    let allowed = crate::tokens::grant::command_in_teams(&mut conn, command, &teams, false)
        .await
        .map_err(|error| internal_error("worker command team lookup failed", &error))?;
    if !allowed {
        return Err(ApiError::not_found());
    }
    Ok(())
}

/// Maximum JSON body for small worker control calls (256 KiB).
pub const MAX_WORKER_CONTROL_BODY_BYTES: usize = 256 * 1024;
/// Maximum JSON body for event batches and result submissions (2 MiB).
pub const MAX_WORKER_LARGE_BODY_BYTES: usize = 2 * 1024 * 1024;

fn is_json_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
}

pub(crate) fn unsupported_media_type_error() -> ApiError {
    ApiError::new(
        ErrorCode::UnsupportedMediaType,
        "Content-Type must be application/json.",
    )
}

pub(crate) fn payload_too_large_error(max_bytes: usize) -> ApiError {
    ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
        .with_details(json!({ "max_bytes": max_bytes as u64 }))
}

pub(crate) fn malformed_body_error() -> ApiError {
    let issue = ValidationIssue::body(
        "",
        "invalid_body",
        "Request body does not match the expected schema.",
    );
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

pub(crate) fn validation_failed_error(mut issues: Vec<ValidationIssue>) -> ApiError {
    sort_issues(&mut issues);
    ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.")
        .with_details(json!({ "issues": issues }))
}

pub(crate) fn validate_contract<T: Validate>(value: &T) -> ApiResult<()> {
    value.validate().map_err(validation_failed_error)
}

pub(crate) fn protocol_unsupported_error() -> ApiError {
    ApiError::new(
        ErrorCode::ProtocolUnsupported,
        "Unsupported worker protocol version.",
    )
    .with_details(json!({ "supported_protocol_version": WORKER_PROTOCOL_VERSION }))
}

pub(crate) fn insufficient_scope_error(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::InsufficientScope, message)
}

pub(crate) fn forbidden_error(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::Forbidden, message)
}

pub(crate) fn lease_lost_error() -> ApiError {
    ApiError::new(ErrorCode::LeaseLost, "Lease is no longer active.")
}

/// Only a rolled-back delivery with a transient PostgreSQL lock conflict
/// invites replay. A stale lease, changed grant or uncertain commit does not.
pub(crate) fn delivery_error(error: crate::queue::QueueError) -> ApiError {
    delivery_error_after(error, 250)
}

pub(crate) fn delivery_error_after(error: crate::queue::QueueError, delay_ms: u64) -> ApiError {
    match error {
        crate::queue::QueueError::Database(ref db) if crate::queue::error::lock_unavailable(db) => {
            ApiError::new(ErrorCode::Conflict, "Worker delivery is temporarily busy.")
                .with_retryable(true)
                .with_retry_after_ms(delay_ms)
        }
        other => other.into(),
    }
}

pub(crate) fn internal_error(context: &'static str, error: &dyn std::fmt::Display) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "{context}"
    );
    ApiError::internal_error()
}

/// Rejects a present `X-Atrium-Protocol` header that is not the supported major version.
pub(crate) fn require_protocol_header(headers: &HeaderMap) -> ApiResult<()> {
    let Some(value) = headers.get(HEADER_ATRIUM_PROTOCOL) else {
        return Ok(());
    };
    let text = value
        .to_str()
        .map_err(|_| protocol_unsupported_error())?
        .trim();
    let parsed = text
        .parse::<u32>()
        .map_err(|_| protocol_unsupported_error())?;
    if parsed != WORKER_PROTOCOL_VERSION {
        return Err(protocol_unsupported_error());
    }
    Ok(())
}

/// Strict JSON body reader (`application/json`, bounded, strict schema).
pub(crate) async fn read_json_body<T: DeserializeOwned>(
    request: Request,
    max_bytes: usize,
) -> ApiResult<T> {
    if !is_json_content_type(request.headers()) {
        return Err(unsupported_media_type_error());
    }
    let bytes = to_bytes(request.into_body(), max_bytes)
        .await
        .map_err(|_| payload_too_large_error(max_bytes))?;
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

/// Requires an agent-token principal and returns its agent token id.
pub(crate) fn require_agent_principal(
    principal: &Principal,
) -> ApiResult<atrium_contracts::ids::AgentTokenId> {
    if principal.kind != PrincipalKind::AgentToken {
        return Err(insufficient_scope_error(
            "Worker routes require an agent token.",
        ));
    }
    principal
        .agent_token_id
        .ok_or_else(|| insufficient_scope_error("Agent token identity is required."))
}

/// Requires the agent token to be bound to a worker registration and returns the worker id.
///
/// Unbound tokens are treated as "worker not registered" (`404 not_found`), matching the
/// resource-oriented error policy for an unknown worker.
pub(crate) fn require_bound_worker(principal: &Principal) -> ApiResult<WorkerId> {
    let _ = require_agent_principal(principal)?;
    principal.worker_id.ok_or_else(ApiError::not_found)
}

pub(crate) fn worker_credential(
    state: &crate::AppState,
    principal: &Principal,
    headers: &HeaderMap,
) -> ApiResult<crate::tokens::grant::Credential> {
    Ok(crate::tokens::grant::Credential::new(
        require_bound_worker(principal)?.as_uuid(),
        require_agent_principal(principal)?.as_uuid(),
        crate::auth::bearer_digest(headers)?,
        principal.allowed_team_ids().unwrap_or_default(),
        state.auth().clock().clone(),
    ))
}

/// Called with the worker locked, immediately before committing a change to
/// its registration or capacity. No project is selected for these requests.
pub(crate) async fn check_control_scope(
    conn: &mut sqlx::PgConnection,
    credential: &crate::tokens::grant::Credential,
    required: &str,
) -> ApiResult<()> {
    let scopes = credential
        .control_scopes(conn)
        .await?
        .ok_or_else(crate::auth::invalid_token_error)?;
    if !crate::tokens::scopes_satisfy(&scopes, required) {
        return Err(insufficient_scope_error(
            "Worker control scope is required.",
        ));
    }
    Ok(())
}

/// Ensures a request body's `worker_id` matches the worker bound to the agent token.
pub(crate) fn ensure_bound_worker(bound: WorkerId, requested: WorkerId) -> ApiResult<()> {
    if bound.as_uuid() != requested.as_uuid() {
        return Err(forbidden_error(
            "Worker identity does not match the bound agent token.",
        ));
    }
    Ok(())
}

/// Serializes a JSON response with `Cache-Control: no-store`.
pub(crate) fn json_response<T: Serialize>(status: StatusCode, body: &T) -> Response {
    let mut response = (status, axum::Json(body)).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

/// Serializes a JSON 200 response and optionally marks an idempotent replay.
pub(crate) fn json_ok_response<T: Serialize>(body: &T, idempotent_replay: bool) -> Response {
    let mut response = json_response(StatusCode::OK, body);
    if idempotent_replay {
        response.headers_mut().insert(
            header::HeaderName::from_static("x-atrium-idempotent-replay"),
            header::HeaderValue::from_static("true"),
        );
    }
    response
}
