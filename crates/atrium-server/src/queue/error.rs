//! Typed queue/lease/event errors mapped to the server error envelope.
//!
//! Error display text and HTTP messages are fixed strings: they never include SQL, bound
//! parameters, lease tokens, worker payloads or other secrets. PostgreSQL failures are logged only
//! through the shared redacted logger and surface as `500 internal_error`.

use serde_json::json;

use crate::error::{ApiError, ErrorCode};

/// Errors returned by the durable queue, lease, event and state-persistence services.
///
/// `Validation`, `RevisionConflict`, `Conflict`, `IdempotencyConflict`, `LeaseLost`,
/// `PayloadTooLarge`, `NotFound`, `Forbidden` and `WorkerRevoked` map to the stable error envelope
/// codes in `docs/CONTRACTS.md` §2. `Database`, `CorruptRow` and `Internal` map to a generic
/// `500 internal_error` without exposing internals.
#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    /// A caller-supplied request failed validation before persistence.
    #[error("invalid queue request: {0}")]
    Validation(&'static str),
    /// The resource does not exist.
    #[error("resource not found: {0}")]
    NotFound(&'static str),
    /// The actor is not allowed to perform this operation.
    #[error("queue operation forbidden: {0}")]
    Forbidden(&'static str),
    /// The worker registration was revoked.
    #[error("worker is revoked")]
    WorkerRevoked,
    /// Optimistic concurrency check failed with the current revision.
    #[error("revision conflict")]
    RevisionConflict {
        /// Current persisted revision.
        current: u64,
    },
    /// Domain state conflict (invalid transition, closed task, duplicate active state, ...).
    #[error("{0}")]
    Conflict(&'static str),
    /// A worker may already have moved the Git target. Its result must be reconciled.
    #[error("A worker has already started the merge. Wait for the merge result.")]
    MergeStarted,
    /// The budget gate did not allow admission (project/daily wait or task block).
    #[error("{0}")]
    BudgetUnavailable(&'static str),
    /// Idempotency key or dedupe key was reused with a different payload.
    #[error("{0}")]
    IdempotencyConflict(&'static str),
    /// The lease is missing, expired, revoked, already terminal or owned by another worker.
    #[error("lease is no longer active")]
    LeaseLost,
    /// A payload exceeded its configured byte cap (`details.max_bytes`).
    #[error("payload is too large")]
    PayloadTooLarge {
        /// Maximum accepted serialized byte size.
        max_bytes: usize,
    },
    /// A stored row contained an unexpected value or shape.
    #[error("stored queue row is malformed")]
    CorruptRow(&'static str),
    /// PostgreSQL rejected or failed the operation.
    #[error("failed to access queue data")]
    Database(#[source] sqlx::Error),
    /// Secure random/lease-token generation failed.
    #[error("secure token generation failed")]
    TokenGeneration,
    /// An unexpected internal error with no detail exposed to clients.
    #[error("internal queue error: {0}")]
    Internal(&'static str),
}

impl From<sqlx::Error> for QueueError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

// Audit and state share one transaction. Keep the SQLSTATE until the
// caller has decided whether to defer this candidate or fail the operation.
impl From<crate::audit::AuditError> for QueueError {
    fn from(error: crate::audit::AuditError) -> Self {
        match error {
            crate::audit::AuditError::Database(db) => Self::Database(db),
            _ => Self::Internal("audit write failed"),
        }
    }
}

impl From<crate::auth::TokenError> for QueueError {
    fn from(_: crate::auth::TokenError) -> Self {
        Self::TokenGeneration
    }
}

impl From<QueueError> for ApiError {
    fn from(error: QueueError) -> Self {
        match error {
            QueueError::Validation(message) => ApiError::new(ErrorCode::ValidationFailed, message),
            QueueError::NotFound(_) => ApiError::not_found(),
            QueueError::Forbidden(message) => ApiError::new(ErrorCode::Forbidden, message),
            QueueError::WorkerRevoked => ApiError::new(
                ErrorCode::Forbidden,
                "The worker is not allowed to perform this action.",
            ),
            QueueError::RevisionConflict { current } => ApiError::new(
                ErrorCode::RevisionConflict,
                "Resource revision does not match.",
            )
            .with_details(json!({ "revision": current })),
            QueueError::MergeStarted => ApiError::new(ErrorCode::Conflict, error.to_string())
                .with_details(json!({ "reason_code": "merge_started" })),
            QueueError::Conflict(message) | QueueError::BudgetUnavailable(message) => {
                ApiError::new(ErrorCode::Conflict, message)
            }
            QueueError::IdempotencyConflict(message) => {
                ApiError::new(ErrorCode::IdempotencyConflict, message)
            }
            QueueError::LeaseLost => {
                ApiError::new(ErrorCode::LeaseLost, "Lease is no longer active.")
            }
            QueueError::PayloadTooLarge { max_bytes } => {
                ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
                    .with_details(json!({ "max_bytes": max_bytes }))
            }
            QueueError::CorruptRow(context) => {
                tracing::error!(context, "stored queue row is malformed");
                ApiError::internal_error()
            }
            QueueError::Database(error) if lock_unavailable(&error) => {
                crate::api::http::lock_error(&error)
            }
            QueueError::Database(error) => {
                tracing::error!(
                    error = %crate::audit::redact_log_message(&error.to_string()),
                    "queue database operation failed"
                );
                ApiError::internal_error()
            }
            QueueError::TokenGeneration => {
                tracing::error!("secure lease token generation failed");
                ApiError::internal_error()
            }
            QueueError::Internal(context) => {
                tracing::error!(context, "internal queue error");
                ApiError::internal_error()
            }
        }
    }
}

/// Row contention, including NOWAIT and the transaction-local recovery lock timeout.
pub(crate) fn lock_unavailable(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("55P03"))
}

/// Returns true when PostgreSQL reported a unique constraint/index violation (`23505`).
#[must_use]
pub(crate) fn is_unique_violation(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.code().as_deref() == Some("23505"),
        _ => false,
    }
}

/// Returns true when PostgreSQL reported a foreign key violation (`23503`).
#[must_use]
pub(crate) fn is_foreign_key_violation(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.code().as_deref() == Some("23503"),
        _ => false,
    }
}
