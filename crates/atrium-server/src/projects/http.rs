//! HTTP helpers for the projects module: strict JSON/query parsing, error envelopes, optimistic
//! concurrency headers and opaque keyset cursors.

use atrium_contracts::common::weak_etag;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationIssue, ValidationLocation, sort_issues};
use axum::body::to_bytes;
use axum::extract::{Query, Request};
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

/// Maximum JSON request body accepted by projects/memberships/roles/agents endpoints (64 KiB).
pub const MAX_PROJECT_JSON_BODY_BYTES: usize = 64 * 1024;

/// Revision placeholder while the P1-01 baseline tables have no `revision` column.
///
/// `projects`, `roles` and `agent_instances` expose `revision: 1` and `ETag: W/"1"`; conditional
/// mutations accept `expected_revision: 1`/`If-Match: W/"1"` and reject other values with
/// `409 revision_conflict` carrying `details.revision = 1`. The baseline migration is owned by
/// P1-01 and is not amended here; this deviation is recorded in the P1-04 handoff.
pub const BASELINE_REVISION: u64 = 1;

/// Converts an internal error to a fixed `500 internal_error`, logging only redacted text.
pub fn internal_error(context: &'static str, error: &dyn std::fmt::Display) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "{context}"
    );
    ApiError::internal_error()
}

/// Maps a database error to a redacted internal error.
pub fn database_error(error: &sqlx::Error) -> ApiError {
    internal_error("projects database operation failed", error)
}

/// Maps an audit repository error to a redacted internal error.
pub fn audit_error(error: &crate::audit::AuditError) -> ApiError {
    internal_error("projects audit write failed", error)
}

pub fn forbidden_error() -> ApiError {
    ApiError::new(
        ErrorCode::Forbidden,
        "You do not have permission to perform this action.",
    )
}

pub fn archived_error() -> ApiError {
    ApiError::new(ErrorCode::Conflict, "Project is archived and read-only.")
}

pub fn conflict_error(message: &'static str) -> ApiError {
    ApiError::new(ErrorCode::Conflict, message)
}

/// Returns true when PostgreSQL reported a unique-constraint violation (`23505`).
pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.code().as_deref() == Some("23505"),
        _ => false,
    }
}

/// Maps a write error, converting unique-constraint violations into a `409 conflict`.
pub fn write_error(error: &sqlx::Error, unique_message: &'static str) -> ApiError {
    if is_unique_violation(error) {
        conflict_error(unique_message)
    } else {
        database_error(error)
    }
}

pub fn malformed_body_error() -> ApiError {
    let issue = ValidationIssue::body(
        "",
        "invalid_body",
        "Request body does not match the expected schema.",
    );
    ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
        .with_details(json!({ "issues": [issue] }))
}

pub fn unsupported_media_type_error() -> ApiError {
    ApiError::new(
        ErrorCode::UnsupportedMediaType,
        "Content-Type must be application/json.",
    )
}

pub fn payload_too_large_error() -> ApiError {
    ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
        .with_details(json!({ "max_bytes": MAX_PROJECT_JSON_BODY_BYTES }))
}

pub fn validation_failed_error(mut issues: Vec<ValidationIssue>) -> ApiError {
    sort_issues(&mut issues);
    ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.")
        .with_details(json!({ "issues": issues }))
}

/// Converts body validation issues into a `422 validation_failed` envelope.
pub fn body_validation_failed(issues: Vec<ValidationIssue>) -> ApiError {
    validation_failed_error(issues)
}

/// Converts query validation issues into a `422 validation_failed` envelope with `query`
/// locations.
pub fn query_validation_failed(mut issues: Vec<ValidationIssue>) -> ApiError {
    for issue in &mut issues {
        issue.location = ValidationLocation::Query;
    }
    validation_failed_error(issues)
}

/// Validates a body DTO and maps issues to the contract error envelope.
pub fn validate_body<T: Validate>(value: &T) -> ApiResult<()> {
    value.validate().map_err(body_validation_failed)
}

pub fn invalid_cursor_error() -> ApiError {
    ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor.")
}

pub fn revision_conflict_error(revision: u64) -> ApiError {
    ApiError::new(
        ErrorCode::RevisionConflict,
        "Resource revision does not match.",
    )
    .with_details(json!({ "revision": revision }))
}

/// Parses a path UUID; malformed identifiers are treated as not found (no existence leak).
pub fn parse_path_uuid(value: &str) -> ApiResult<Uuid> {
    if value.len() != 36 || value != value.to_ascii_lowercase() {
        return Err(ApiError::not_found());
    }
    Uuid::parse_str(value).map_err(|_| ApiError::not_found())
}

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

/// Strict JSON body reader used after project authorization.
pub async fn read_json_body<T: DeserializeOwned>(request: Request) -> ApiResult<T> {
    if !is_json_content_type(request.headers()) {
        return Err(unsupported_media_type_error());
    }
    let bytes = to_bytes(request.into_body(), MAX_PROJECT_JSON_BODY_BYTES)
        .await
        .map_err(|_| payload_too_large_error())?;
    serde_json::from_slice::<T>(&bytes).map_err(|_| malformed_body_error())
}

/// JSON body reader that accepts an empty body as `T::default()` (used by archive/action POSTs).
pub async fn read_json_body_or_default<T: DeserializeOwned + Default>(
    request: Request,
) -> ApiResult<T> {
    let is_json = is_json_content_type(request.headers());
    let bytes = to_bytes(request.into_body(), MAX_PROJECT_JSON_BODY_BYTES)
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

/// Parses strict query parameters from the request URI after authorization.
///
/// Unknown query parameters and malformed query encoding are rejected with
/// `400 malformed_request`.
pub fn parse_query<T: DeserializeOwned>(request: &Request) -> ApiResult<T> {
    Query::<T>::try_from_uri(request.uri())
        .map(|query| query.0)
        .map_err(|_| ApiError::malformed_request())
}

/// Parses the optional `If-Match` weak `ETag` header into a revision number.
pub fn parse_if_match(headers: &HeaderMap) -> ApiResult<Option<u64>> {
    let Some(value) = headers.get(header::IF_MATCH) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        validation_failed_error(vec![ValidationIssue::header(
            "/If-Match",
            "invalid_format",
            "If-Match must be W/\"<revision>\".",
        )])
    })?;
    let trimmed = raw.trim();
    if trimmed == "*" {
        return Ok(None);
    }
    let inner = trimmed
        .strip_prefix("W/")
        .unwrap_or(trimmed)
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .ok_or_else(|| {
            validation_failed_error(vec![ValidationIssue::header(
                "/If-Match",
                "invalid_format",
                "If-Match must be W/\"<revision>\".",
            )])
        })?;
    let revision = inner.parse::<u64>().map_err(|_| {
        validation_failed_error(vec![ValidationIssue::header(
            "/If-Match",
            "invalid_format",
            "If-Match must be W/\"<revision>\".",
        )])
    })?;
    Ok(Some(revision))
}

/// Checks `expected_revision` and/or `If-Match` against the current resource revision.
///
/// The baseline schema has no revision column yet, so callers pass [`BASELINE_REVISION`].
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

/// Converts a database timestamp to the canonical wire timestamp.
pub fn timestamp_from_datetime(value: OffsetDateTime) -> ApiResult<Timestamp> {
    let nanos = value.unix_timestamp_nanos();
    let millis = i64::try_from(nanos / 1_000_000).map_err(|_| ApiError::internal_error())?;
    Timestamp::from_unix_millis(millis).map_err(|_| ApiError::internal_error())
}

/// Returns a JSON 200 response, optionally with a weak `ETag` header for the revision.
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

pub fn json_ok<T: Serialize>(body: &T, revision: Option<u64>) -> ApiResult<Response> {
    json_response(StatusCode::OK, body, revision)
}

pub fn no_content_response() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

/// Keyset position for cursor-paginated lists, ordered newest-first by `(created_at, id)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPosition {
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

/// Encodes an opaque base64url cursor bound to an endpoint/filter scope and keyset position.
pub fn encode_cursor(scope: &str, position: CursorPosition) -> ApiResult<String> {
    let payload = CursorPayload {
        v: CURSOR_VERSION,
        scope: scope.to_owned(),
        t: created_at_micros(position.created_at)?,
        id: position.id,
    };
    let bytes = serde_json::to_vec(&payload).map_err(|_| ApiError::internal_error())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Decodes and validates a cursor against the expected endpoint/filter scope.
pub fn decode_cursor(cursor: &str, expected_scope: &str) -> ApiResult<CursorPosition> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor.as_bytes())
        .map_err(|_| invalid_cursor_error())?;
    let payload: CursorPayload =
        serde_json::from_slice(&bytes).map_err(|_| invalid_cursor_error())?;
    if payload.v != CURSOR_VERSION || payload.scope != expected_scope {
        return Err(invalid_cursor_error());
    }
    let created_at = OffsetDateTime::from_unix_timestamp_nanos(i128::from(payload.t) * 1_000)
        .map_err(|_| invalid_cursor_error())?;
    Ok(CursorPosition {
        created_at,
        id: payload.id,
    })
}

/// Escapes LIKE wildcard characters for a literal case-insensitive `q` search.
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

/// Parses a `limit` for direct SQL pages; validates the contract 1..=200 range.
pub fn effective_limit(limit: Option<u32>) -> ApiResult<u32> {
    let limit = limit.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    Ok(limit)
}
