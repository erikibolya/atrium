//! Shared HTTP helpers for the P2-07 `/api/v1` task/run/loop handlers.
//!
//! These helpers mirror the P1 modules' strict JSON/query parsing, revision checks, cursor encoding
//! and error-envelope conventions without reaching into private P1 module helpers.

use std::collections::BTreeMap;

use atrium_contracts::common::weak_etag;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue, ValidationLocation, sort_issues};
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult, ErrorCode};

/// Default body cap for P2-07 operations; task editing and submission have a larger UTF-8 budget.
pub const MAX_API_JSON_BODY_BYTES: usize = 64 * 1024;
/// Maximum JSON body accepted by Brief workspace create/update endpoints (12 MiB; leaves room
/// for the 7 MiB validated workspace plus brief fields and JSON escaping).
pub const MAX_BRIEF_JSON_BODY_BYTES: usize = 12 * 1024 * 1024;

/// Converts an internal error into a fixed `500 internal_error`, logging only redacted text.
pub fn internal_error(context: &'static str, error: &dyn std::fmt::Display) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "{context}"
    );
    ApiError::internal_error()
}

/// Maps a database error to a redacted internal error.
pub fn database_error(error: &sqlx::Error) -> ApiError {
    internal_error("P2 API database operation failed", error)
}

/// A NOWAIT lock conflict is safe to retry after reloading the resource.
pub(crate) fn lock_error(error: &sqlx::Error) -> ApiError {
    if crate::queue::error::lock_unavailable(error) {
        conflict_error("Loop, task or command is being updated. Refresh before retrying.")
    } else {
        database_error(error)
    }
}

/// Maps an audit error to a redacted internal error.
pub fn audit_error(error: &crate::audit::AuditError) -> ApiError {
    internal_error("P2 API audit write failed", error)
}

/// Fixed `403 forbidden` error.
pub fn forbidden_error() -> ApiError {
    ApiError::new(
        ErrorCode::Forbidden,
        "You do not have permission to perform this action.",
    )
}

/// Fixed `403 insufficient_scope` error.
pub fn insufficient_scope_error(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::InsufficientScope, message)
}

/// Fixed `409 conflict` error for archived projects.
pub fn archived_error() -> ApiError {
    ApiError::new(ErrorCode::Conflict, "Project is archived and read-only.")
}

/// Fixed `409 conflict` error.
pub fn conflict_error(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message)
}

/// Fixed `400 malformed_request` error with a body issue.
pub fn malformed_body_error() -> ApiError {
    let issue = ValidationIssue::body(
        "",
        "invalid_body",
        "Request body does not match the expected schema.",
    );
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

/// Fixed `415 unsupported_media_type` error for JSON endpoints.
pub fn unsupported_media_type_error() -> ApiError {
    ApiError::new(
        ErrorCode::UnsupportedMediaType,
        "Content-Type must be application/json.",
    )
}

/// Fixed `413 payload_too_large` error with `details.max_bytes`.
pub fn payload_too_large_error(max_bytes: u64) -> ApiError {
    ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
        .with_details(json!({ "max_bytes": max_bytes }))
}

/// Builds a sorted `422 validation_failed` envelope.
pub fn validation_failed_error(mut issues: Vec<ValidationIssue>) -> ApiError {
    sort_issues(&mut issues);
    ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.")
        .with_details(json!({ "issues": issues }))
}

/// Converts body validation issues into a `422 validation_failed` envelope.
pub fn body_validation_failed(issues: Vec<ValidationIssue>) -> ApiError {
    validation_failed_error(issues)
}

/// Converts validation issues into query-location `422 validation_failed` issues.
pub fn query_validation_failed(mut issues: Vec<ValidationIssue>) -> ApiError {
    for issue in &mut issues {
        issue.location = ValidationLocation::Query;
    }
    validation_failed_error(issues)
}

/// Validates a contract DTO and maps issues to the error envelope.
pub fn validate_body<T: Validate>(value: &T) -> ApiResult<()> {
    value.validate().map_err(body_validation_failed)
}

/// Builds a `400 malformed_request` for an unknown query parameter.
pub fn unknown_query_param(name: &str) -> ApiError {
    let issue = ValidationIssue::query(
        format!("/{name}"),
        "unknown_field",
        "Unknown query parameter.",
    );
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

/// Builds a `400 malformed_request` for an invalid query value.
pub fn invalid_query_value(name: &str, message: &'static str) -> ApiError {
    let issue = ValidationIssue::query(format!("/{name}"), "invalid_format", message);
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

/// Returns true when the request has a JSON content type.
pub fn is_json_content_type(headers: &HeaderMap) -> bool {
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

/// Strict JSON body reader (`application/json`, bounded, strict schema).
pub async fn read_json_body<T: DeserializeOwned>(request: Request) -> ApiResult<T> {
    read_json_body_with_limit(request, MAX_API_JSON_BODY_BYTES).await
}

/// Strict JSON body reader with a caller-supplied byte cap.
pub async fn read_json_body_with_limit<T: DeserializeOwned>(
    request: Request,
    max_bytes: usize,
) -> ApiResult<T> {
    if !is_json_content_type(request.headers()) {
        return Err(unsupported_media_type_error());
    }
    let bytes = to_bytes(request.into_body(), max_bytes)
        .await
        .map_err(|_| payload_too_large_error(max_bytes as u64))?;
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

/// JSON body reader treating an empty body as `T::default()` (action endpoints).
pub async fn read_json_body_or_default<T: DeserializeOwned + Default>(
    request: Request,
) -> ApiResult<T> {
    let is_json = is_json_content_type(request.headers());
    let bytes = to_bytes(request.into_body(), MAX_API_JSON_BODY_BYTES)
        .await
        .map_err(|_| payload_too_large_error(MAX_API_JSON_BODY_BYTES as u64))?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    if !is_json {
        return Err(unsupported_media_type_error());
    }
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

/// Parses query parameters into a multi-value map.
#[must_use]
pub fn parse_query_pairs(uri: &axum::http::Uri) -> BTreeMap<String, Vec<String>> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(query) = uri.query() {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            map.entry(key.into_owned())
                .or_default()
                .push(value.into_owned());
        }
    }
    map
}

/// Rejects any query parameter outside `allowed`.
pub fn reject_unknown_query(
    params: &BTreeMap<String, Vec<String>>,
    allowed: &[&str],
) -> ApiResult<()> {
    for name in params.keys() {
        if !allowed.contains(&name.as_str()) {
            return Err(unknown_query_param(name));
        }
    }
    Ok(())
}

/// Returns the single value of a query parameter, rejecting repeated values.
pub fn single_query_value<'a>(
    params: &'a BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<&'a str>> {
    match params.get(name).map(Vec::as_slice) {
        None => Ok(None),
        Some([value]) => Ok(Some(value.as_str())),
        Some(_) => Err(unknown_query_param(name)),
    }
}

/// Parses a canonical path UUID; malformed identifiers are treated as not found.
pub fn parse_path_uuid(value: &str) -> ApiResult<Uuid> {
    if value.len() != 36 || value != value.to_ascii_lowercase() {
        return Err(ApiError::not_found());
    }
    Uuid::parse_str(value).map_err(|_| ApiError::not_found())
}

/// Parses a query UUID; malformed identifiers are a `400 malformed_request`.
pub fn parse_query_uuid(
    params: &BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<Uuid>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    if raw.len() != 36 || raw != raw.to_ascii_lowercase() {
        return Err(invalid_query_value(name, "Must be a canonical UUID."));
    }
    Uuid::parse_str(raw)
        .map(Some)
        .map_err(|_| invalid_query_value(name, "Must be a canonical UUID."))
}

/// Parses a query `u64`.
pub fn parse_query_u64(
    params: &BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<u64>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    raw.trim()
        .parse::<u64>()
        .map(Some)
        .map_err(|_| invalid_query_value(name, "Must be a non-negative integer."))
}

/// Parses a query `u32`.
pub fn parse_query_u32(
    params: &BTreeMap<String, Vec<String>>,
    name: &str,
) -> ApiResult<Option<u32>> {
    let Some(raw) = single_query_value(params, name)? else {
        return Ok(None);
    };
    raw.trim()
        .parse::<u32>()
        .map(Some)
        .map_err(|_| invalid_query_value(name, "Must be a non-negative integer."))
}

/// Parses an optional `If-Match` weak `ETag` header into a revision number.
pub fn parse_if_match(headers: &HeaderMap) -> ApiResult<Option<u64>> {
    let mut values = headers.get_all(header::IF_MATCH).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    let format_issue = || {
        validation_failed_error(vec![ValidationIssue::header(
            "/If-Match",
            "invalid_format",
            "If-Match must be W/\"<revision>\".",
        )])
    };
    // This API accepts one ETag. Repeated field lines have the same meaning
    // as a comma-separated list; never silently use just the first one.
    if values.next().is_some() {
        return Err(format_issue());
    }
    let raw = value.to_str().map_err(|_| format_issue())?;
    let trimmed = raw.trim();
    if trimmed == "*" {
        return Ok(None);
    }
    let inner = trimmed
        .strip_prefix("W/")
        .unwrap_or(trimmed)
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .ok_or_else(format_issue)?;
    let revision = inner.parse::<u64>().map_err(|_| format_issue())?;
    Ok(Some(revision))
}

/// Checks `expected_revision` and/or `If-Match` against the current revision.
pub fn check_expected_revision(
    expected_revision: Option<u64>,
    if_match: Option<u64>,
    current_revision: u64,
) -> ApiResult<()> {
    if expected_revision.is_some_and(|revision| revision != current_revision)
        || if_match.is_some_and(|revision| revision != current_revision)
    {
        return Err(revision_conflict_error(current_revision));
    }
    Ok(())
}

/// Builds a `409 revision_conflict` carrying the current revision.
pub fn revision_conflict_error(revision: u64) -> ApiError {
    ApiError::new(
        ErrorCode::RevisionConflict,
        "Resource revision does not match.",
    )
    .with_details(json!({ "revision": revision }))
}

/// Converts a database timestamp to the canonical wire timestamp.
pub fn timestamp_from_datetime(value: OffsetDateTime) -> ApiResult<Timestamp> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| ApiError::internal_error())?;
    Timestamp::from_unix_millis(millis).map_err(|_| ApiError::internal_error())
}

/// Converts a wire timestamp to a database timestamp.
pub fn datetime_from_timestamp(value: Timestamp) -> ApiResult<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(value.unix_millis()) * 1_000_000)
        .map_err(|_| ApiError::internal_error())
}

/// Converts a database timestamp to integer microseconds for keyset cursors.
pub fn datetime_micros(value: OffsetDateTime) -> ApiResult<i64> {
    i64::try_from(value.unix_timestamp_nanos() / 1_000).map_err(|_| ApiError::internal_error())
}

/// Converts cursor integer microseconds back to a timestamp.
pub fn datetime_from_micros(value: i64) -> ApiResult<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(value) * 1_000)
        .map_err(|_| ApiError::internal_error())
}

/// Keyset cursor position; `key` is a timestamp in microseconds or a priority value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPosition {
    /// Sort key value.
    pub key: i64,
    /// Tie-breaker id.
    pub id: Uuid,
}

#[derive(Serialize, serde::Deserialize)]
struct CursorPayload {
    v: u8,
    scope: String,
    k: i64,
    id: Uuid,
}

const CURSOR_VERSION: u8 = 1;

/// Encodes an opaque base64url cursor bound to an endpoint/filter/sort scope.
pub fn encode_cursor(scope: &str, position: CursorPosition) -> ApiResult<String> {
    let payload = CursorPayload {
        v: CURSOR_VERSION,
        scope: scope.to_owned(),
        k: position.key,
        id: position.id,
    };
    let bytes = serde_json::to_vec(&payload).map_err(|_| ApiError::internal_error())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Decodes and validates an opaque cursor against the expected scope.
pub fn decode_cursor(cursor: &str, expected_scope: &str) -> ApiResult<CursorPosition> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor.as_bytes())
        .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
    let payload: CursorPayload = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
    if payload.v != CURSOR_VERSION || payload.scope != expected_scope {
        return Err(ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."));
    }
    Ok(CursorPosition {
        key: payload.k,
        id: payload.id,
    })
}

/// Escapes LIKE wildcard characters for a literal case-insensitive `q` search.
#[must_use]
pub fn escape_like_pattern(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(character, '%' | '_' | '\\') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Builds a JSON response with an optional weak `ETag` header.
pub fn json_response<T: Serialize>(
    status: StatusCode,
    body: &T,
    revision: Option<u64>,
) -> ApiResult<Response> {
    let mut response = (status, axum::Json(body)).into_response();
    if let Some(revision) = revision {
        let etag =
            HeaderValue::from_str(&weak_etag(revision)).map_err(|_| ApiError::internal_error())?;
        response.headers_mut().insert(header::ETAG, etag);
    }
    Ok(response)
}

/// Builds a JSON 200 response with an optional weak `ETag`.
pub fn json_ok<T: Serialize>(body: &T, revision: Option<u64>) -> ApiResult<Response> {
    json_response(StatusCode::OK, body, revision)
}
