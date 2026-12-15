//! REST error envelope, typed error-code registry and deterministic validation details.
//!
//! Every non-2xx API response uses:
//!
//! ```json
//! {
//!   "error": {
//!     "code": "validation_failed",
//!     "message": "Request validation failed.",
//!     "request_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
//!     "retryable": false,
//!     "details": { "issues": [] }
//!   }
//! }
//! ```
//!
//! `code` is an open typed registry: known codes deserialize to their variant, unknown future codes
//! are preserved in [`ErrorCode::Unknown`] so clients can fall back to the HTTP status. `message`
//! is English, short and never contains secrets, SQL, stack traces or filesystem paths.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ids::RequestId;
use crate::validation::{ValidationIssue, sort_issues};

/// Stable typed machine error-code registry (`snake_case` wire values).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// 400 — invalid JSON, unknown field/query param or bad header/body shape.
    MalformedRequest,
    /// 422 — well-formed request failed field/domain validation (`details.issues`).
    ValidationFailed,
    /// 400 — pagination cursor malformed or reused with different filters/sort.
    InvalidCursor,
    /// 404 — resource does not exist or actor has no access to its project.
    NotFound,
    /// 401 — no credentials supplied for a protected route.
    AuthRequired,
    /// 401 — wrong email/password on login.
    InvalidCredentials,
    /// 401 — session missing, expired, rotated or revoked.
    SessionExpired,
    /// 401 — PAT/agent token malformed, unknown, expired, revoked or wrong type.
    InvalidToken,
    /// 403 — missing/mismatched CSRF token or disallowed Origin on cookie mutation.
    CsrfFailed,
    /// 403 — authenticated actor lacks role/action permission on an accessible project.
    Forbidden,
    /// 403 — token lacks required scope, is read-only, or token type is not allowed here.
    InsufficientScope,
    /// 409 — `If-Match`/`expected_revision` failed (`details.revision` is current).
    RevisionConflict,
    /// 409 — idempotency key reused with a different payload.
    IdempotencyConflict,
    /// 409 — worker lease expired, was revoked, or command was reassigned.
    LeaseLost,
    /// 409 — domain state conflict (duplicate name, invalid transition race, etc.).
    Conflict,
    /// 413 — body/upload exceeds cap (`details.max_bytes`).
    PayloadTooLarge,
    /// 415 — MIME/type not accepted for this endpoint.
    UnsupportedMediaType,
    /// 429 — per-actor/IP/route rate limit exceeded (`details.retry_after_ms`).
    RateLimited,
    /// 426 — worker/renderer protocol version not supported.
    ProtocolUnsupported,
    /// 500 — unexpected server failure (no internal detail).
    InternalError,
    /// 503 — Postgres/artifact store degraded; safe to retry later (`details.retry_after_ms`).
    DependencyUnavailable,
    /// An unknown future v1 code; clients fall back to the HTTP status.
    Unknown(String),
}

impl ErrorCode {
    /// All known registry codes in declaration order (excluding `Unknown`).
    pub const KNOWN: &'static [Self] = &[
        Self::MalformedRequest,
        Self::ValidationFailed,
        Self::InvalidCursor,
        Self::NotFound,
        Self::AuthRequired,
        Self::InvalidCredentials,
        Self::SessionExpired,
        Self::InvalidToken,
        Self::CsrfFailed,
        Self::Forbidden,
        Self::InsufficientScope,
        Self::RevisionConflict,
        Self::IdempotencyConflict,
        Self::LeaseLost,
        Self::Conflict,
        Self::PayloadTooLarge,
        Self::UnsupportedMediaType,
        Self::RateLimited,
        Self::ProtocolUnsupported,
        Self::InternalError,
        Self::DependencyUnavailable,
    ];

    /// Returns the stable wire code string.
    #[must_use]
    pub fn as_str(&self) -> &str {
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
            Self::Unknown(value) => value,
        }
    }

    /// Maps a wire string to its known variant or [`ErrorCode::Unknown`].
    #[must_use]
    pub fn from_wire(value: &str) -> Self {
        match value {
            "malformed_request" => Self::MalformedRequest,
            "validation_failed" => Self::ValidationFailed,
            "invalid_cursor" => Self::InvalidCursor,
            "not_found" => Self::NotFound,
            "auth_required" => Self::AuthRequired,
            "invalid_credentials" => Self::InvalidCredentials,
            "session_expired" => Self::SessionExpired,
            "invalid_token" => Self::InvalidToken,
            "csrf_failed" => Self::CsrfFailed,
            "forbidden" => Self::Forbidden,
            "insufficient_scope" => Self::InsufficientScope,
            "revision_conflict" => Self::RevisionConflict,
            "idempotency_conflict" => Self::IdempotencyConflict,
            "lease_lost" => Self::LeaseLost,
            "conflict" => Self::Conflict,
            "payload_too_large" => Self::PayloadTooLarge,
            "unsupported_media_type" => Self::UnsupportedMediaType,
            "rate_limited" => Self::RateLimited,
            "protocol_unsupported" => Self::ProtocolUnsupported,
            "internal_error" => Self::InternalError,
            "dependency_unavailable" => Self::DependencyUnavailable,
            other => Self::Unknown(other.to_owned()),
        }
    }

    /// Returns the HTTP status for a known registry code, or `None` for an unknown future code.
    #[must_use]
    pub const fn known_http_status(&self) -> Option<u16> {
        match self {
            Self::MalformedRequest | Self::InvalidCursor => Some(400),
            Self::ValidationFailed => Some(422),
            Self::NotFound => Some(404),
            Self::AuthRequired
            | Self::InvalidCredentials
            | Self::SessionExpired
            | Self::InvalidToken => Some(401),
            Self::CsrfFailed | Self::Forbidden | Self::InsufficientScope => Some(403),
            Self::RevisionConflict
            | Self::IdempotencyConflict
            | Self::LeaseLost
            | Self::Conflict => Some(409),
            Self::PayloadTooLarge => Some(413),
            Self::UnsupportedMediaType => Some(415),
            Self::RateLimited => Some(429),
            Self::ProtocolUnsupported => Some(426),
            Self::InternalError => Some(500),
            Self::DependencyUnavailable => Some(503),
            Self::Unknown(_) => None,
        }
    }

    /// Returns the HTTP status for the code; unknown codes fall back to 500 unless the caller uses
    /// the actual response status.
    #[must_use]
    pub const fn http_status(&self) -> u16 {
        match self.known_http_status() {
            Some(status) => status,
            None => 500,
        }
    }

    /// True when the code is part of the v1 registry.
    #[must_use]
    pub const fn is_known(&self) -> bool {
        self.known_http_status().is_some()
    }

    /// Default advisory `retryable` flag for the code.
    #[must_use]
    pub const fn default_retryable(&self) -> bool {
        matches!(self, Self::RateLimited | Self::DependencyUnavailable)
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ErrorCode {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self::from_wire(value))
    }
}

impl Serialize for ErrorCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ErrorCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        if raw.is_empty() {
            return Err(D::Error::custom("error code must not be empty"));
        }
        Ok(Self::from_wire(&raw))
    }
}

impl JsonSchema for ErrorCode {
    fn schema_name() -> Cow<'static, str> {
        "ErrorCode".into()
    }

    fn schema_id() -> Cow<'static, str> {
        concat!(module_path!(), "::ErrorCode").into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        let known: Vec<&str> = Self::KNOWN.iter().map(ErrorCode::as_str).collect();
        json_schema!({
            "type": "string",
            "description": "Stable machine error code. New codes may be added additively in v1; \
                            clients must fall back to the HTTP status for unknown codes.",
            "examples": known,
            "x-atrium-known-codes": known,
        })
    }
}

/// Typed `details` object on error envelopes. Known keys are typed; other keys are ignored by
/// clients and tolerated on deserialization.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorDetails {
    /// Deterministic validation issues sorted by `(location, path, code)`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issues: Option<Vec<ValidationIssue>>,
    /// Suggested delay before retrying a `429`/`503`, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
    /// Maximum accepted body/upload size for `payload_too_large`, in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// Current resource revision for `revision_conflict`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
}

/// Inner `error` object of the REST error envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApiErrorBody {
    /// Stable typed machine code.
    pub code: ErrorCode,
    /// Short human-readable English message (UI localizes by code).
    pub message: String,
    /// Request correlation id matching the `X-Request-Id` response header.
    pub request_id: RequestId,
    /// Advisory retry flag; `429`/`503` also set `Retry-After`.
    pub retryable: bool,
    /// Optional code-specific details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<ErrorDetails>,
}

/// REST error envelope returned by every non-2xx API response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApiErrorEnvelope {
    /// Error payload.
    pub error: ApiErrorBody,
}

impl ApiErrorEnvelope {
    /// Creates an error envelope with the code's default retryability and no details.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>, request_id: RequestId) -> Self {
        let retryable = code.default_retryable();
        Self {
            error: ApiErrorBody {
                code,
                message: message.into(),
                request_id,
                retryable,
                details: None,
            },
        }
    }

    /// Sets explicit retryability.
    #[must_use]
    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.error.retryable = retryable;
        self
    }

    /// Attaches `details`.
    #[must_use]
    pub fn with_details(mut self, details: ErrorDetails) -> Self {
        self.error.details = Some(details);
        self
    }

    /// Creates a `validation_failed` (422) envelope with deterministically sorted issues.
    #[must_use]
    pub fn validation_failed(request_id: RequestId, mut issues: Vec<ValidationIssue>) -> Self {
        sort_issues(&mut issues);
        Self::new(
            ErrorCode::ValidationFailed,
            "Request validation failed.",
            request_id,
        )
        .with_details(ErrorDetails {
            issues: Some(issues),
            ..ErrorDetails::default()
        })
    }

    /// Creates a `malformed_request` (400) envelope with sorted issues.
    #[must_use]
    pub fn malformed_request(request_id: RequestId, mut issues: Vec<ValidationIssue>) -> Self {
        sort_issues(&mut issues);
        let mut envelope = Self::new(
            ErrorCode::MalformedRequest,
            "Malformed request.",
            request_id,
        );
        if !issues.is_empty() {
            envelope = envelope.with_details(ErrorDetails {
                issues: Some(issues),
                ..ErrorDetails::default()
            });
        }
        envelope
    }

    /// Creates a `rate_limited` (429) envelope with `details.retry_after_ms`.
    #[must_use]
    pub fn rate_limited(request_id: RequestId, retry_after_ms: u64) -> Self {
        Self::new(
            ErrorCode::RateLimited,
            "Too many requests. Retry later.",
            request_id,
        )
        .with_details(ErrorDetails {
            retry_after_ms: Some(retry_after_ms),
            ..ErrorDetails::default()
        })
    }

    /// Creates a `payload_too_large` (413) envelope with `details.max_bytes`.
    #[must_use]
    pub fn payload_too_large(request_id: RequestId, max_bytes: u64) -> Self {
        Self::new(
            ErrorCode::PayloadTooLarge,
            "Request payload is too large.",
            request_id,
        )
        .with_details(ErrorDetails {
            max_bytes: Some(max_bytes),
            ..ErrorDetails::default()
        })
    }

    /// Creates a `revision_conflict` (409) envelope carrying the current revision.
    #[must_use]
    pub fn revision_conflict(request_id: RequestId, revision: u64) -> Self {
        Self::new(
            ErrorCode::RevisionConflict,
            "Resource revision does not match.",
            request_id,
        )
        .with_details(ErrorDetails {
            revision: Some(revision),
            ..ErrorDetails::default()
        })
    }

    /// Creates a generic `not_found` (404) envelope that never reveals whether a resource exists.
    #[must_use]
    pub fn not_found(request_id: RequestId) -> Self {
        Self::new(ErrorCode::NotFound, "Resource not found.", request_id)
    }

    /// Returns the HTTP status associated with the error code.
    #[must_use]
    pub fn http_status(&self) -> u16 {
        self.error.code.http_status()
    }
}
