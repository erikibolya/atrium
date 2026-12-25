//! HTTP error conventions aligned with `docs/CONTRACTS.md` §2.
//!
//! Every non-2xx response uses the stable error envelope:
//! `{"error":{"code","message","request_id","retryable","details"?}}`. The wire registry is owned
//! by `atrium-contracts` (P1-07); this module keeps the server skeleton shape-compatible until
//! handlers can switch to the shared DTOs without changing response bytes.

use std::fmt;

use axum::Json;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

/// Stable machine error codes from `docs/CONTRACTS.md` §2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// Invalid JSON, unknown field/query parameter, or malformed request shape.
    MalformedRequest,
    /// Well-formed request failed domain or field validation.
    ValidationFailed,
    /// Cursor is malformed or was reused with different filters or sorting.
    InvalidCursor,
    /// Resource does not exist or is not visible to the actor.
    NotFound,
    /// No credentials were supplied for a protected route.
    AuthRequired,
    /// Wrong email or password on login.
    InvalidCredentials,
    /// Session is missing, expired, rotated, or revoked.
    SessionExpired,
    /// Bearer token is malformed, unknown, expired, revoked, or of the wrong type.
    InvalidToken,
    /// Missing or mismatched CSRF token, or disallowed origin on a cookie mutation.
    CsrfFailed,
    /// Authenticated actor lacks the role permission for the action.
    Forbidden,
    /// Token lacks the required scope, is read-only, or its type is not allowed here.
    InsufficientScope,
    /// Optimistic concurrency check failed.
    RevisionConflict,
    /// Idempotency key was reused with a different request payload.
    IdempotencyConflict,
    /// Worker lease expired, was revoked, or the command was reassigned.
    LeaseLost,
    /// Domain state conflict.
    Conflict,
    /// Request body or upload exceeds its cap.
    PayloadTooLarge,
    /// Media type is not accepted for the endpoint.
    UnsupportedMediaType,
    /// A rate limit was exceeded.
    RateLimited,
    /// Worker or renderer protocol version is not supported.
    ProtocolUnsupported,
    /// Unexpected server failure with no internal detail exposed.
    InternalError,
    /// PostgreSQL or another dependency is degraded; safe to retry later.
    DependencyUnavailable,
}

impl ErrorCode {
    /// Returns the stable `snake_case` wire code.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MalformedRequest => "malformed_request",
            Self::ValidationFailed => "validation_failed",
            Self::InvalidCursor => "invalid_cursor",
            Self::NotFound => "not_found",
            Self::AuthRequired => "auth_required",
            Self::InvalidCredentials => "invalid_credentials",
            Self::SessionExpired => "session_expired",
            Self::InvalidToken => "invalid_token",
            Self::CsrfFailed => "csrf_failed",
            Self::Forbidden => "forbidden",
            Self::InsufficientScope => "insufficient_scope",
            Self::RevisionConflict => "revision_conflict",
            Self::IdempotencyConflict => "idempotency_conflict",
            Self::LeaseLost => "lease_lost",
            Self::Conflict => "conflict",
            Self::PayloadTooLarge => "payload_too_large",
            Self::UnsupportedMediaType => "unsupported_media_type",
            Self::RateLimited => "rate_limited",
            Self::ProtocolUnsupported => "protocol_unsupported",
            Self::InternalError => "internal_error",
            Self::DependencyUnavailable => "dependency_unavailable",
        }
    }

    /// Returns the HTTP status mapped to this code.
    #[must_use]
    pub const fn http_status(self) -> StatusCode {
        match self {
            Self::MalformedRequest | Self::InvalidCursor => StatusCode::BAD_REQUEST,
            Self::ValidationFailed => StatusCode::UNPROCESSABLE_ENTITY,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::AuthRequired
            | Self::InvalidCredentials
            | Self::SessionExpired
            | Self::InvalidToken => StatusCode::UNAUTHORIZED,
            Self::CsrfFailed | Self::Forbidden | Self::InsufficientScope => StatusCode::FORBIDDEN,
            Self::RevisionConflict
            | Self::IdempotencyConflict
            | Self::LeaseLost
            | Self::Conflict => StatusCode::CONFLICT,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::ProtocolUnsupported => StatusCode::UPGRADE_REQUIRED,
            Self::InternalError => StatusCode::INTERNAL_SERVER_ERROR,
            Self::DependencyUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

/// Typed server error rendered as the contract error envelope.
///
/// The `message` is a fixed English description and must never contain raw user input, SQL,
/// filesystem paths, stack traces, or secrets. Internal error details stay in logs.
#[derive(Debug, Clone)]
pub struct ApiError {
    code: ErrorCode,
    message: String,
    retryable: bool,
    details: Option<Value>,
    retry_after_ms: Option<u64>,
}

impl ApiError {
    /// Creates an error with a stable code and safe human-readable message.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        let retryable = matches!(
            code,
            ErrorCode::RateLimited | ErrorCode::DependencyUnavailable
        );
        Self {
            code,
            message: message.into(),
            retryable,
            details: None,
            retry_after_ms: None,
        }
    }

    /// Returns a generic `404 not_found` error without leaking resource existence.
    #[must_use]
    pub fn not_found() -> Self {
        Self::new(ErrorCode::NotFound, "Resource not found.")
    }

    /// Returns a generic `400 malformed_request` error.
    #[must_use]
    pub fn malformed_request() -> Self {
        Self::new(ErrorCode::MalformedRequest, "Malformed request.")
    }

    /// Returns a generic `500 internal_error` without internal details.
    #[must_use]
    pub fn internal_error() -> Self {
        Self::new(ErrorCode::InternalError, "An internal error occurred.")
    }

    /// Returns a generic `503 dependency_unavailable` error with a retry hint.
    #[must_use]
    pub fn dependency_unavailable() -> Self {
        Self::new(
            ErrorCode::DependencyUnavailable,
            "Service temporarily unavailable.",
        )
        .with_retry_after_ms(1_000)
    }

    /// Attaches structured error details (for example validation issues).
    #[must_use]
    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    /// Overrides the advisory retryable flag.
    #[must_use]
    pub const fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    /// Sets the retry delay in milliseconds for `429`/`503` responses.
    #[must_use]
    pub const fn with_retry_after_ms(mut self, retry_after_ms: u64) -> Self {
        self.retry_after_ms = Some(retry_after_ms);
        self
    }

    /// Returns the stable error code.
    #[must_use]
    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    /// Returns the HTTP status for this error.
    #[must_use]
    pub const fn status(&self) -> StatusCode {
        self.code.http_status()
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for ApiError {}

/// Convenience result alias for handlers using [`ApiError`].
pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: &'a str,
    request_id: &'a str,
    retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<Value>,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let needs_retry_hint = matches!(
            self.code,
            ErrorCode::RateLimited | ErrorCode::DependencyUnavailable
        );
        let retry_after_ms = if needs_retry_hint {
            Some(self.retry_after_ms.unwrap_or(1_000))
        } else {
            self.retry_after_ms
        };

        let mut details = self.details;
        if let Some(retry_after_ms) = retry_after_ms {
            if let Some(Value::Object(ref mut map)) = details {
                map.insert("retry_after_ms".to_owned(), Value::from(retry_after_ms));
            } else {
                let mut map = Map::new();
                map.insert("retry_after_ms".to_owned(), Value::from(retry_after_ms));
                details = Some(Value::Object(map));
            }
        }

        let request_id = Uuid::now_v7().to_string();
        let body = ErrorEnvelope {
            error: ErrorBody {
                code: self.code.as_str(),
                message: &self.message,
                request_id: &request_id,
                retryable: self.retryable,
                details,
            },
        };
        let mut response = (status, Json(body)).into_response();
        if let Ok(value) = HeaderValue::from_str(&request_id) {
            response
                .headers_mut()
                .insert(HeaderName::from_static("x-request-id"), value);
        }
        if let Some(retry_after_ms) = retry_after_ms {
            let seconds = retry_after_ms.div_ceil(1_000).max(1);
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
        }
        response
    }
}
