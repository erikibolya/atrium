//! Append-only PostgreSQL audit repository.
//!
//! Every event is validated and redacted before it reaches `audit_events`. The schema enforces
//! immutability with triggers rejecting `UPDATE`, `DELETE` and `TRUNCATE`; this repository
//! intentionally exposes no mutation APIs.
//!
//! Transaction behavior: [`AuditRepository::record_in_tx`] writes through the caller's existing
//! transaction so a state mutation and its audit event commit or roll back atomically. If audit
//! insertion fails, the error is returned to the caller and the transaction must be rolled back;
//! security events are never silently dropped. Standalone events (for example a failed login with
//! no state mutation) use [`AuditRepository::record`] and propagate database errors likewise.
//! Error messages are fixed and never embed metadata, credentials or raw SQL parameter values.

use serde_json::Value;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use atrium_core::redaction::{RedactionConfig, bound_text, redact_json_value_with_config};

use crate::audit::logging::redact_log_message;
use crate::audit::model::{AuditActorType, AuditOutcome, AuditRecord};
use crate::audit::query::{
    AuditEventRow, AuditPage, AuditQuery, DEFAULT_AUDIT_LIMIT, MAX_AUDIT_LIMIT,
};

/// Maximum action key length accepted by the repository.
pub const MAX_ACTION_CHARS: usize = 200;
/// Maximum target kind length accepted by the repository.
pub const MAX_TARGET_TYPE_CHARS: usize = 100;
/// Maximum stored client IP field length after redaction.
pub const MAX_IP_ADDRESS_CHARS: usize = 128;
/// Maximum stored user-agent field length after redaction.
pub const MAX_USER_AGENT_CHARS: usize = 512;

const INSERT_AUDIT_EVENT_SQL: &str = concat!(
    "INSERT INTO audit_events (",
    "id, actor_type, actor_id, actor_account_id, actor_token_id, project_id, ",
    "action, target_type, target_id, outcome, request_id, metadata, ",
    "ip_address, user_agent",
    ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) ",
    "RETURNING id, seq, actor_type, actor_id, actor_account_id, actor_token_id, project_id, ",
    "action, target_type, target_id, outcome, request_id, metadata, ip_address, user_agent, ",
    "created_at"
);

const SELECT_AUDIT_EVENTS_SQL: &str = concat!(
    "SELECT id, seq, actor_type, actor_id, actor_account_id, actor_token_id, project_id, ",
    "action, target_type, target_id, outcome, request_id, metadata, ip_address, user_agent, ",
    "created_at FROM audit_events WHERE TRUE"
);

/// Errors returned by the audit repository.
///
/// Display output is fixed text: validation failures never echo input and database failures
/// never include metadata or bound values.
#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    /// The supplied record failed validation before persistence.
    #[error("invalid audit record: {0}")]
    InvalidRecord(&'static str),
    /// The supplied query failed validation.
    #[error("invalid audit query: {0}")]
    InvalidQuery(&'static str),
    /// A persisted row contained an unexpected enum value.
    #[error("stored audit event is malformed")]
    CorruptRow,
    /// PostgreSQL rejected or failed the operation.
    #[error("failed to access the audit log")]
    Database(#[source] sqlx::Error),
}

impl From<sqlx::Error> for AuditError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

struct PreparedRecord {
    actor_type: AuditActorType,
    actor_id: Option<Uuid>,
    actor_account_id: Option<Uuid>,
    actor_token_id: Option<Uuid>,
    project_id: Option<Uuid>,
    action: String,
    target_type: Option<String>,
    target_id: Option<Uuid>,
    outcome: AuditOutcome,
    request_id: Option<Uuid>,
    metadata: Value,
    ip_address: Option<String>,
    user_agent: Option<String>,
}

/// PostgreSQL-backed append-only audit repository.
#[derive(Debug, Clone)]
pub struct AuditRepository {
    pool: PgPool,
}

impl AuditRepository {
    /// Creates a repository over the shared connection pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Records a standalone audit event with the default redaction configuration.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when validation fails or PostgreSQL rejects the insert.
    pub async fn record(&self, record: &AuditRecord) -> Result<AuditEventRow, AuditError> {
        self.record_with_config(record, &RedactionConfig::default())
            .await
    }

    /// Records a standalone audit event with an explicit redaction configuration.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when validation fails or PostgreSQL rejects the insert.
    pub async fn record_with_config(
        &self,
        record: &AuditRecord,
        config: &RedactionConfig,
    ) -> Result<AuditEventRow, AuditError> {
        let prepared = prepare_record(record, config)?;
        let mut connection = self.pool.acquire().await?;
        insert_prepared(&mut connection, prepared).await
    }

    /// Records an audit event inside an existing transaction using default redaction.
    ///
    /// The insert participates in the transaction's commit/rollback; a failed insert aborts the
    /// transaction so callers cannot silently commit a state mutation without its audit event.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when validation fails or PostgreSQL rejects the insert.
    pub async fn record_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        record: &AuditRecord,
    ) -> Result<AuditEventRow, AuditError> {
        Self::record_in_tx_with_config(tx, record, &RedactionConfig::default()).await
    }

    /// Records an audit event inside an existing transaction with explicit redaction.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when validation fails or PostgreSQL rejects the insert.
    pub async fn record_in_tx_with_config(
        tx: &mut Transaction<'_, Postgres>,
        record: &AuditRecord,
        config: &RedactionConfig,
    ) -> Result<AuditEventRow, AuditError> {
        let prepared = prepare_record(record, config)?;
        insert_prepared(tx.as_mut(), prepared).await
    }

    /// Queries redacted audit events newest-first with optional filters and keyset pagination.
    ///
    /// This method performs no authorization; callers must enforce owner/admin read access
    /// through the authenticated principal before calling it.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError::InvalidQuery`] for an invalid limit or blank action filter, or
    /// [`AuditError::Database`] when PostgreSQL fails.
    pub async fn list(&self, query: &AuditQuery) -> Result<AuditPage, AuditError> {
        let limit = query.limit.unwrap_or(DEFAULT_AUDIT_LIMIT);
        if limit == 0 || limit > MAX_AUDIT_LIMIT {
            return Err(AuditError::InvalidQuery("limit must be between 1 and 200"));
        }
        if query
            .action
            .as_deref()
            .is_some_and(|action| action.trim().is_empty())
        {
            return Err(AuditError::InvalidQuery("action filter must not be blank"));
        }

        let mut builder = QueryBuilder::<Postgres>::new(SELECT_AUDIT_EVENTS_SQL);
        if let Some(project_id) = query.project_id {
            builder.push(" AND project_id = ").push_bind(project_id);
        }
        if let Some(actor_type) = query.actor_type {
            builder
                .push(" AND actor_type = ")
                .push_bind(actor_type.as_str());
        }
        if let Some(actor_id) = query.actor_id {
            builder.push(" AND actor_id = ").push_bind(actor_id);
        }
        if let Some(actor_account_id) = query.actor_account_id {
            builder
                .push(" AND actor_account_id = ")
                .push_bind(actor_account_id);
        }
        if let Some(actor_token_id) = query.actor_token_id {
            builder
                .push(" AND actor_token_id = ")
                .push_bind(actor_token_id);
        }
        if let Some(action) = query.action.as_deref() {
            builder.push(" AND action = ").push_bind(action);
        }
        if let Some(target_type) = query.target_type.as_deref() {
            builder.push(" AND target_type = ").push_bind(target_type);
        }
        if let Some(target_id) = query.target_id {
            builder.push(" AND target_id = ").push_bind(target_id);
        }
        if let Some(outcome) = query.outcome {
            builder.push(" AND outcome = ").push_bind(outcome.as_str());
        }
        if let Some(request_id) = query.request_id {
            builder.push(" AND request_id = ").push_bind(request_id);
        }
        if let Some(created_after) = query.created_after {
            builder.push(" AND created_at >= ").push_bind(created_after);
        }
        if let Some(created_before) = query.created_before {
            builder.push(" AND created_at < ").push_bind(created_before);
        }
        if let Some(before_seq) = query.before_seq {
            builder.push(" AND seq < ").push_bind(before_seq);
        }
        builder
            .push(" ORDER BY seq DESC LIMIT ")
            .push_bind(i64::from(limit) + 1);

        let mut connection = self.pool.acquire().await?;
        let rows = builder.build().fetch_all(&mut *connection).await?;
        let page_size =
            usize::try_from(limit).map_err(|_| AuditError::InvalidQuery("invalid limit"))?;
        let has_more = rows.len() > page_size;
        let mut events = Vec::with_capacity(rows.len().min(page_size));
        for row in rows.iter().take(page_size) {
            events.push(map_audit_row(row)?);
        }
        let next_before_seq = if has_more {
            events.last().map(|event| event.seq)
        } else {
            None
        };
        Ok(AuditPage {
            events,
            next_before_seq,
            has_more,
        })
    }
}

fn prepare_record(
    record: &AuditRecord,
    config: &RedactionConfig,
) -> Result<PreparedRecord, AuditError> {
    let raw_action = record.action().trim();
    if raw_action.is_empty() {
        return Err(AuditError::InvalidRecord(
            "action must be between 1 and 200 non-blank characters",
        ));
    }
    let action = config.redact_text(raw_action);
    if action.trim().is_empty() || action.chars().count() > MAX_ACTION_CHARS {
        return Err(AuditError::InvalidRecord(
            "action must be between 1 and 200 non-blank characters",
        ));
    }

    let (target_type, target_id) = match record.target() {
        Some(target) => {
            let target_type = config.redact_text(target.target_type().trim());
            if target_type.trim().is_empty() || target_type.chars().count() > MAX_TARGET_TYPE_CHARS
            {
                return Err(AuditError::InvalidRecord(
                    "target type must be between 1 and 100 non-blank characters",
                ));
            }
            (Some(target_type), Some(target.target_id()))
        }
        None => (None, None),
    };

    if !record.metadata().is_object() {
        return Err(AuditError::InvalidRecord("metadata must be a JSON object"));
    }
    let metadata = redact_json_value_with_config(record.metadata(), config);
    if !metadata.is_object() {
        return Err(AuditError::InvalidRecord("metadata must be a JSON object"));
    }

    let ip_address = record.ip_address().and_then(|raw| {
        let redacted = config.redact_text(raw.trim());
        let bounded = bound_text(&redacted, MAX_IP_ADDRESS_CHARS);
        (!bounded.is_empty()).then_some(bounded)
    });
    let user_agent = record.user_agent().and_then(|raw| {
        let redacted = config.redact_text(raw.trim());
        let bounded = bound_text(&redacted, MAX_USER_AGENT_CHARS);
        (!bounded.is_empty()).then_some(bounded)
    });

    let actor = record.actor();
    Ok(PreparedRecord {
        actor_type: actor.actor_type(),
        actor_id: actor.actor_id(),
        actor_account_id: actor.account_id(),
        actor_token_id: actor.token_id(),
        project_id: record.project_id(),
        action,
        target_type,
        target_id,
        outcome: record.outcome(),
        request_id: record.request_id(),
        metadata,
        ip_address,
        user_agent,
    })
}

async fn insert_prepared(
    connection: &mut PgConnection,
    prepared: PreparedRecord,
) -> Result<AuditEventRow, AuditError> {
    let id = Uuid::now_v7();
    let row = sqlx::query(INSERT_AUDIT_EVENT_SQL)
        .bind(id)
        .bind(prepared.actor_type.as_str())
        .bind(prepared.actor_id)
        .bind(prepared.actor_account_id)
        .bind(prepared.actor_token_id)
        .bind(prepared.project_id)
        .bind(prepared.action)
        .bind(prepared.target_type)
        .bind(prepared.target_id)
        .bind(prepared.outcome.as_str())
        .bind(prepared.request_id)
        .bind(Json(prepared.metadata))
        .bind(prepared.ip_address)
        .bind(prepared.user_agent)
        .fetch_one(connection)
        .await
        .map_err(|error| {
            // Log only a redacted error summary; never log the audit record or metadata.
            let safe_error = redact_log_message(&error.to_string());
            tracing::error!(
                %safe_error,
                "audit event insert failed; caller must treat the security event as undelivered"
            );
            AuditError::Database(error)
        })?;
    map_audit_row(&row)
}

fn map_audit_row(row: &PgRow) -> Result<AuditEventRow, AuditError> {
    let actor_type_raw: String = row.try_get("actor_type")?;
    let actor_type = AuditActorType::parse(&actor_type_raw).ok_or(AuditError::CorruptRow)?;
    let outcome_raw: String = row.try_get("outcome")?;
    let outcome = AuditOutcome::parse(&outcome_raw).ok_or(AuditError::CorruptRow)?;
    let metadata: Json<Value> = row.try_get("metadata")?;
    Ok(AuditEventRow {
        id: row.try_get("id")?,
        seq: row.try_get("seq")?,
        actor_type,
        actor_id: row.try_get("actor_id")?,
        actor_account_id: row.try_get("actor_account_id")?,
        actor_token_id: row.try_get("actor_token_id")?,
        project_id: row.try_get("project_id")?,
        action: row.try_get("action")?,
        target_type: row.try_get("target_type")?,
        target_id: row.try_get("target_id")?,
        outcome,
        request_id: row.try_get("request_id")?,
        metadata: metadata.0,
        ip_address: row.try_get("ip_address")?,
        user_agent: row.try_get("user_agent")?,
        created_at: row.try_get::<OffsetDateTime, _>("created_at")?,
    })
}
