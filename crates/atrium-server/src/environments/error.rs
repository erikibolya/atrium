//! Typed environment service errors mapped to the shared REST error envelope.

use atrium_contracts::validation::ValidationIssue;
use atrium_core::environments::EnvironmentRuleError;

use crate::api::http::{database_error, revision_conflict_error, validation_failed_error};
use crate::error::{ApiError, ErrorCode};

/// Internal environment service error (safe messages; no secrets).
#[derive(Debug, thiserror::Error)]
pub enum EnvironmentError {
    /// Request validation failed.
    #[error("validation failed")]
    Validation(Vec<ValidationIssue>),
    /// Resource not found (or project-mismatched).
    #[error("not found")]
    NotFound,
    /// Project archived -> mutation conflict.
    #[error("project archived")]
    Archived,
    /// Caller lacks the required role/authorization.
    #[error("forbidden")]
    Forbidden,
    /// Pure core rule violation with typed mapping.
    #[error("{0}")]
    Rule(EnvironmentRuleError),
    /// Optimistic concurrency conflict with current revision.
    #[error("revision conflict: {current}")]
    RevisionConflict {
        /// Current persisted revision.
        current: u64,
    },
    /// Idempotency key reuse with a different request.
    #[error("idempotency conflict")]
    IdempotencyConflict,
    /// The stored deployment no longer matches independent evidence.
    #[error("Deployment evidence no longer matches the frozen request.")]
    EvidenceMismatch,
    /// Duplicate slug/name constraint.
    #[error("{0}")]
    Conflict(String),
    /// Malformed stored row.
    #[error("corrupt stored row: {0}")]
    CorruptRow(&'static str),
    /// Provider adapter failure (safe message, redaction applied before storage).
    #[error("provider failure: {0}")]
    Provider(String),
    /// Authorization failure raised inside the durable transaction (for example an environment
    /// reclassified to production concurrently invalidating a non-approval capability).
    #[error("authorization failed")]
    Authorization(ApiError),
    /// Internal persistence error.
    #[error("database operation failed")]
    Database(#[from] sqlx::Error),
}

impl EnvironmentError {
    /// Keep a contended row distinct from a permanent conflict until the
    /// HTTP handler or background sweep decides whether to defer the work.
    pub(super) fn is_busy(&self) -> bool {
        matches!(self, Self::Database(error) if crate::queue::error::lock_unavailable(error))
    }

    /// Maps to the shared API error envelope.
    #[must_use]
    pub fn into_api_error(self) -> ApiError {
        match self {
            Self::Validation(issues) => validation_failed_error(issues),
            Self::NotFound => ApiError::not_found(),
            Self::Archived => {
                ApiError::new(ErrorCode::Conflict, "Project is archived and read-only.")
            }
            Self::Forbidden => crate::api::http::forbidden_error(),
            Self::Rule(error) => match error {
                EnvironmentRuleError::RevisionConflict => ApiError::new(
                    ErrorCode::RevisionConflict,
                    "Resource revision does not match.",
                ),
                EnvironmentRuleError::CandidateImmutable => {
                    ApiError::new(ErrorCode::Conflict, error.to_string())
                }
                other => ApiError::new(ErrorCode::Conflict, other.to_string()),
            },
            Self::RevisionConflict { current } => revision_conflict_error(current),
            Self::IdempotencyConflict => ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Idempotency key was reused with a different deployment request.",
            ),
            Self::EvidenceMismatch => ApiError::new(ErrorCode::Conflict, self.to_string()),
            Self::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
            Self::CorruptRow(context) => {
                tracing::error!(context, "stored environment row is malformed");
                ApiError::internal_error()
            }
            Self::Provider(message) => {
                tracing::warn!(message = %crate::audit::redact_log_message(&message), "provider adapter failure");
                ApiError::new(ErrorCode::DependencyUnavailable, "Provider is unavailable.")
            }
            Self::Authorization(error) => error,
            Self::Database(ref error) if crate::queue::error::lock_unavailable(error) => {
                ApiError::new(
                    ErrorCode::Conflict,
                    "Delivery evidence is being updated. Refresh and retry.",
                )
            }
            Self::Database(error) => database_error(&error),
        }
    }
}
