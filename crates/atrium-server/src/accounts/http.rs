//! Shared HTTP helpers for P1-03 account, invite and password-reset handlers.
//!
//! Includes strict JSON/query extractors mapped to the contract error envelope, response helpers,
//! password/validation issue mapping, rate-limit/audit helpers and safe error/log mapping.

use axum::body::to_bytes;
use axum::extract::{FromRequest, FromRequestParts, Query, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use time::{Duration, OffsetDateTime};
use url::Url;

use atrium_contracts::auth::MAX_PASSWORD_CHARS;
use atrium_contracts::validation::{Validate, ValidationIssue, sort_issues};

use crate::AppState;
use crate::audit::{AuditRecord, redact_log_message};
use crate::auth::{
    AuthState, PasswordError, PasswordPolicy, PasswordPolicyViolation, RateLimitExceeded,
    RateLimitPolicy, RequestContext, TokenError,
};
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Maximum JSON request body accepted by P1-03 endpoints (64 KiB).
pub const MAX_ACCOUNTS_JSON_BODY_BYTES: usize = 64 * 1024;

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
        .with_details(json!({ "max_bytes": MAX_ACCOUNTS_JSON_BODY_BYTES }))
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

/// Strict JSON body extractor that maps all rejections to the contract error envelope.
pub(crate) struct ApiJson<T>(pub T);

impl<T> FromRequest<AppState> for ApiJson<T>
where
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, _state: &AppState) -> Result<Self, Self::Rejection> {
        if !is_json_content_type(request.headers()) {
            return Err(unsupported_media_type_error());
        }
        let bytes = to_bytes(request.into_body(), MAX_ACCOUNTS_JSON_BODY_BYTES)
            .await
            .map_err(|_| payload_too_large_error())?;
        serde_json::from_slice::<T>(&bytes)
            .map(ApiJson)
            .map_err(|_| malformed_body_error())
    }
}

/// Strict query-string extractor rejecting unknown/malformed parameters with `400`.
pub(crate) struct ApiQuery<T>(pub T);

impl<T> FromRequestParts<AppState> for ApiQuery<T>
where
    T: DeserializeOwned + Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Query(value) = Query::<T>::from_request_parts(parts, state)
            .await
            .map_err(|_| malformed_query_error())?;
        Ok(Self(value))
    }
}

fn malformed_query_error() -> ApiError {
    let issue = ValidationIssue::query(
        "",
        "invalid_query",
        "Query parameters do not match the expected schema.",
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

/// Validates a request DTO using the shared contracts validation rules.
pub(crate) fn validate_contract<T: Validate>(value: &T) -> ApiResult<()> {
    value.validate().map_err(validation_failed)
}

/// Creates a password-policy validation issue at the field-specific JSON pointer.
pub(crate) fn password_policy_issue(
    policy: PasswordPolicy,
    password: &str,
    path: &str,
) -> Option<ValidationIssue> {
    let violation = policy.validate(password).err()?;
    Some(password_issue(path, violation))
}

/// Maps a password policy violation into a validation issue without echoing the password.
pub(crate) fn password_issue(path: &str, violation: PasswordPolicyViolation) -> ValidationIssue {
    let message = match violation {
        PasswordPolicyViolation::Required => "Must not be empty.".to_owned(),
        PasswordPolicyViolation::TooShort { min } => {
            format!("Must be at least {min} characters.")
        }
        PasswordPolicyViolation::TooLong { max } => format!("Must be at most {max} characters."),
        PasswordPolicyViolation::TooWeak => "Password is too weak or commonly used.".to_owned(),
    };
    ValidationIssue::body(path, violation.code(), message)
}

/// Validates a password against the contract length bounds and policy; returns issues at `path`.
pub(crate) fn validate_password(
    policy: PasswordPolicy,
    password: &str,
    path: &str,
) -> Option<ValidationIssue> {
    let length = password.chars().count();
    if length > MAX_PASSWORD_CHARS {
        return Some(ValidationIssue::body(
            path,
            "too_long",
            format!("Must be at most {MAX_PASSWORD_CHARS} characters."),
        ));
    }
    password_policy_issue(policy, password, path)
}

/// Normalizes an email address after DTO validation (trimmed lowercase).
pub(crate) fn normalize_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// Normalizes a display name and rejects blank-only values.
pub(crate) fn normalize_display_name(raw: &str) -> Result<String, ValidationIssue> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Err(ValidationIssue::body(
            "/display_name",
            "required",
            "Must not be empty.",
        ))
    } else {
        Ok(trimmed.to_owned())
    }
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

/// Builds a `422 validation_failed` error for an unusable one-time token.
pub(crate) fn invalid_one_time_token_error(path: &str) -> ApiError {
    validation_failed(vec![ValidationIssue::body(
        path,
        "invalid_token",
        "Token is invalid or no longer usable.",
    )])
}

/// Serializes a JSON response with `200`-style status and `Cache-Control: no-store`.
pub(crate) fn json_response<T: Serialize>(status: StatusCode, body: &T) -> Response {
    let mut response = (status, axum::Json(body)).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// Serializes a JSON response and sets the weak account `ETag` header.
pub(crate) fn account_json_response<T: Serialize>(
    status: StatusCode,
    body: &T,
    revision: u64,
) -> ApiResult<Response> {
    let mut response = json_response(status, body);
    let etag = format!("W/\"{revision}\"");
    let value = HeaderValue::from_str(&etag).map_err(|_| ApiError::internal_error())?;
    response.headers_mut().insert(header::ETAG, value);
    Ok(response)
}

/// Generates a 256-bit opaque one-time token (URL-safe base64 without padding).
pub(crate) fn generate_one_time_token() -> Result<String, TokenError> {
    crate::auth::generate_session_token()
}

/// Builds a one-time link under the configured public URL (or a relative path when unset).
pub(crate) fn build_one_time_link(
    public_url: Option<&Url>,
    path_prefix: &str,
    token: &str,
) -> String {
    let base = public_url.map_or("", |url| url.as_str().trim_end_matches('/'));
    format!("{base}{path_prefix}{token}")
}

/// Resolves an optional TTL override into an absolute expiry, rejecting overflow as validation.
pub(crate) fn resolve_expiry(
    now: OffsetDateTime,
    expires_in_ms: Option<u64>,
    default_ttl: Duration,
    path: &str,
) -> ApiResult<OffsetDateTime> {
    let ttl = match expires_in_ms {
        Some(ms) => {
            let millis = i64::try_from(ms).map_err(|_| {
                validation_failed(vec![ValidationIssue::body(
                    path,
                    "out_of_range",
                    "Must be a positive duration.",
                )])
            })?;
            Duration::milliseconds(millis)
        }
        None => default_ttl,
    };
    now.checked_add(ttl).ok_or_else(|| {
        validation_failed(vec![ValidationIssue::body(
            path,
            "out_of_range",
            "Duration is too large.",
        )])
    })
}

/// Attaches request correlation id, trusted peer IP and user agent to an audit record.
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

/// Audits and builds a `429 rate_limited` error with `Retry-After` details.
pub(crate) async fn rate_limited_error(
    auth: &AuthState,
    context: &RequestContext,
    scope: &str,
    exceeded: RateLimitExceeded,
) -> ApiResult<ApiError> {
    let retry_after_ms = exceeded.retry_after_ms();
    let record = AuditRecord::new(
        crate::audit::AuditActor::anonymous(),
        crate::audit::AuditAction::AuthRateLimited,
    )
    .with_outcome(crate::audit::AuditOutcome::Denied)
    .with_metadata(json!({
        "scope": scope,
        "retry_after_ms": retry_after_ms,
    }));
    let record = audit_with_context(record, context);
    auth.record_audit(&record).await?;
    Ok(
        ApiError::new(ErrorCode::RateLimited, "Too many requests. Retry later.")
            .with_retry_after_ms(retry_after_ms),
    )
}

/// Checks every limiter key against the same policy, returning the first exceeded window.
pub(crate) fn check_rate_limits(
    auth: &AuthState,
    keys: &[String],
    policy: RateLimitPolicy,
    now: OffsetDateTime,
) -> Result<(), RateLimitExceeded> {
    for key in keys {
        auth.rate_limiter().check(key, policy, now)?;
    }
    Ok(())
}

/// Records one limiter event for every key (used for failure and request-count limits).
pub(crate) fn record_rate_limit_events(
    auth: &AuthState,
    keys: &[String],
    policy: RateLimitPolicy,
    now: OffsetDateTime,
) {
    for key in keys {
        auth.rate_limiter().record_failure(key, policy, now);
    }
}

/// Clears every limiter key after a successful action.
pub(crate) fn clear_rate_limits(auth: &AuthState, keys: &[String]) {
    for key in keys {
        auth.rate_limiter().clear(key);
    }
}

/// Maps a password hashing/verification failure to an opaque internal error with redacted log.
pub(crate) fn map_password_error(error: PasswordError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "password hashing operation failed"
    );
    ApiError::internal_error()
}

/// Maps an OS CSPRNG token failure to an opaque internal error with redacted log.
pub(crate) fn map_token_error(error: &TokenError) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "secure token generation failed"
    );
    ApiError::internal_error()
}

/// Maps a PostgreSQL error to an opaque internal error with a redacted log line.
pub(crate) fn map_sqlx_error(error: &sqlx::Error) -> ApiError {
    tracing::error!(
        error = %redact_log_message(&error.to_string()),
        "account database operation failed"
    );
    ApiError::internal_error()
}

/// Returns the violated constraint name for a PostgreSQL database error, if any.
pub(crate) fn constraint_name(error: &sqlx::Error) -> Option<String> {
    match error {
        sqlx::Error::Database(database_error) => database_error.constraint().map(str::to_owned),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_builder_uses_public_base_or_relative_path() {
        let base = Url::parse("https://atrium.example.test/").expect("url");
        assert_eq!(
            build_one_time_link(Some(&base), "/invite/", "TEST_token"),
            "https://atrium.example.test/invite/TEST_token"
        );
        assert_eq!(
            build_one_time_link(None, "/reset/", "TEST_token"),
            "/reset/TEST_token"
        );
    }

    #[test]
    fn password_policy_issue_never_echoes_password() {
        let policy = PasswordPolicy::default();
        let issue = password_policy_issue(policy, "tiny-SECRET", "/password").expect("issue");
        assert_eq!(issue.path, "/password");
        assert_eq!(issue.code, "too_short");
        assert!(!issue.message.contains("SECRET"));
    }
}
