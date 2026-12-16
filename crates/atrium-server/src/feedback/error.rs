//! Typed feedback-module errors mapped to the shared REST error envelope.

use atrium_contracts::validation::{ValidationIssue, sort_issues};
use serde_json::json;

use crate::error::{ApiError, ErrorCode};
use crate::queue::QueueError;

/// Error returned by the P3-02 feedback/split/unblock services.
#[derive(Debug)]
pub enum FeedbackError {
    /// Request/domain validation failed (422 `validation_failed` with sorted issues).
    Validation(Vec<ValidationIssue>),
    /// Domain state conflict (409 `conflict`).
    Conflict(&'static str),
    /// Idempotency key reused with a different payload (409 `idempotency_conflict`).
    IdempotencyConflict(&'static str),
    /// Resource does not exist or is not visible (404 `not_found`).
    NotFound,
    /// Optimistic concurrency revision mismatch (409 `revision_conflict`).
    RevisionConflict {
        /// Current persisted revision.
        current: u64,
    },
    /// Malformed/reused pagination cursor (400 `invalid_cursor`).
    InvalidCursor,
    /// Payload exceeded a configured byte cap (413 `payload_too_large`).
    PayloadTooLarge {
        /// Maximum accepted serialized byte size.
        max_bytes: usize,
    },
    /// Unexpected internal error; only a redacted context label is logged.
    Internal(&'static str),
    /// Underlying queue/persistence error mapped through the shared envelope.
    Queue(QueueError),
}

/// Builds a sorted `validation_failed` error from one issue.
#[must_use]
pub fn validation_issue(
    path: impl Into<String>,
    code: impl Into<String>,
    message: impl Into<String>,
) -> FeedbackError {
    FeedbackError::Validation(vec![ValidationIssue::body(path, code, message)])
}

/// Builds a sorted `validation_failed` error from several issues.
#[must_use]
pub fn validation_issues(mut issues: Vec<ValidationIssue>) -> FeedbackError {
    sort_issues(&mut issues);
    FeedbackError::Validation(issues)
}

impl From<QueueError> for FeedbackError {
    fn from(error: QueueError) -> Self {
        match error {
            QueueError::Validation(message) => {
                Self::Validation(vec![ValidationIssue::body("", "invalid", message)])
            }
            QueueError::NotFound(_) => Self::NotFound,
            QueueError::Conflict(message) => Self::Conflict(message),
            QueueError::RevisionConflict { current } => Self::RevisionConflict { current },
            QueueError::IdempotencyConflict(message) => Self::IdempotencyConflict(message),
            QueueError::PayloadTooLarge { max_bytes } => Self::PayloadTooLarge { max_bytes },
            other => Self::Queue(other),
        }
    }
}

impl From<sqlx::Error> for FeedbackError {
    fn from(error: sqlx::Error) -> Self {
        Self::Queue(QueueError::from(error))
    }
}

impl FeedbackError {
    /// Converts the error into the shared contract error envelope.
    #[must_use]
    pub fn into_api_error(self) -> ApiError {
        match self {
            Self::Validation(mut issues) => {
                sort_issues(&mut issues);
                ApiError::new(ErrorCode::ValidationFailed, "Request validation failed.")
                    .with_details(json!({ "issues": issues }))
            }
            Self::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
            Self::IdempotencyConflict(message) => {
                ApiError::new(ErrorCode::IdempotencyConflict, message)
            }
            Self::NotFound => ApiError::not_found(),
            Self::RevisionConflict { current } => ApiError::new(
                ErrorCode::RevisionConflict,
                "Resource revision does not match.",
            )
            .with_details(json!({ "revision": current })),
            Self::InvalidCursor => ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."),
            Self::PayloadTooLarge { max_bytes } => {
                ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
                    .with_details(
                        json!({ "max_bytes": u64::try_from(max_bytes).unwrap_or(u64::MAX) }),
                    )
            }
            Self::Internal(context) => {
                tracing::error!(context, "feedback service internal error");
                ApiError::internal_error()
            }
            Self::Queue(error) => error.into(),
        }
    }
}
