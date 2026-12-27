//! Typed budget errors, audit actor context and transactional audit/event helpers (P3-04).

use atrium_contracts::common::weak_etag;
use atrium_contracts::time::Timestamp;
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditActor, AuditRecord, AuditRepository};
use crate::auth::RequestContext;
use crate::error::{ApiError, ErrorCode};
use crate::queue::{NewEvent, QueueActor, QueueError, append_event_in_tx};

/// Errors returned by the budgets services, mapped to the shared contract error envelope and to
/// [`QueueError`] for P2-06 transactional completion-hook integration.
#[derive(Debug, thiserror::Error)]
pub enum BudgetError {
    /// A caller-supplied request failed validation before persistence.
    #[error("invalid budget request: {0}")]
    Validation(&'static str),
    /// The resource does not exist (or is not visible in the owning project).
    #[error("resource not found: {0}")]
    NotFound(&'static str),
    /// Domain state conflict (archived project, expired boost, combined boost cap, ...).
    #[error("{0}")]
    Conflict(&'static str),
    /// Optimistic concurrency check failed with the current revision.
    #[error("revision conflict")]
    RevisionConflict {
        /// Current persisted revision.
        current: u64,
    },
    /// Idempotency key or dedupe key was reused with a different payload.
    #[error("{0}")]
    IdempotencyConflict(&'static str),
    /// Pagination cursor is malformed or was reused with different filters.
    #[error("invalid cursor")]
    InvalidCursor,
    /// A stored row contained an unexpected value or shape.
    #[error("stored budget row is malformed")]
    CorruptRow,
    /// PostgreSQL rejected or failed the operation.
    #[error("failed to access budget data")]
    Database(#[source] sqlx::Error),
    /// Unexpected internal error with no detail exposed to clients.
    #[error("internal budget error: {0}")]
    Internal(&'static str),
}

impl From<sqlx::Error> for BudgetError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<BudgetError> for ApiError {
    fn from(error: BudgetError) -> Self {
        match error {
            BudgetError::Validation(message) => ApiError::new(ErrorCode::ValidationFailed, message),
            BudgetError::NotFound(_) => ApiError::not_found(),
            BudgetError::Conflict(message) => ApiError::new(ErrorCode::Conflict, message),
            BudgetError::RevisionConflict { current } => ApiError::new(
                ErrorCode::RevisionConflict,
                "Resource revision does not match.",
            )
            .with_details(json!({ "revision": current })),
            BudgetError::IdempotencyConflict(message) => {
                ApiError::new(ErrorCode::IdempotencyConflict, message)
            }
            BudgetError::InvalidCursor => {
                ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor.")
            }
            BudgetError::CorruptRow => {
                tracing::error!("stored budget row is malformed");
                ApiError::internal_error()
            }
            BudgetError::Database(error) => {
                tracing::error!(
                    error = %crate::audit::redact_log_message(&error.to_string()),
                    "budget database operation failed"
                );
                ApiError::internal_error()
            }
            BudgetError::Internal(context) => {
                tracing::error!(context, "internal budget error");
                ApiError::internal_error()
            }
        }
    }
}

impl From<BudgetError> for QueueError {
    fn from(error: BudgetError) -> Self {
        match error {
            BudgetError::Validation(message) => Self::Validation(message),
            BudgetError::NotFound(message) => Self::NotFound(message),
            BudgetError::Conflict(message) => Self::Conflict(message),
            BudgetError::RevisionConflict { current } => Self::RevisionConflict { current },
            BudgetError::IdempotencyConflict(message) => Self::IdempotencyConflict(message),
            BudgetError::InvalidCursor => Self::Validation("Invalid cursor."),
            BudgetError::CorruptRow => Self::CorruptRow("budget row"),
            BudgetError::Database(error) => Self::Database(error),
            BudgetError::Internal(message) => Self::Internal(message),
        }
    }
}

impl From<QueueError> for BudgetError {
    fn from(error: QueueError) -> Self {
        match error {
            QueueError::Validation(message) => Self::Validation(message),
            QueueError::NotFound(message) => Self::NotFound(message),
            QueueError::Conflict(message) => Self::Conflict(message),
            QueueError::RevisionConflict { current } => Self::RevisionConflict { current },
            QueueError::IdempotencyConflict(message) => Self::IdempotencyConflict(message),
            QueueError::Database(error) => Self::Database(error),
            QueueError::CorruptRow(_) => Self::CorruptRow,
            _ => Self::Internal("queue operation failed"),
        }
    }
}

impl From<crate::audit::AuditError> for BudgetError {
    fn from(error: crate::audit::AuditError) -> Self {
        match error {
            crate::audit::AuditError::Database(db) => Self::Database(db),
            _ => Self::Internal("budget audit write failed"),
        }
    }
}

/// Actor identity plus optional request context for budget audit rows.
#[derive(Debug, Clone)]
pub struct BudgetActor {
    /// Typed audit actor (user with optional PAT id, worker, or system).
    pub audit_actor: AuditActor,
    /// Queue/event actor used for task transitions and event rows.
    pub queue_actor: QueueActor,
    /// Optional HTTP request correlation context.
    pub request_context: Option<RequestContext>,
}

impl BudgetActor {
    /// Server/system actor for automatic gate, sweep and ledger actions.
    #[must_use]
    pub fn system() -> Self {
        Self {
            audit_actor: AuditActor::system(),
            queue_actor: QueueActor::System,
            request_context: None,
        }
    }

    /// Human/user actor for authenticated mutations, including PAT token id when present.
    #[must_use]
    pub fn user(
        account_id: Uuid,
        token_id: Option<Uuid>,
        context: Option<&RequestContext>,
    ) -> Self {
        let mut audit_actor = AuditActor::user(account_id);
        if let Some(token_id) = token_id {
            audit_actor = audit_actor.with_token_id(token_id);
        }
        Self {
            audit_actor,
            queue_actor: QueueActor::User(account_id),
            request_context: context.cloned(),
        }
    }
}

/// Records one budget audit row inside the caller's transaction, attaching request context.
pub(crate) async fn record_budget_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: &BudgetActor,
    action: &str,
    project_id: Uuid,
    target_type: &str,
    target_id: Uuid,
    metadata: Value,
) -> Result<(), BudgetError> {
    let mut record = AuditRecord::custom(actor.audit_actor.clone(), action)
        .with_project_id(project_id)
        .with_target_ref(target_type, target_id)
        .with_metadata(metadata);
    if let Some(context) = &actor.request_context {
        record = record.with_request_id(context.request_id);
        if let Some(ip_address) = context.ip_address.as_deref() {
            record = record.with_ip_address(ip_address);
        }
        if let Some(user_agent) = context.user_agent.as_deref() {
            record = record.with_user_agent(user_agent);
        }
    }
    AuditRepository::record_in_tx(tx, &record).await?;
    Ok(())
}

/// Appends one immutable project event inside the caller's transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn append_budget_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    actor: QueueActor,
    payload: Value,
    occurred_at: OffsetDateTime,
) -> Result<(), BudgetError> {
    let event = NewEvent::new(event_type, Some(project_id), actor, payload, occurred_at)
        .with_links(task_id, run_id, None);
    append_event_in_tx(tx, &event).await?;
    Ok(())
}

/// Converts a database timestamp into the canonical UTC wire timestamp.
pub(crate) fn timestamp_from_datetime(value: OffsetDateTime) -> Result<Timestamp, BudgetError> {
    let nanos = value.unix_timestamp_nanos();
    let millis =
        i64::try_from(nanos / 1_000_000).map_err(|_| BudgetError::Internal("timestamp"))?;
    Timestamp::from_unix_millis(millis).map_err(|_| BudgetError::Internal("timestamp range"))
}

/// Converts a canonical UTC wire timestamp into a database timestamp.
pub(crate) fn datetime_from_timestamp(value: Timestamp) -> Result<OffsetDateTime, BudgetError> {
    let nanos = i128::from(value.unix_millis())
        .checked_mul(1_000_000)
        .ok_or(BudgetError::Validation("Timestamp is out of range."))?;
    OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map_err(|_| BudgetError::Validation("Timestamp is out of range."))
}

/// Converts a Unix millisecond instant into a UTC database timestamp.
pub(crate) fn datetime_from_unix_millis(unix_millis: i64) -> Result<OffsetDateTime, BudgetError> {
    let nanos = i128::from(unix_millis)
        .checked_mul(1_000_000)
        .ok_or(BudgetError::Internal("timestamp"))?;
    OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .map_err(|_| BudgetError::Internal("timestamp range"))
}

/// Parses a `YYYY-MM-DD` UTC date string into a `time::Date`.
pub(crate) fn parse_bucket_date(value: &str) -> Result<time::Date, BudgetError> {
    let day = atrium_core::budget::BudgetDay::parse(value)
        .ok_or(BudgetError::Validation("Invalid bucket date."))?;
    time::Date::from_calendar_date(
        day.year,
        time::Month::try_from(day.month).map_err(|_| BudgetError::CorruptRow)?,
        day.day,
    )
    .map_err(|_| BudgetError::Validation("Invalid bucket date."))
}

/// Formats a database date as canonical `YYYY-MM-DD`.
pub(crate) fn format_bucket_date(value: time::Date) -> String {
    value.to_string()
}

/// Returns the UTC database date for an instant.
pub(crate) fn utc_date_of(value: OffsetDateTime) -> time::Date {
    value.to_offset(time::UtcOffset::UTC).date()
}

/// Builds a weak `ETag` value for a revision.
#[must_use]
pub fn etag_for_revision(revision: u64) -> String {
    weak_etag(revision)
}

/// Returns true when PostgreSQL reported a unique-constraint violation (`23505`).
#[must_use]
pub fn is_unique_violation(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.code().as_deref() == Some("23505"),
        _ => false,
    }
}
