//! Typed errors for server-side update/sync services mapped to the shared REST error envelope.

use atrium_contracts::validation::ValidationIssue;

use crate::api::http::{database_error, validation_failed_error};
use crate::error::{ApiError, ErrorCode};
use crate::queue::QueueError;

/// Server updates/sync service error.
#[derive(Debug)]
pub enum UpdateError {
    /// Request/domain validation failed with sorted contract issues.
    Validation(Vec<ValidationIssue>),
    /// Resource does not exist (or is not visible).
    NotFound,
    /// Domain state conflict.
    Conflict(&'static str),
    /// Idempotency key reused with a different payload.
    IdempotencyConflict,
    /// Sync/update job lease expired or was reassigned.
    LeaseLost,
    /// Caller lacks role/action permission.
    Forbidden(&'static str),
    /// Caller token lacks scope or is read-only.
    InsufficientScope(&'static str),
    /// Unexpected internal failure (details logged redacted, never returned).
    Internal(&'static str),
    /// PostgreSQL failure.
    Database(sqlx::Error),
}

impl UpdateError {
    /// Creates a validation error from issues.
    #[must_use]
    pub fn validation(issues: Vec<ValidationIssue>) -> Self {
        Self::Validation(issues)
    }

    /// Converts to the shared API error envelope.
    #[must_use]
    pub fn into_api_error(self) -> ApiError {
        match self {
            Self::Validation(issues) => validation_failed_error(issues),
            Self::NotFound => ApiError::not_found(),
            Self::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
            Self::IdempotencyConflict => ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Idempotency key was reused with a different request payload.",
            ),
            Self::LeaseLost => ApiError::new(ErrorCode::LeaseLost, "Lease is no longer active."),
            Self::Forbidden(message) => ApiError::new(ErrorCode::Forbidden, message),
            Self::InsufficientScope(message) => {
                ApiError::new(ErrorCode::InsufficientScope, message)
            }
            Self::Internal(context) => {
                tracing::error!(context, "P3-09 updates internal error");
                ApiError::internal_error()
            }
            Self::Database(error) => database_error(&error),
        }
    }
}

impl From<UpdateError> for ApiError {
    fn from(value: UpdateError) -> Self {
        value.into_api_error()
    }
}

impl From<ApiError> for UpdateError {
    fn from(value: ApiError) -> Self {
        match value.code() {
            ErrorCode::NotFound => Self::NotFound,
            ErrorCode::Conflict => Self::Conflict("Domain state conflict."),
            ErrorCode::IdempotencyConflict => Self::IdempotencyConflict,
            ErrorCode::LeaseLost => Self::LeaseLost,
            ErrorCode::Forbidden => Self::Forbidden("Forbidden."),
            ErrorCode::InsufficientScope => Self::InsufficientScope("Insufficient scope."),
            ErrorCode::ValidationFailed | ErrorCode::MalformedRequest => {
                Self::Validation(Vec::new())
            }
            _ => Self::Internal("api_error"),
        }
    }
}

impl From<sqlx::Error> for UpdateError {
    fn from(value: sqlx::Error) -> Self {
        Self::Database(value)
    }
}

impl From<QueueError> for UpdateError {
    fn from(value: QueueError) -> Self {
        match value {
            QueueError::NotFound(_) => Self::NotFound,
            QueueError::Validation(message) => {
                Self::Validation(vec![ValidationIssue::body("", "invalid_value", message)])
            }
            QueueError::Conflict(message) => {
                let _ = message;
                Self::Conflict("Domain state conflict.")
            }
            QueueError::RevisionConflict { .. } => Self::Conflict("Revision conflict."),
            QueueError::IdempotencyConflict(_) => Self::IdempotencyConflict,
            QueueError::LeaseLost => Self::LeaseLost,
            QueueError::Database(error) => Self::Database(error),
            other => {
                tracing::error!(error = %other, "queue error in updates service");
                Self::Internal("queue_error")
            }
        }
    }
}

impl From<UpdateError> for QueueError {
    fn from(value: UpdateError) -> Self {
        match value {
            UpdateError::Validation(_) => Self::Validation("update validation failed"),
            UpdateError::NotFound => Self::NotFound("update resource"),
            UpdateError::Conflict(message) => Self::Conflict(message),
            UpdateError::IdempotencyConflict => {
                Self::IdempotencyConflict("idempotency key payload mismatch")
            }
            UpdateError::LeaseLost => Self::LeaseLost,
            UpdateError::Forbidden(_) | UpdateError::InsufficientScope(_) => {
                Self::Validation("forbidden in internal hook")
            }
            UpdateError::Internal(context) => Self::Internal(context),
            UpdateError::Database(error) => Self::Database(error),
        }
    }
}
