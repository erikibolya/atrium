//! Persisted knowledge document/history records, row mapping and service error types.

use atrium_contracts::common::{ActorRef, Metadata};
use atrium_contracts::ids::{AccountId, KnowledgeDocumentId, ProjectId};
use atrium_contracts::knowledge::{
    KnowledgeCitation, KnowledgeCitationKind, KnowledgeCurationView, KnowledgeDocumentOrigin,
    KnowledgeDocumentStatus, KnowledgeDocumentView, KnowledgeHistoryAction,
    KnowledgeHistoryEntryView, KnowledgeScope,
};
use atrium_contracts::time::Timestamp;
use atrium_core::knowledge::{
    DocumentStatus, KnowledgeCitation as CoreCitation, KnowledgeError, KnowledgeScope as CoreScope,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

/// Column list for `SELECT`/`RETURNING` of knowledge document rows.
pub(crate) const DOCUMENT_COLUMNS: &str = concat!(
    "id, project_id, stable_key, scope, role_key, team_id, status, origin, title, summary, body, ",
    "citations, content_bytes, content_hash, caps, version, supersedes_id, superseded_by, ",
    "created_by, approved_by, approved_at, rejected_by, rejected_at, decision_note, ",
    "curation_provenance, curation_idempotency_key, revision, tags, pinned, archived_at, ",
    "disabled_at, review_after, updated_by, source_run_id, source_design_decision_id, ",
    "created_at, updated_at"
);

/// Column list for history rows.
pub(crate) const HISTORY_COLUMNS: &str = concat!(
    "id, document_id, project_id, action, status_after, version, actor_type, actor_id, ",
    "actor_account_id, provenance, supersedes_id, superseded_by, note, created_at"
);

/// Errors returned by the knowledge proposal/approval service.
#[derive(Debug, thiserror::Error)]
pub enum KnowledgeServiceError {
    /// One or more pure core validation errors (messages never contain secrets).
    #[error("knowledge validation failed")]
    Validation(Vec<KnowledgeError>),
    /// A single core validation/lifecycle error.
    #[error("{0}")]
    Core(KnowledgeError),
    /// The project or document does not exist in the accessible project.
    #[error("knowledge resource not found")]
    NotFound,
    /// Domain state conflict (for example approving a non-proposed document).
    #[error("{0}")]
    Conflict(&'static str),
    /// Activation would drop or truncate guidance for an affected role.
    #[error("The active rules for this audience no longer fit. Shorten or disable a rule first.")]
    RuleCapacity,
    /// The project is archived and read-only.
    #[error("project is archived and read-only")]
    Archived,
    /// Optimistic concurrency revision mismatch.
    #[error("revision conflict")]
    RevisionConflict {
        /// Current persisted revision.
        current: u64,
    },
    /// Idempotency key reused with a different request payload.
    #[error("idempotency key was reused with a different request")]
    IdempotencyConflict,
    /// A stored row was malformed.
    #[error("stored knowledge row is malformed")]
    CorruptRow(&'static str),
    /// PostgreSQL rejected or failed an operation.
    #[error("failed to access knowledge data")]
    Database(#[source] sqlx::Error),
    /// Unexpected internal failure with fixed message.
    #[error("internal knowledge error: {0}")]
    Internal(&'static str),
}

impl From<sqlx::Error> for KnowledgeServiceError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<KnowledgeError> for KnowledgeServiceError {
    fn from(error: KnowledgeError) -> Self {
        Self::Core(error)
    }
}

/// Typed errors returned by the trusted server-internal curator service.
#[derive(Debug, thiserror::Error)]
pub enum CuratorError {
    /// Curator input failed allowlist, cap, citation or secret validation.
    #[error("curator knowledge validation failed")]
    Validation(Vec<KnowledgeError>),
    /// Project does not exist.
    #[error("project not found")]
    NotFound,
    /// Project is archived and read-only.
    #[error("project is archived and read-only")]
    Archived,
    /// Curator idempotency key reused with different content or target.
    #[error("curator idempotency key conflict")]
    IdempotencyConflict,
    /// Curator idempotency key was malformed.
    #[error("invalid curator idempotency key")]
    InvalidIdempotencyKey,
    /// Stored row was malformed.
    #[error("stored knowledge row is malformed")]
    CorruptRow(&'static str),
    /// PostgreSQL operation failed.
    #[error("failed to access knowledge data")]
    Database(#[source] sqlx::Error),
    /// Unexpected internal failure.
    #[error("internal curator error: {0}")]
    Internal(&'static str),
}

impl From<sqlx::Error> for CuratorError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<KnowledgeServiceError> for CuratorError {
    fn from(error: KnowledgeServiceError) -> Self {
        match error {
            KnowledgeServiceError::Database(error) => Self::Database(error),
            KnowledgeServiceError::CorruptRow(context) => Self::CorruptRow(context),
            KnowledgeServiceError::Validation(errors) => Self::Validation(errors),
            KnowledgeServiceError::Internal(context) => Self::Internal(context),
            _ => Self::Internal("knowledge service error"),
        }
    }
}

/// Persisted knowledge document/version row.
#[derive(Debug, Clone)]
pub struct KnowledgeDocumentRecord {
    /// Document UUID.
    pub id: Uuid,
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Optional stable key.
    pub stable_key: Option<String>,
    /// Core scope.
    pub scope: CoreScope,
    /// Role key for role scope.
    pub role_key: Option<String>,
    /// Optional team scope (None = project-wide).
    pub team_id: Option<Uuid>,
    /// Source run when extracted from run evidence.
    pub source_run_id: Option<Uuid>,
    /// Source design decision when proposed from design approval.
    pub source_design_decision_id: Option<Uuid>,
    /// Core lifecycle status.
    pub status: DocumentStatus,
    /// Origin (`proposal` or `curator`).
    pub origin: String,
    /// Title.
    pub title: String,
    /// Optional summary.
    pub summary: Option<String>,
    /// Body.
    pub body: String,
    /// Typed citations.
    pub citations: Vec<CoreCitation>,
    /// Content bytes (title + summary + body).
    pub content_bytes: u64,
    /// Canonical content hash.
    pub content_hash: String,
    /// Caps metadata snapshot recorded at write time.
    pub caps: Value,
    /// Version within a stable-key chain.
    pub version: u32,
    /// Superseded predecessor version id.
    pub supersedes_id: Option<Uuid>,
    /// Replacement version id once superseded.
    pub superseded_by: Option<Uuid>,
    /// Proposing account (absent for curated rows).
    pub created_by: Option<Uuid>,
    /// Human approver account.
    pub approved_by: Option<Uuid>,
    /// Approval timestamp.
    pub approved_at: Option<OffsetDateTime>,
    /// Rejecting account.
    pub rejected_by: Option<Uuid>,
    /// Rejection timestamp.
    pub rejected_at: Option<OffsetDateTime>,
    /// Decision note.
    pub decision_note: Option<String>,
    /// Curator provenance object.
    pub curation_provenance: Option<Value>,
    /// Curator idempotency key.
    pub curation_idempotency_key: Option<String>,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Curation tags (bounded string list).
    pub tags: Vec<String>,
    /// Pinned flag for curation ordering.
    pub pinned: bool,
    /// Archive timestamp (hidden from active/prompt reads).
    pub archived_at: Option<OffsetDateTime>,
    /// Disable timestamp (hidden from active/prompt reads).
    pub disabled_at: Option<OffsetDateTime>,
    /// Optional next-review timestamp.
    pub review_after: Option<OffsetDateTime>,
    /// Last editor account.
    pub updated_by: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Update timestamp.
    pub updated_at: OffsetDateTime,
}

impl KnowledgeDocumentRecord {
    /// Converts the persisted row into the additive extended document view (base fields plus
    /// curation tags/pin/archive/disable/review metadata).
    ///
    /// # Errors
    ///
    /// Returns an internal/corrupt-row error when stored enum values or pointers are malformed.
    pub fn to_ext_view(&self) -> Result<KnowledgeDocumentExtView, KnowledgeServiceError> {
        let base = self.to_view()?;
        Ok(KnowledgeDocumentExtView {
            base,
            tags: self.tags.clone(),
            pinned: self.pinned,
            archived_at: self.archived_at.map(wire_timestamp).transpose()?,
            disabled_at: self.disabled_at.map(wire_timestamp).transpose()?,
            review_after: self.review_after.map(wire_timestamp).transpose()?,
        })
    }

    /// Converts the persisted row into the wire document view.
    ///
    /// # Errors
    ///
    /// Returns an internal/corrupt-row error when stored enum values or pointers are malformed.
    pub fn to_view(&self) -> Result<KnowledgeDocumentView, KnowledgeServiceError> {
        let origin = KnowledgeDocumentOrigin::parse(&self.origin)
            .ok_or(KnowledgeServiceError::CorruptRow("document origin"))?;
        let curation = self
            .curation_provenance
            .as_ref()
            .map(|value| {
                serde_json::from_value::<KnowledgeCurationView>(value.clone())
                    .map_err(|_| KnowledgeServiceError::CorruptRow("curation provenance"))
            })
            .transpose()?;
        Ok(KnowledgeDocumentView {
            id: KnowledgeDocumentId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            stable_key: self.stable_key.clone(),
            scope: wire_scope(self.scope),
            role_key: self.role_key.clone(),
            team_id: self.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
            source_run_id: self
                .source_run_id
                .map(atrium_contracts::ids::RunId::from_uuid),
            source_design_decision_id: self
                .source_design_decision_id
                .map(atrium_contracts::ids::DesignDecisionId::from_uuid),
            status: KnowledgeDocumentStatus::from(self.status),
            origin,
            title: self.title.clone(),
            summary: self.summary.clone(),
            body: self.body.clone(),
            citations: self.citations.iter().cloned().map(wire_citation).collect(),
            content_bytes: self.content_bytes,
            version: self.version,
            supersedes_id: self.supersedes_id.map(KnowledgeDocumentId::from_uuid),
            superseded_by: self.superseded_by.map(KnowledgeDocumentId::from_uuid),
            created_by: self.created_by.map(AccountId::from_uuid),
            approved_by: self.approved_by.map(AccountId::from_uuid),
            approved_at: self.approved_at.map(wire_timestamp).transpose()?,
            rejected_by: self.rejected_by.map(AccountId::from_uuid),
            rejected_at: self.rejected_at.map(wire_timestamp).transpose()?,
            decision_note: self.decision_note.clone(),
            curation,
            revision: self.revision,
            created_at: wire_timestamp(self.created_at)?,
            updated_at: wire_timestamp(self.updated_at)?,
        })
    }
}

/// Extended knowledge document view (contract base fields plus curation metadata).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeDocumentExtView {
    /// Base contract document view fields.
    #[serde(flatten)]
    pub base: KnowledgeDocumentView,
    /// Curation tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Pinned flag for curation ordering.
    #[serde(default)]
    pub pinned: bool,
    /// Archive timestamp when archived.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<Timestamp>,
    /// Disable timestamp when disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_at: Option<Timestamp>,
    /// Optional next-review timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_after: Option<Timestamp>,
}

/// Persisted immutable history row.
#[derive(Debug, Clone)]
pub struct KnowledgeHistoryRecord {
    /// History row UUID.
    pub id: Uuid,
    /// Document UUID.
    pub document_id: Uuid,
    /// Project UUID.
    pub project_id: Uuid,
    /// Action key.
    pub action: String,
    /// Status after the transition.
    pub status_after: String,
    /// Version after the transition.
    pub version: u32,
    /// Actor type (`user` or `system`).
    pub actor_type: String,
    /// Actor identifier string.
    pub actor_id: String,
    /// Human account id for user actors.
    pub actor_account_id: Option<Uuid>,
    /// Non-secret provenance metadata.
    pub provenance: Value,
    /// Predecessor version id.
    pub supersedes_id: Option<Uuid>,
    /// Replacement version id.
    pub superseded_by: Option<Uuid>,
    /// Optional human note.
    pub note: Option<String>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

impl KnowledgeHistoryRecord {
    /// Converts the persisted row into the wire history entry view.
    ///
    /// # Errors
    ///
    /// Returns an internal/corrupt-row error when stored enum values are malformed.
    pub fn to_view(&self) -> Result<KnowledgeHistoryEntryView, KnowledgeServiceError> {
        let action = KnowledgeHistoryAction::parse(&self.action)
            .ok_or(KnowledgeServiceError::CorruptRow("history action"))?;
        let status_after = DocumentStatus::parse(&self.status_after)
            .map(KnowledgeDocumentStatus::from)
            .ok_or(KnowledgeServiceError::CorruptRow("history status"))?;
        let actor = match self.actor_type.as_str() {
            "user" => ActorRef::user(self.actor_id.clone()),
            "system" => ActorRef::system(self.actor_id.clone()),
            _ => return Err(KnowledgeServiceError::CorruptRow("history actor type")),
        };
        let provenance = match &self.provenance {
            Value::Object(map) if !map.is_empty() => Some(Metadata::from(map.clone())),
            Value::Object(_) => None,
            _ => return Err(KnowledgeServiceError::CorruptRow("history provenance")),
        };
        Ok(KnowledgeHistoryEntryView {
            action,
            status_after,
            version: self.version,
            actor,
            provenance,
            supersedes_id: self.supersedes_id.map(KnowledgeDocumentId::from_uuid),
            superseded_by: self.superseded_by.map(KnowledgeDocumentId::from_uuid),
            note: self.note.clone(),
            created_at: wire_timestamp(self.created_at)?,
        })
    }
}

/// Maps a persisted `knowledge_documents` row.
///
/// # Errors
///
/// Returns a database or corrupt-row service error.
pub(crate) fn map_document_row(
    row: &PgRow,
) -> Result<KnowledgeDocumentRecord, KnowledgeServiceError> {
    let scope_raw: String = row.try_get("scope")?;
    let scope =
        CoreScope::parse(&scope_raw).ok_or(KnowledgeServiceError::CorruptRow("document scope"))?;
    let status_raw: String = row.try_get("status")?;
    let status = DocumentStatus::parse(&status_raw)
        .ok_or(KnowledgeServiceError::CorruptRow("document status"))?;
    let citations_value: Json<Value> = row.try_get("citations")?;
    let citations: Vec<CoreCitation> = serde_json::from_value(citations_value.0)
        .map_err(|_| KnowledgeServiceError::CorruptRow("document citations"))?;
    let caps: Json<Value> = row.try_get("caps")?;
    let curation_provenance: Option<Json<Value>> = row.try_get("curation_provenance")?;
    let content_bytes: i32 = row.try_get("content_bytes")?;
    let version: i32 = row.try_get("version")?;
    let revision: i64 = row.try_get("revision")?;
    let tags_value: Json<Value> = row.try_get("tags")?;
    let tags = match tags_value.0 {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => return Err(KnowledgeServiceError::CorruptRow("document tags")),
    };
    Ok(KnowledgeDocumentRecord {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        stable_key: row.try_get("stable_key")?,
        scope,
        role_key: row.try_get("role_key")?,
        team_id: row.try_get("team_id")?,
        source_run_id: row.try_get("source_run_id")?,
        source_design_decision_id: row.try_get("source_design_decision_id")?,
        status,
        origin: row.try_get("origin")?,
        title: row.try_get("title")?,
        summary: row.try_get("summary")?,
        body: row.try_get("body")?,
        citations,
        content_bytes: u64::try_from(content_bytes)
            .map_err(|_| KnowledgeServiceError::CorruptRow("document content_bytes"))?,
        content_hash: row.try_get("content_hash")?,
        caps: caps.0,
        version: u32::try_from(version)
            .map_err(|_| KnowledgeServiceError::CorruptRow("document version"))?,
        supersedes_id: row.try_get("supersedes_id")?,
        superseded_by: row.try_get("superseded_by")?,
        created_by: row.try_get("created_by")?,
        approved_by: row.try_get("approved_by")?,
        approved_at: row.try_get("approved_at")?,
        rejected_by: row.try_get("rejected_by")?,
        rejected_at: row.try_get("rejected_at")?,
        decision_note: row.try_get("decision_note")?,
        curation_provenance: curation_provenance.map(|value| value.0),
        curation_idempotency_key: row.try_get("curation_idempotency_key")?,
        revision: u64::try_from(revision)
            .map_err(|_| KnowledgeServiceError::CorruptRow("document revision"))?,
        tags,
        pinned: row.try_get("pinned")?,
        archived_at: row.try_get("archived_at")?,
        disabled_at: row.try_get("disabled_at")?,
        review_after: row.try_get("review_after")?,
        updated_by: row.try_get("updated_by")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Maps a persisted `knowledge_document_history` row.
///
/// # Errors
///
/// Returns a database or corrupt-row service error.
pub(crate) fn map_history_row(
    row: &PgRow,
) -> Result<KnowledgeHistoryRecord, KnowledgeServiceError> {
    let provenance: Json<Value> = row.try_get("provenance")?;
    let version: i32 = row.try_get("version")?;
    Ok(KnowledgeHistoryRecord {
        id: row.try_get("id")?,
        document_id: row.try_get("document_id")?,
        project_id: row.try_get("project_id")?,
        action: row.try_get("action")?,
        status_after: row.try_get("status_after")?,
        version: u32::try_from(version)
            .map_err(|_| KnowledgeServiceError::CorruptRow("history version"))?,
        actor_type: row.try_get("actor_type")?,
        actor_id: row.try_get("actor_id")?,
        actor_account_id: row.try_get("actor_account_id")?,
        provenance: provenance.0,
        supersedes_id: row.try_get("supersedes_id")?,
        superseded_by: row.try_get("superseded_by")?,
        note: row.try_get("note")?,
        created_at: row.try_get("created_at")?,
    })
}

/// Converts a database timestamp to the canonical wire timestamp.
pub(crate) fn wire_timestamp(value: OffsetDateTime) -> Result<Timestamp, KnowledgeServiceError> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| KnowledgeServiceError::Internal("timestamp conversion"))?;
    Timestamp::from_unix_millis(millis)
        .map_err(|_| KnowledgeServiceError::Internal("timestamp conversion"))
}

/// Converts a core scope to the shared wire scope.
pub(crate) fn wire_scope(scope: CoreScope) -> KnowledgeScope {
    KnowledgeScope::from(scope)
}

/// Converts a core citation to the wire citation.
pub(crate) fn wire_citation(citation: CoreCitation) -> KnowledgeCitation {
    KnowledgeCitation {
        kind: KnowledgeCitationKind::from(citation.kind),
        reference: citation.reference,
        label: citation.label,
    }
}

/// Returns the database stored caps metadata snapshot.
#[must_use]
pub(crate) fn caps_metadata() -> Value {
    use atrium_core::knowledge::{
        DEFAULT_MAX_BODY_BYTES, DEFAULT_MAX_CITATION_LABEL_BYTES,
        DEFAULT_MAX_CITATION_REFERENCE_BYTES, DEFAULT_MAX_CITATIONS, DEFAULT_MAX_DOCUMENT_BYTES,
        DEFAULT_MAX_SUMMARY_BYTES, DEFAULT_MAX_TITLE_BYTES,
    };
    serde_json::json!({
        "max_title_bytes": DEFAULT_MAX_TITLE_BYTES,
        "max_summary_bytes": DEFAULT_MAX_SUMMARY_BYTES,
        "max_body_bytes": DEFAULT_MAX_BODY_BYTES,
        "max_document_bytes": DEFAULT_MAX_DOCUMENT_BYTES,
        "max_citations": DEFAULT_MAX_CITATIONS,
        "max_citation_reference_bytes": DEFAULT_MAX_CITATION_REFERENCE_BYTES,
        "max_citation_label_bytes": DEFAULT_MAX_CITATION_LABEL_BYTES,
    })
}
