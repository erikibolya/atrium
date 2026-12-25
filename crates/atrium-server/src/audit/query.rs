//! Audit log read models and filter/pagination parameters.
//!
//! The repository API is authorization-agnostic: handlers must authenticate the principal and
//! enforce owner/admin access (through the P1-02/P1-04 auth extractor and `AccessPolicy`) before
//! calling [`crate::audit::repository::AuditRepository::list`].

use serde::Serialize;
use serde::ser::SerializeStruct;
use serde_json::Value;
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::audit::model::{AuditActorType, AuditOutcome};

/// Default page size for audit log queries.
pub const DEFAULT_AUDIT_LIMIT: u32 = 50;
/// Maximum page size accepted by audit log queries.
pub const MAX_AUDIT_LIMIT: u32 = 200;

/// Filter and pagination parameters for reading the append-only audit log.
///
/// Results are ordered newest-first by the monotonic `seq` column. Pass the previous page's
/// `next_before_seq` as `before_seq` to fetch the next page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditQuery {
    /// Restrict to events associated with this project.
    pub project_id: Option<Uuid>,
    /// Restrict to an actor kind (`user`, `agent`, `worker`, `system`, `anonymous`).
    pub actor_type: Option<AuditActorType>,
    /// Restrict to an actor entity id.
    pub actor_id: Option<Uuid>,
    /// Restrict to the owning account id.
    pub actor_account_id: Option<Uuid>,
    /// Restrict to the token id used for authentication.
    pub actor_token_id: Option<Uuid>,
    /// Restrict to an exact action key.
    pub action: Option<String>,
    /// Restrict to a target kind.
    pub target_type: Option<String>,
    /// Restrict to a target entity id.
    pub target_id: Option<Uuid>,
    /// Restrict to an outcome.
    pub outcome: Option<AuditOutcome>,
    /// Restrict to events correlated with this request id.
    pub request_id: Option<Uuid>,
    /// Inclusive lower bound (`created_at >= created_after`).
    pub created_after: Option<OffsetDateTime>,
    /// Exclusive upper bound (`created_at < created_before`).
    pub created_before: Option<OffsetDateTime>,
    /// Keyset cursor: only events with `seq < before_seq`.
    pub before_seq: Option<i64>,
    /// Page size (default 50, maximum 200).
    pub limit: Option<u32>,
}

impl AuditQuery {
    /// Creates an empty query with default paging.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// One persisted, already-redacted audit event.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEventRow {
    /// Audit event `UUIDv7` identifier.
    pub id: Uuid,
    /// Monotonic ordering sequence assigned by PostgreSQL.
    pub seq: i64,
    /// Actor kind.
    pub actor_type: AuditActorType,
    /// Actor entity id.
    pub actor_id: Option<Uuid>,
    /// Owning account id.
    pub actor_account_id: Option<Uuid>,
    /// Authentication token id (never the token secret).
    pub actor_token_id: Option<Uuid>,
    /// Project id, when project-scoped.
    pub project_id: Option<Uuid>,
    /// Action catalog key or additive custom key.
    pub action: String,
    /// Target kind.
    pub target_type: Option<String>,
    /// Target entity id.
    pub target_id: Option<Uuid>,
    /// Outcome.
    pub outcome: AuditOutcome,
    /// Request correlation id, when recorded.
    pub request_id: Option<Uuid>,
    /// Redacted metadata object.
    pub metadata: Value,
    /// Redacted client IP address or coarse client marker.
    pub ip_address: Option<String>,
    /// Redacted client user agent.
    pub user_agent: Option<String>,
    /// Persistence timestamp in UTC.
    pub created_at: OffsetDateTime,
}

impl Serialize for AuditEventRow {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut state = serializer.serialize_struct("AuditEventRow", 16)?;
        state.serialize_field("id", &self.id.to_string())?;
        state.serialize_field("seq", &self.seq)?;
        state.serialize_field("actor_type", self.actor_type.as_str())?;
        state.serialize_field("actor_id", &self.actor_id.map(|id| id.to_string()))?;
        state.serialize_field(
            "actor_account_id",
            &self.actor_account_id.map(|id| id.to_string()),
        )?;
        state.serialize_field(
            "actor_token_id",
            &self.actor_token_id.map(|id| id.to_string()),
        )?;
        state.serialize_field("project_id", &self.project_id.map(|id| id.to_string()))?;
        state.serialize_field("action", &self.action)?;
        state.serialize_field("target_type", &self.target_type)?;
        state.serialize_field("target_id", &self.target_id.map(|id| id.to_string()))?;
        state.serialize_field("outcome", self.outcome.as_str())?;
        state.serialize_field("request_id", &self.request_id.map(|id| id.to_string()))?;
        state.serialize_field("metadata", &self.metadata)?;
        state.serialize_field("ip_address", &self.ip_address)?;
        state.serialize_field("user_agent", &self.user_agent)?;
        state.serialize_field("created_at", &format_timestamp(self.created_at))?;
        state.end()
    }
}

/// One page of audit events in newest-first order.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditPage {
    /// Events in this page (redacted).
    pub events: Vec<AuditEventRow>,
    /// Keyset cursor for the next page (`seq` of the last returned event) when `has_more` is true.
    pub next_before_seq: Option<i64>,
    /// True when at least one more event exists after this page.
    pub has_more: bool,
}

fn format_timestamp(timestamp: OffsetDateTime) -> String {
    let utc = timestamp.to_offset(UtcOffset::UTC);
    let month = u8::from(utc.month());
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        utc.year(),
        month,
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second(),
        utc.millisecond()
    )
}
