//! Typed supervisor errors mapped to the shared contract error envelope.

use serde_json::json;

use crate::error::{ApiError, ErrorCode};
use crate::queue::QueueError;

/// Errors returned by the supervisor service and loop transition helpers.
#[derive(Debug, thiserror::Error)]
pub enum SupervisorError {
    /// A caller-supplied request failed validation.
    #[error("invalid supervisor request: {0}")]
    Validation(&'static str),
    /// The project/task/resource does not exist.
    #[error("supervisor resource not found: {0}")]
    NotFound(&'static str),
    /// Optimistic concurrency check failed.
    #[error("revision conflict")]
    RevisionConflict {
        /// Current persisted revision.
        current: u64,
    },
    /// Domain state conflict.
    #[error("{0}")]
    Conflict(&'static str),
    /// Stored supervisor/budget row was malformed.
    #[error("stored supervisor row is malformed")]
    CorruptRow,
    /// PostgreSQL failure.
    #[error("failed to access supervisor data")]
    Database(#[source] sqlx::Error),
    /// Shared queue helper failure.
    #[error(transparent)]
    Queue(#[from] QueueError),
    /// Shared budget helper failure.
    #[error(transparent)]
    Budget(#[from] crate::budgets::BudgetError),
    /// Unexpected internal error with no secret detail exposed.
    #[error("internal supervisor error: {0}")]
    Internal(&'static str),
}

impl From<sqlx::Error> for SupervisorError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<SupervisorError> for ApiError {
    fn from(error: SupervisorError) -> Self {
        match error {
            SupervisorError::Validation(message) => {
                ApiError::new(ErrorCode::ValidationFailed, message)
            }
            SupervisorError::NotFound(_) => ApiError::not_found(),
            SupervisorError::RevisionConflict { current } => ApiError::new(
                ErrorCode::RevisionConflict,
                "Resource revision does not match.",
            )
            .with_details(json!({ "revision": current })),
            SupervisorError::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
            SupervisorError::CorruptRow => {
                tracing::error!("stored supervisor row is malformed");
                ApiError::internal_error()
            }
            SupervisorError::Database(error) => {
                tracing::error!(
                    error = %crate::audit::redact_log_message(&error.to_string()),
                    "supervisor database operation failed"
                );
                ApiError::internal_error()
            }
            SupervisorError::Queue(error) => error.into(),
            SupervisorError::Budget(error) => error.into(),
            SupervisorError::Internal(context) => {
                tracing::error!(context, "internal supervisor error");
                ApiError::internal_error()
            }
        }
    }
}
