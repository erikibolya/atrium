//! Shared HTTP helpers for P1-05 token management handlers.

use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};
use axum::body::to_bytes;
use axum::extract::{Query, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditRecord, redact_log_message};
use crate::auth::RequestContext;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::repository::TokenStoreError;

/// Maximum JSON request body accepted by token endpoints (64 KiB).
pub const MAX_TOKEN_JSON_BODY_BYTES: usize = 64 * 1024;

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

fn unsupported_media_type_error() -> ApiError {
    ApiError::new(
        ErrorCode::UnsupportedMediaType,
        "Content-Type must be application/json.",
    )
}

fn payload_too_large_error() -> ApiError {
    ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
        .with_details(json!({ "max_bytes": MAX_TOKEN_JSON_BODY_BYTES }))
}

fn malformed_body_error() -> ApiError {
    let issue = ValidationIssue::body(
        "",
        "invalid_body",
        "Request body does not match the expected schema.",
    );
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

/// Builds a sorted `422 validation_failed` error with deterministic issues.
pub(crate) fn validation_failed(mut issues: Vec<ValidationIssue>) -> ApiError {
    sort_issues(&mut issues);
    ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.")
        .with_details(json!({ "issues": issues }))
}

/// Validates a request DTO using shared contract validation.
pub(crate) fn validate_contract<T: Validate>(value: &T) -> ApiResult<()> {
    value.validate().map_err(validation_failed)
}

/// Strict JSON body reader (non-empty body, `application/json`, bounded, strict schema).
pub(crate) async fn read_json_body<T: DeserializeOwned>(request: Request) -> ApiResult<T> {
    if !is_json_content_type(request.headers()) {
        return Err(unsupported_media_type_error());
    }
    let bytes = to_bytes(request.into_body(), MAX_TOKEN_JSON_BODY_BYTES)
        .await
        .map_err(|_| payload_too_large_error())?;
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

/// Strict JSON body reader treating an empty body as `T::default()` (rotate endpoints).
pub(crate) async fn read_json_body_or_default<T: DeserializeOwned + Default>(
    request: Request,
) -> ApiResult<T> {
    let is_json = is_json_content_type(request.headers());
    let bytes = to_bytes(request.into_body(), MAX_TOKEN_JSON_BODY_BYTES)
        .await
        .map_err(|_| payload_too_large_error())?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    if !is_json {
        return Err(unsupported_media_type_error());
    }
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

/// Parses strict query parameters; unknown or malformed query values return `400`.
pub(crate) fn parse_query<T: DeserializeOwned>(request: &Request) -> ApiResult<T> {
    Query::<T>::try_from_uri(request.uri())
        .map(|query| query.0)
        .map_err(|_| ApiError::malformed_request())
}

/// Parses a canonical lowercase UUID path parameter; malformed ids are treated as not found.
pub(crate) fn parse_path_uuid(value: &str) -> ApiResult<Uuid> {
    if value.len() != 36 || value != value.to_ascii_lowercase() {
        return Err(ApiError::not_found());
    }
    Uuid::parse_str(value).map_err(|_| ApiError::not_found())
}

/// Builds a fixed `403 forbidden` error.
pub(crate) fn forbidden(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::Forbidden, message)
}

/// Builds a fixed `403 insufficient_scope` error.
pub(crate) fn insufficient_scope(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::InsufficientScope, message)
}

/// Builds a fixed `409 conflict` error.
pub(crate) fn conflict(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message)
}

/// Attaches request correlation metadata to an audit record.
pub(crate) fn audit_with_context(mut record: AuditRecord, context: &RequestContext) -> AuditRecord {
    record = record.with_request_id(context.request_id);
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    record
}

/// Maps an internal error to a fixed `500 internal_error`, logging only redacted text.
pub(crate) fn internal_error(context: &'static str, error: &dyn std::fmt::Display) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "{context}"
    );
    ApiError::internal_error()
}

/// Maps a token store error to a redacted internal error.
pub(crate) fn map_store_error(error: &TokenStoreError) -> ApiError {
    match error {
        TokenStoreError::Database(_) => internal_error("token database operation failed", error),
        TokenStoreError::CorruptRow => internal_error("stored token data is malformed", error),
    }
}

/// Maps a PostgreSQL error to a redacted internal error.
pub(crate) fn map_sqlx_error(error: &sqlx::Error) -> ApiError {
    internal_error("token database operation failed", error)
}

/// Maps a CSPRNG token generation failure to a redacted internal error.
pub(crate) fn map_token_generation_error(error: &crate::auth::TokenError) -> ApiError {
    internal_error("secure token generation failed", error)
}

/// Serializes a JSON response with the contract status and `Cache-Control: no-store`.
pub(crate) fn json_response<T: Serialize>(status: StatusCode, body: &T) -> Response {
    let mut response = (status, axum::Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Keyset position for token list pagination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CursorPosition {
    pub created_at: OffsetDateTime,
    pub id: Uuid,
}

#[derive(Serialize, serde::Deserialize)]
struct CursorPayload {
    v: u8,
    scope: String,
    t: i64,
    id: Uuid,
}

const CURSOR_VERSION: u8 = 1;

fn created_at_micros(value: OffsetDateTime) -> ApiResult<i64> {
    let micros = value.unix_timestamp_nanos() / 1_000;
    i64::try_from(micros).map_err(|_| ApiError::internal_error())
}

/// Encodes an opaque base64url cursor bound to an endpoint filter scope.
pub(crate) fn encode_cursor(scope: &str, position: CursorPosition) -> ApiResult<String> {
    let payload = CursorPayload {
        v: CURSOR_VERSION,
        scope: scope.to_owned(),
        t: created_at_micros(position.created_at)?,
        id: position.id,
    };
    let bytes = serde_json::to_vec(&payload).map_err(|_| ApiError::internal_error())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Decodes and validates a token list cursor against the expected filter scope.
pub(crate) fn decode_cursor(cursor: &str, expected_scope: &str) -> ApiResult<CursorPosition> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor.as_bytes())
        .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
    let payload: CursorPayload = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
    if payload.v != CURSOR_VERSION || payload.scope != expected_scope {
        return Err(ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."));
    }
    let created_at = OffsetDateTime::from_unix_timestamp_nanos(i128::from(payload.t) * 1_000)
        .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
    Ok(CursorPosition {
        created_at,
        id: payload.id,
    })
}
