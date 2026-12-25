//! Proposal, approval, rejection, list/get and history services for project/role knowledge.
//!
//! Every mutation runs in one PostgreSQL transaction with its immutable history row, realtime
//! event, audit row and optional idempotency response cache. Project rows are locked to serialize
//! approvals/curator writes and the partial unique index on active stable keys backs the
//! "one active version per stable key" invariant.

use atrium_contracts::knowledge::KnowledgeDocumentView;
use atrium_core::knowledge::{
    DocumentStatus, KnowledgeCaps, KnowledgeDocumentDraft, KnowledgeDocumentSnapshot,
    KnowledgeScope as CoreScope, TransitionActor, authorize_transition, validate_decision_note,
    validate_proposal_draft,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::audit::{AuditActor, AuditOutcome, AuditRecord, AuditRepository};
use crate::knowledge::model::{
    DOCUMENT_COLUMNS, HISTORY_COLUMNS, KnowledgeDocumentRecord, KnowledgeHistoryRecord,
    KnowledgeServiceError, caps_metadata, map_document_row, map_history_row,
};
use crate::queue::tx::{NewEvent, append_event_in_tx};
use crate::queue::{QueueActor, QueueError};

const KNOWLEDGE_IDEMPOTENCY_TTL: Duration = Duration::hours(24);
const MAX_IDEMPOTENCY_KEY_CHARS: usize = 200;

/// Idempotency context for a knowledge mutation.
#[derive(Debug, Clone)]
pub struct IdempotencyContext {
    /// Actor-scoped key prefix (`user:<uuid>` or a token-scoped stable actor id).
    pub actor_key: String,
    /// Canonical route/method scope string.
    pub route: String,
    /// Request `Idempotency-Key` value.
    pub key: String,
    /// Canonical `sha256:<hex>` fingerprint of the request payload.
    pub request_hash: String,
}

/// Outcome of a knowledge write, either newly applied or replayed from the idempotency cache.
#[derive(Debug)]
pub enum WriteOutcome<T> {
    /// The mutation was applied in this call.
    Applied(T),
    /// The first successful response for this actor/route/key is replayed verbatim.
    Replayed {
        /// Cached HTTP status code.
        status: u16,
        /// Cached JSON response body.
        body: Value,
    },
}

/// Request correlation metadata attached to knowledge audit rows.
#[derive(Debug, Clone, Default)]
pub struct KnowledgeRequestMeta {
    /// Request correlation id.
    pub request_id: Option<Uuid>,
    /// Trusted peer IP address string, if available.
    pub ip_address: Option<String>,
    /// Bounded client user agent string, if available.
    pub user_agent: Option<String>,
}

impl KnowledgeRequestMeta {
    fn apply(&self, mut record: AuditRecord) -> AuditRecord {
        if let Some(request_id) = self.request_id {
            record = record.with_request_id(request_id);
        }
        if let Some(ip_address) = self.ip_address.as_deref() {
            record = record.with_ip_address(ip_address);
        }
        if let Some(user_agent) = self.user_agent.as_deref() {
            record = record.with_user_agent(user_agent);
        }
        record
    }
}

/// Context for a knowledge proposal write.
#[derive(Debug, Clone)]
pub struct ProposalContext {
    /// Owning project.
    pub project_id: Uuid,
    /// Proposing account.
    pub account_id: Uuid,
    /// PAT metadata id when authenticated with a PAT (recorded on audit, never the secret).
    pub token_id: Option<Uuid>,
    /// Explicit server time.
    pub now: OffsetDateTime,
    /// Optional idempotency cache context.
    pub idempotency: Option<IdempotencyContext>,
    /// Request correlation metadata for audit rows.
    pub request_meta: KnowledgeRequestMeta,
}

/// Context for a human approve/reject decision.
#[derive(Debug, Clone)]
pub struct DecisionContext {
    /// Owning project.
    pub project_id: Uuid,
    /// Document id.
    pub document_id: Uuid,
    /// Deciding account.
    pub account_id: Uuid,
    /// Explicit server time.
    pub now: OffsetDateTime,
    /// Optional expected revision from the body.
    pub expected_revision: Option<u64>,
    /// Optional expected revision from `If-Match`.
    pub if_match: Option<u64>,
    /// Optional bounded decision note.
    pub note: Option<String>,
    /// Optional idempotency cache context.
    pub idempotency: Option<IdempotencyContext>,
    /// Request correlation metadata for audit rows.
    pub request_meta: KnowledgeRequestMeta,
}

/// Keyset position for knowledge list pagination (`created_at DESC, id DESC`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnowledgeKeysetPosition {
    /// Cursor creation timestamp.
    pub created_at: OffsetDateTime,
    /// Cursor document id.
    pub id: Uuid,
}

/// List filter for knowledge documents.
#[derive(Debug, Clone)]
pub struct ListKnowledgeFilter {
    /// Owning project.
    pub project_id: Uuid,
    /// Requesting account id.
    pub account_id: Uuid,
    /// True for project managers and global owner/admin (sees all proposed/rejected rows).
    pub manager_view: bool,
    /// Status filters; empty means active only.
    pub statuses: Vec<DocumentStatus>,
    /// Optional scope filter.
    pub scope: Option<CoreScope>,
    /// Optional role key filter.
    pub role_key: Option<String>,
    /// Optional team scope filter.
    pub team_id: Option<Uuid>,
    /// Optional exact stable key filter.
    pub stable_key: Option<String>,
    /// Page size (1..=200).
    pub limit: u32,
    /// Optional keyset cursor.
    pub cursor: Option<KnowledgeKeysetPosition>,
}

/// Extra curation filters applied additively by `list_with_extra`.
#[derive(Debug, Clone, Default)]
pub struct ListKnowledgeExtra {
    /// Assigned teams. Active project guidance remains shared; pending,
    /// superseded, disabled and archived versions require a matching grant.
    pub allowed_team_ids: Option<Vec<Uuid>>,
    /// Case-insensitive substring search over title/summary/body.
    pub query: Option<String>,
    /// Filter by pinned flag.
    pub pinned: Option<bool>,
    /// Filter to entries whose `review_after` is set and <= this timestamp.
    pub review_after: Option<OffsetDateTime>,
    /// Include archived/disabled rows (excluded by default).
    pub include_archived: bool,
}

/// One page of knowledge document records.
#[derive(Debug)]
pub struct KnowledgeListResult {
    /// Page records.
    pub items: Vec<KnowledgeDocumentRecord>,
    /// Next keyset position when more rows exist.
    pub next_cursor: Option<KnowledgeKeysetPosition>,
}

/// Version chain and immutable history result.
#[derive(Debug)]
pub struct KnowledgeHistoryResult {
    /// Requested document record.
    pub document: KnowledgeDocumentRecord,
    /// Visible versions in the supersede chain, oldest first.
    pub versions: Vec<KnowledgeDocumentRecord>,
    /// Immutable history rows, oldest first.
    pub history: Vec<KnowledgeHistoryRecord>,
}

/// PostgreSQL-backed knowledge proposal/approval service.
#[derive(Debug, Clone)]
pub struct KnowledgeService {
    pool: PgPool,
}

impl KnowledgeService {
    /// Creates a service over the shared connection pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Creates a `Proposed` knowledge document (never active) with validation, secret scanning,
    /// history, event and audit rows in one transaction.
    ///
    /// # Errors
    ///
    /// Returns validation errors (caps/citations/secrets/reserved keys), archived conflicts,
    /// revision/idempotency conflicts or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn propose(
        &self,
        context: &ProposalContext,
        draft: &KnowledgeDocumentDraft,
    ) -> Result<WriteOutcome<KnowledgeDocumentView>, KnowledgeServiceError> {
        self.propose_with_team(context, draft, None).await
    }

    /// Proposes a document optionally scoped to one project team.
    ///
    /// # Errors
    ///
    /// Same validation/conflict/database errors as [`Self::propose`].
    #[allow(clippy::too_many_lines)]
    pub async fn propose_with_team(
        &self,
        context: &ProposalContext,
        draft: &KnowledgeDocumentDraft,
        team_id: Option<Uuid>,
    ) -> Result<WriteOutcome<KnowledgeDocumentView>, KnowledgeServiceError> {
        let validated = validate_proposal_draft(draft, &KnowledgeCaps::default())
            .map_err(KnowledgeServiceError::Validation)?;
        let mut tx = self.pool.begin().await?;
        lock_project_for_write(&mut tx, context.project_id).await?;
        if let Some(team_id) = team_id {
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM teams WHERE id = $1 AND project_id = $2 \
                 AND archived_at IS NULL)",
            )
            .bind(team_id)
            .bind(context.project_id)
            .fetch_one(tx.as_mut())
            .await?;
            if !exists {
                return Err(KnowledgeServiceError::Conflict(
                    "Team does not exist or is archived in this project.",
                ));
            }
        }

        if let Some(idempotency) = context.idempotency.as_ref()
            && let Some(replayed) =
                claim_or_replay_idempotency(&mut tx, idempotency, context.now).await?
        {
            tx.commit().await?;
            return Ok(replayed);
        }

        let document_id = Uuid::now_v7();
        let caps = caps_metadata();
        let citations_json = serde_json::to_value(&validated.citations)
            .map_err(|_| KnowledgeServiceError::Internal("citation serialization"))?;
        let content_bytes = i32::try_from(validated.content_bytes)
            .map_err(|_| KnowledgeServiceError::Internal("content byte count"))?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO knowledge_documents ( \
                id, project_id, stable_key, scope, role_key, team_id, status, origin, title, \
                summary, body, citations, content_bytes, content_hash, caps, version, created_by, \
                revision, created_at, updated_at \
             ) VALUES ( \
                $1, $2, $3, $4, $5, $6, 'proposed', 'proposal', $7, $8, $9, $10, $11, $12, $13, \
                1, $14, 1, $15, $15 \
             ) RETURNING {DOCUMENT_COLUMNS}"
        )))
        .bind(document_id)
        .bind(context.project_id)
        .bind(validated.stable_key.as_deref())
        .bind(validated.scope.as_str())
        .bind(validated.role_key.as_deref())
        .bind(team_id)
        .bind(&validated.title)
        .bind(validated.summary.as_deref())
        .bind(&validated.body)
        .bind(Json(citations_json))
        .bind(content_bytes)
        .bind(&validated.content_hash)
        .bind(Json(caps))
        .bind(context.account_id)
        .bind(context.now)
        .fetch_one(tx.as_mut())
        .await?;
        let record = map_document_row(&row)?;

        insert_history(
            &mut tx,
            HistoryInsert {
                document_id,
                project_id: context.project_id,
                action: "proposed",
                status_after: "proposed",
                version: 1,
                actor_type: "user",
                actor_id: context.account_id.to_string(),
                actor_account_id: Some(context.account_id),
                provenance: json!({"path": "proposal"}),
                supersedes_id: None,
                superseded_by: None,
                note: None,
                now: context.now,
            },
        )
        .await?;

        append_knowledge_event(
            &mut tx,
            "knowledge.proposed",
            context.project_id,
            QueueActor::User(context.account_id),
            json!({
                "document_id": document_id,
                "scope": validated.scope.as_str(),
                "key": validated.stable_key,
                "role_key": validated.role_key,
                "title": validated.title,
                "status": "proposed",
                "version": 1,
            }),
            document_id,
            record.revision,
            context.now,
        )
        .await?;

        let mut audit_actor = AuditActor::user(context.account_id);
        if let Some(token_id) = context.token_id {
            audit_actor = audit_actor.with_token_id(token_id);
        }
        record_audit_in_tx(
            &mut tx,
            "knowledge.proposed",
            audit_actor,
            AuditOutcome::Success,
            context.project_id,
            "knowledge_document",
            document_id,
            json!({
                "document_id": document_id,
                "scope": validated.scope.as_str(),
                "stable_key": validated.stable_key,
                "role_key": validated.role_key,
                "version": 1,
                "content_bytes": validated.content_bytes,
                "origin": "proposal",
            }),
            &context.request_meta,
        )
        .await?;

        let view = record.to_view()?;
        finish_idempotency(&mut tx, context.idempotency.as_ref(), 200, &view).await?;
        tx.commit().await?;
        Ok(WriteOutcome::Applied(view))
    }

    /// Human-approves a `Proposed` document, atomically superseding any active version with the
    /// same project/scope/role/stable key, with immutable history, event and audit in one tx.
    ///
    /// # Errors
    ///
    /// Returns revision conflicts, state conflicts, revision mismatch, archived conflicts or
    /// database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn approve(
        &self,
        context: &DecisionContext,
    ) -> Result<WriteOutcome<KnowledgeDocumentView>, KnowledgeServiceError> {
        let note = validate_decision_note(context.note.as_deref())?;
        let mut tx = self.pool.begin().await?;
        lock_project_for_write(&mut tx, context.project_id).await?;

        if let Some(idempotency) = context.idempotency.as_ref()
            && let Some(replayed) =
                claim_or_replay_idempotency(&mut tx, idempotency, context.now).await?
        {
            tx.commit().await?;
            return Ok(replayed);
        }

        let document = lock_document(&mut tx, context.project_id, context.document_id)
            .await?
            .ok_or(KnowledgeServiceError::NotFound)?;
        if context
            .expected_revision
            .is_some_and(|expected| expected != document.revision)
            || context
                .if_match
                .is_some_and(|expected| expected != document.revision)
        {
            return Err(KnowledgeServiceError::RevisionConflict {
                current: document.revision,
            });
        }
        if document.status != DocumentStatus::Proposed {
            return Err(KnowledgeServiceError::Conflict(
                "Knowledge document is not proposed.",
            ));
        }
        authorize_transition(
            TransitionActor::HumanApprover,
            DocumentStatus::Proposed,
            DocumentStatus::Active,
            document.stable_key.as_deref(),
            document.scope,
            document.role_key.as_deref(),
        )?;

        let superseded = if let Some(stable_key) = document.stable_key.as_deref() {
            find_active_for_update(
                &mut tx,
                context.project_id,
                document.scope,
                document.role_key.as_deref(),
                document.team_id,
                stable_key,
                Some(document.id),
            )
            .await?
        } else {
            None
        };

        let mut supersedes_id = None;
        let version = if let Some(old) = superseded.as_ref() {
            supersedes_id = Some(old.id);
            let new_revision = old
                .revision
                .checked_add(1)
                .ok_or(KnowledgeServiceError::Internal("revision overflow"))?;
            let old_row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents \
                 SET status = 'superseded', superseded_by = $1, revision = $2, updated_at = $3 \
                 WHERE id = $4 AND status = 'active' AND revision = $5 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(document.id)
            .bind(
                i64::try_from(new_revision)
                    .map_err(|_| KnowledgeServiceError::Internal("revision overflow"))?,
            )
            .bind(context.now)
            .bind(old.id)
            .bind(
                i64::try_from(old.revision)
                    .map_err(|_| KnowledgeServiceError::Internal("revision overflow"))?,
            )
            .fetch_optional(tx.as_mut())
            .await?;
            let Some(old_row) = old_row else {
                return Err(KnowledgeServiceError::Conflict(
                    "Active knowledge version changed during approval.",
                ));
            };
            let old_updated = map_document_row(&old_row)?;
            insert_history(
                &mut tx,
                HistoryInsert {
                    document_id: old.id,
                    project_id: context.project_id,
                    action: "superseded",
                    status_after: "superseded",
                    version: old.version,
                    actor_type: "user",
                    actor_id: context.account_id.to_string(),
                    actor_account_id: Some(context.account_id),
                    provenance: json!({
                        "path": "supersede",
                        "superseded_by": document.id,
                    }),
                    supersedes_id: old.supersedes_id,
                    superseded_by: Some(document.id),
                    note: None,
                    now: context.now,
                },
            )
            .await?;
            append_knowledge_event(
                &mut tx,
                "knowledge.superseded",
                context.project_id,
                QueueActor::User(context.account_id),
                json!({
                    "document_id": old.id,
                    "superseded_by": document.id,
                    "scope": old.scope.as_str(),
                    "key": old.stable_key,
                    "role_key": old.role_key,
                    "version": old.version,
                }),
                old.id,
                old_updated.revision,
                context.now,
            )
            .await?;
            record_audit_in_tx(
                &mut tx,
                "knowledge.superseded",
                AuditActor::user(context.account_id),
                AuditOutcome::Success,
                context.project_id,
                "knowledge_document",
                old.id,
                json!({
                    "document_id": old.id,
                    "superseded_by": document.id,
                    "scope": old.scope.as_str(),
                    "stable_key": old.stable_key,
                    "role_key": old.role_key,
                    "version": old.version,
                }),
                &context.request_meta,
            )
            .await?;
            old.version
                .checked_add(1)
                .ok_or(KnowledgeServiceError::Internal("version overflow"))?
        } else {
            1
        };

        let new_revision = document
            .revision
            .checked_add(1)
            .ok_or(KnowledgeServiceError::Internal("revision overflow"))?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE knowledge_documents \
             SET status = 'active', approved_by = $1, approved_at = $2, version = $3, \
                 supersedes_id = $4, decision_note = $5, revision = $6, updated_at = $2 \
             WHERE id = $7 AND status = 'proposed' AND revision = $8 \
             RETURNING {DOCUMENT_COLUMNS}"
        )))
        .bind(context.account_id)
        .bind(context.now)
        .bind(i32::try_from(version).map_err(|_| KnowledgeServiceError::Internal("version"))?)
        .bind(supersedes_id)
        .bind(note.as_deref())
        .bind(i64::try_from(new_revision).map_err(|_| KnowledgeServiceError::Internal("revision"))?)
        .bind(document.id)
        .bind(
            i64::try_from(document.revision)
                .map_err(|_| KnowledgeServiceError::Internal("revision"))?,
        )
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = row else {
            return Err(KnowledgeServiceError::Conflict(
                "Knowledge document changed during approval.",
            ));
        };
        let updated = map_document_row(&row)?;

        super::provider::check_rule_capacity(&mut tx, &updated).await?;
        insert_history(
            &mut tx,
            HistoryInsert {
                document_id: document.id,
                project_id: context.project_id,
                action: "approved",
                status_after: "active",
                version,
                actor_type: "user",
                actor_id: context.account_id.to_string(),
                actor_account_id: Some(context.account_id),
                provenance: json!({"path": "human_approval"}),
                supersedes_id,
                superseded_by: None,
                note: note.clone(),
                now: context.now,
            },
        )
        .await?;

        append_knowledge_event(
            &mut tx,
            "knowledge.approved",
            context.project_id,
            QueueActor::User(context.account_id),
            json!({
                "document_id": document.id,
                "scope": document.scope.as_str(),
                "key": document.stable_key,
                "role_key": document.role_key,
                "version": version,
                "supersedes_id": supersedes_id,
            }),
            document.id,
            updated.revision,
            context.now,
        )
        .await?;

        record_audit_in_tx(
            &mut tx,
            "knowledge.approved",
            AuditActor::user(context.account_id),
            AuditOutcome::Success,
            context.project_id,
            "knowledge_document",
            document.id,
            json!({
                "document_id": document.id,
                "scope": document.scope.as_str(),
                "stable_key": document.stable_key,
                "role_key": document.role_key,
                "version": version,
                "supersedes_id": supersedes_id,
                "origin": document.origin,
            }),
            &context.request_meta,
        )
        .await?;

        let view = updated.to_view()?;
        finish_idempotency(&mut tx, context.idempotency.as_ref(), 200, &view).await?;
        tx.commit().await?;
        Ok(WriteOutcome::Applied(view))
    }

    /// Human-rejects a `Proposed` document with immutable history, event and audit in one tx.
    ///
    /// # Errors
    ///
    /// Returns revision conflicts, state conflicts, archived conflicts or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn reject(
        &self,
        context: &DecisionContext,
    ) -> Result<WriteOutcome<KnowledgeDocumentView>, KnowledgeServiceError> {
        let note = validate_decision_note(context.note.as_deref())?;
        let mut tx = self.pool.begin().await?;
        lock_project_for_write(&mut tx, context.project_id).await?;

        if let Some(idempotency) = context.idempotency.as_ref()
            && let Some(replayed) =
                claim_or_replay_idempotency(&mut tx, idempotency, context.now).await?
        {
            tx.commit().await?;
            return Ok(replayed);
        }

        let document = lock_document(&mut tx, context.project_id, context.document_id)
            .await?
            .ok_or(KnowledgeServiceError::NotFound)?;
        if context
            .expected_revision
            .is_some_and(|expected| expected != document.revision)
            || context
                .if_match
                .is_some_and(|expected| expected != document.revision)
        {
            return Err(KnowledgeServiceError::RevisionConflict {
                current: document.revision,
            });
        }
        if document.status != DocumentStatus::Proposed {
            return Err(KnowledgeServiceError::Conflict(
                "Knowledge document is not proposed.",
            ));
        }
        authorize_transition(
            TransitionActor::HumanApprover,
            DocumentStatus::Proposed,
            DocumentStatus::Rejected,
            document.stable_key.as_deref(),
            document.scope,
            document.role_key.as_deref(),
        )?;

        let new_revision = document
            .revision
            .checked_add(1)
            .ok_or(KnowledgeServiceError::Internal("revision overflow"))?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE knowledge_documents \
             SET status = 'rejected', rejected_by = $1, rejected_at = $2, decision_note = $3, \
                 revision = $4, updated_at = $2 \
             WHERE id = $5 AND status = 'proposed' AND revision = $6 \
             RETURNING {DOCUMENT_COLUMNS}"
        )))
        .bind(context.account_id)
        .bind(context.now)
        .bind(note.as_deref())
        .bind(i64::try_from(new_revision).map_err(|_| KnowledgeServiceError::Internal("revision"))?)
        .bind(document.id)
        .bind(
            i64::try_from(document.revision)
                .map_err(|_| KnowledgeServiceError::Internal("revision"))?,
        )
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(row) = row else {
            return Err(KnowledgeServiceError::Conflict(
                "Knowledge document changed during rejection.",
            ));
        };
        let updated = map_document_row(&row)?;

        insert_history(
            &mut tx,
            HistoryInsert {
                document_id: document.id,
                project_id: context.project_id,
                action: "rejected",
                status_after: "rejected",
                version: document.version,
                actor_type: "user",
                actor_id: context.account_id.to_string(),
                actor_account_id: Some(context.account_id),
                provenance: json!({"path": "human_rejection"}),
                supersedes_id: document.supersedes_id,
                superseded_by: None,
                note: note.clone(),
                now: context.now,
            },
        )
        .await?;

        append_knowledge_event(
            &mut tx,
            "knowledge.rejected",
            context.project_id,
            QueueActor::User(context.account_id),
            json!({
                "document_id": document.id,
                "scope": document.scope.as_str(),
                "key": document.stable_key,
                "role_key": document.role_key,
                "version": document.version,
                "status": "rejected",
            }),
            document.id,
            updated.revision,
            context.now,
        )
        .await?;

        record_audit_in_tx(
            &mut tx,
            "knowledge.rejected",
            AuditActor::user(context.account_id),
            AuditOutcome::Success,
            context.project_id,
            "knowledge_document",
            document.id,
            json!({
                "document_id": document.id,
                "scope": document.scope.as_str(),
                "stable_key": document.stable_key,
                "role_key": document.role_key,
                "version": document.version,
            }),
            &context.request_meta,
        )
        .await?;

        let view = updated.to_view()?;
        finish_idempotency(&mut tx, context.idempotency.as_ref(), 200, &view).await?;
        tx.commit().await?;
        Ok(WriteOutcome::Applied(view))
    }

    /// Lists knowledge documents with visibility rules and keyset pagination.
    ///
    /// Default status filter is `active`. Non-manager callers see Active/Superseded documents and
    /// their own Proposed/Rejected documents only; Proposed/Rejected rows from other accounts are
    /// omitted (and never leak across projects).
    ///
    /// # Errors
    ///
    /// Returns validation, corrupt-row or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn list(
        &self,
        filter: &ListKnowledgeFilter,
    ) -> Result<KnowledgeListResult, KnowledgeServiceError> {
        self.list_with_extra(filter, &ListKnowledgeExtra::default())
            .await
    }

    /// Lists knowledge documents with additive curation filters (`q`, `pinned`, `review_after`,
    /// `include_archived`) while preserving default Active-only listing and visibility rules.
    ///
    /// # Errors
    ///
    /// Returns validation, corrupt-row or database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn list_with_extra(
        &self,
        filter: &ListKnowledgeFilter,
        extra: &ListKnowledgeExtra,
    ) -> Result<KnowledgeListResult, KnowledgeServiceError> {
        if filter.limit == 0 || filter.limit > 200 {
            return Err(KnowledgeServiceError::Conflict(
                "Knowledge list limit is out of range.",
            ));
        }
        let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
        builder.push(DOCUMENT_COLUMNS);
        builder
            .push(" FROM knowledge_documents WHERE project_id = ")
            .push_bind(filter.project_id);
        if filter.statuses.is_empty() {
            builder.push(" AND status = 'active'");
        } else {
            let statuses: Vec<String> = filter
                .statuses
                .iter()
                .map(|status| status.as_str().to_owned())
                .collect();
            builder
                .push(" AND status = ANY(")
                .push_bind(statuses)
                .push(")");
        }
        if !extra.include_archived {
            builder.push(" AND archived_at IS NULL AND disabled_at IS NULL");
        }
        if let Some(query) = extra.query.as_deref() {
            let pattern = format!("%{}%", crate::api::http::escape_like_pattern(query));
            builder
                .push(" AND (title ILIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR COALESCE(summary, '') ILIKE ")
                .push_bind(pattern.clone())
                .push(" ESCAPE '\\' OR body ILIKE ")
                .push_bind(pattern)
                .push(" ESCAPE '\\')");
        }
        if let Some(pinned) = extra.pinned {
            builder.push(" AND pinned = ").push_bind(pinned);
        }
        if let Some(review_after) = extra.review_after {
            builder
                .push(" AND review_after IS NOT NULL AND review_after <= ")
                .push_bind(review_after);
        }
        if !filter.manager_view {
            builder
                .push(" AND (status IN ('active', 'superseded') OR created_by = ")
                .push_bind(filter.account_id)
                .push(")");
        }
        if let Some(scope) = filter.scope {
            builder.push(" AND scope = ").push_bind(scope.as_str());
        }
        if let Some(role_key) = filter.role_key.as_deref() {
            builder.push(" AND role_key = ").push_bind(role_key);
        }
        if let Some(team_id) = filter.team_id {
            builder.push(" AND team_id = ").push_bind(team_id);
        }
        if let Some(teams) = &extra.allowed_team_ids {
            builder.push(" AND (team_id=ANY(").push_bind(teams.clone())
                .push(") OR (team_id IS NULL AND status='active' AND archived_at IS NULL AND disabled_at IS NULL))");
        }
        if let Some(stable_key) = filter.stable_key.as_deref() {
            builder.push(" AND stable_key = ").push_bind(stable_key);
        }
        if let Some(cursor) = filter.cursor {
            builder
                .push(" AND (created_at, id) < (")
                .push_bind(cursor.created_at)
                .push(", ")
                .push_bind(cursor.id)
                .push(")");
        }
        builder
            .push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(i64::from(filter.limit) + 1);
        let rows = builder.build().fetch_all(&self.pool).await?;
        let page_size = usize::try_from(filter.limit)
            .map_err(|_| KnowledgeServiceError::Internal("limit conversion"))?;
        let has_more = rows.len() > page_size;
        let mut items = Vec::with_capacity(rows.len().min(page_size));
        for row in rows.iter().take(page_size) {
            items.push(map_document_row(row)?);
        }
        let next_cursor = if has_more {
            items.last().map(|last| KnowledgeKeysetPosition {
                created_at: last.created_at,
                id: last.id,
            })
        } else {
            None
        };
        Ok(KnowledgeListResult { items, next_cursor })
    }

    /// Loads one knowledge document inside a project with visibility enforcement.
    ///
    /// # Errors
    ///
    /// Returns [`KnowledgeServiceError::NotFound`] when the document is missing, belongs to another
    /// project or is a non-active proposal/rejection not visible to the caller.
    pub async fn get(
        &self,
        project_id: Uuid,
        document_id: Uuid,
        account_id: Uuid,
        manager_view: bool,
    ) -> Result<KnowledgeDocumentRecord, KnowledgeServiceError> {
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents WHERE id = $1 AND project_id = $2"
        )))
        .bind(document_id)
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(KnowledgeServiceError::NotFound)?;
        let record = map_document_row(&row)?;
        if !can_view_document(&record, account_id, manager_view) {
            return Err(KnowledgeServiceError::NotFound);
        }
        Ok(record)
    }

    /// Loads the visible supersede chain and immutable history for a knowledge document.
    ///
    /// # Errors
    ///
    /// Returns [`KnowledgeServiceError::NotFound`] when the document is missing or not visible.
    pub async fn history(
        &self,
        project_id: Uuid,
        document_id: Uuid,
        account_id: Uuid,
        manager_view: bool,
    ) -> Result<KnowledgeHistoryResult, KnowledgeServiceError> {
        let document = self
            .get(project_id, document_id, account_id, manager_view)
            .await?;
        let versions: Vec<KnowledgeDocumentRecord> =
            if let Some(stable_key) = document.stable_key.as_deref() {
                let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
                    "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
                 WHERE project_id = $1 AND stable_key = $2 AND scope = $3 \
                   AND role_key IS NOT DISTINCT FROM $4 AND team_id IS NOT DISTINCT FROM $5 \
                 ORDER BY created_at ASC, id ASC"
                )))
                .bind(project_id)
                .bind(stable_key)
                .bind(document.scope.as_str())
                .bind(document.role_key.as_deref())
                .bind(document.team_id)
                .fetch_all(&self.pool)
                .await?;
                let mut visible = Vec::with_capacity(rows.len());
                for row in &rows {
                    let record = map_document_row(row)?;
                    if can_view_document(&record, account_id, manager_view) {
                        visible.push(record);
                    }
                }
                visible
            } else {
                vec![document.clone()]
            };
        let ids: Vec<Uuid> = versions.iter().map(|version| version.id).collect();
        let history = if ids.is_empty() {
            Vec::new()
        } else {
            let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {HISTORY_COLUMNS} FROM knowledge_document_history \
                 WHERE document_id = ANY($1) \
                 ORDER BY created_at ASC, id ASC"
            )))
            .bind(ids)
            .fetch_all(&self.pool)
            .await?;
            rows.iter()
                .map(map_history_row)
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(KnowledgeHistoryResult {
            document,
            versions,
            history,
        })
    }
}

/// Returns true when a caller may read a knowledge document version.
#[must_use]
pub fn can_view_document(
    record: &KnowledgeDocumentRecord,
    account_id: Uuid,
    manager_view: bool,
) -> bool {
    match record.status {
        DocumentStatus::Active | DocumentStatus::Superseded => true,
        DocumentStatus::Proposed | DocumentStatus::Rejected => {
            manager_view || record.created_by == Some(account_id)
        }
    }
}

/// Loads active knowledge snapshots for a project (used by the active-slice provider).
///
/// # Errors
///
/// Returns a database or corrupt-row error.
pub(crate) async fn load_active_snapshots(
    connection: &mut sqlx::PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
) -> Result<Vec<KnowledgeDocumentSnapshot>, KnowledgeServiceError> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
         WHERE project_id = $1 AND status = 'active' \
           AND archived_at IS NULL AND disabled_at IS NULL \
           AND (team_id IS NULL OR ($2::uuid IS NOT NULL AND team_id = $2)) \
         ORDER BY created_at ASC, id ASC"
    )))
    .bind(project_id)
    .bind(team_id)
    .fetch_all(connection)
    .await?;
    let mut snapshots = Vec::with_capacity(rows.len());
    for row in &rows {
        let record = map_document_row(row)?;
        snapshots.push(KnowledgeDocumentSnapshot {
            document_id: record.id.to_string(),
            project_id: record.project_id.to_string(),
            team_id: record.team_id,
            stable_key: record.stable_key,
            scope: record.scope,
            role_key: record.role_key,
            status: record.status,
            title: record.title,
            summary: record.summary,
            body: record.body,
            citations: record.citations,
            revision: record.revision,
        });
    }
    Ok(snapshots)
}

/// Locks a project row for a knowledge mutation and rejects archived projects.
pub(crate) async fn lock_project_for_write(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<(), KnowledgeServiceError> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 FOR UPDATE")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    match status.as_deref() {
        Some("active") => Ok(()),
        Some("archived") => Err(KnowledgeServiceError::Archived),
        Some(_) => Err(KnowledgeServiceError::CorruptRow("project status")),
        None => Err(KnowledgeServiceError::NotFound),
    }
}

async fn lock_document(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    document_id: Uuid,
) -> Result<Option<KnowledgeDocumentRecord>, KnowledgeServiceError> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
         WHERE id = $1 AND project_id = $2 FOR UPDATE"
    )))
    .bind(document_id)
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    row.as_ref().map(map_document_row).transpose()
}

async fn find_active_for_update(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    scope: CoreScope,
    role_key: Option<&str>,
    team_id: Option<Uuid>,
    stable_key: &str,
    exclude_id: Option<Uuid>,
) -> Result<Option<KnowledgeDocumentRecord>, KnowledgeServiceError> {
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
         WHERE project_id = $1 AND status = 'active' AND scope = $2 \
           AND role_key IS NOT DISTINCT FROM $3 AND team_id IS NOT DISTINCT FROM $4 \
           AND stable_key = $5 \
           AND ($6::uuid IS NULL OR id <> $6) \
         FOR UPDATE"
    )))
    .bind(project_id)
    .bind(scope.as_str())
    .bind(role_key)
    .bind(team_id)
    .bind(stable_key)
    .bind(exclude_id)
    .fetch_optional(tx.as_mut())
    .await?;
    row.as_ref().map(map_document_row).transpose()
}

/// Shared history insert payload.
pub(crate) struct HistoryInsert {
    pub document_id: Uuid,
    pub project_id: Uuid,
    pub action: &'static str,
    pub status_after: &'static str,
    pub version: u32,
    pub actor_type: &'static str,
    pub actor_id: String,
    pub actor_account_id: Option<Uuid>,
    pub provenance: Value,
    pub supersedes_id: Option<Uuid>,
    pub superseded_by: Option<Uuid>,
    pub note: Option<String>,
    pub now: OffsetDateTime,
}

/// Inserts one immutable history row inside the caller's transaction.
pub(crate) async fn insert_history(
    tx: &mut Transaction<'_, Postgres>,
    entry: HistoryInsert,
) -> Result<(), KnowledgeServiceError> {
    let id = Uuid::now_v7();
    let version = i32::try_from(entry.version)
        .map_err(|_| KnowledgeServiceError::Internal("history version"))?;
    sqlx::query(
        "INSERT INTO knowledge_document_history ( \
            id, document_id, project_id, action, status_after, version, actor_type, actor_id, \
            actor_account_id, provenance, supersedes_id, superseded_by, note, created_at \
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(id)
    .bind(entry.document_id)
    .bind(entry.project_id)
    .bind(entry.action)
    .bind(entry.status_after)
    .bind(version)
    .bind(entry.actor_type)
    .bind(&entry.actor_id)
    .bind(entry.actor_account_id)
    .bind(Json(entry.provenance))
    .bind(entry.supersedes_id)
    .bind(entry.superseded_by)
    .bind(entry.note.as_deref())
    .bind(entry.now)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

/// Appends one knowledge realtime event inside the caller's transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn append_knowledge_event(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &'static str,
    project_id: Uuid,
    actor: QueueActor,
    payload: Value,
    document_id: Uuid,
    revision: u64,
    now: OffsetDateTime,
) -> Result<(), KnowledgeServiceError> {
    let event = NewEvent::new(event_type, Some(project_id), actor, payload, now).with_resource(
        "knowledge_document",
        document_id.to_string(),
        Some(revision),
    );
    append_event_in_tx(tx, &event).await.map_err(|error| {
        let context = match error {
            QueueError::IdempotencyConflict(_) => "event idempotency conflict",
            QueueError::Validation(_) => "event validation failed",
            QueueError::Database(_) => {
                tracing::error!(
                    error = %crate::audit::redact_log_message("knowledge event database failure"),
                    "knowledge event append failed"
                );
                "event database failure"
            }
            _ => "knowledge event append failed",
        };
        KnowledgeServiceError::Internal(context)
    })?;
    Ok(())
}

/// Records one audit row inside the caller's transaction (metadata never includes content).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn record_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    action: &str,
    actor: AuditActor,
    outcome: AuditOutcome,
    project_id: Uuid,
    target_type: &'static str,
    target_id: Uuid,
    metadata: Value,
    request_meta: &KnowledgeRequestMeta,
) -> Result<(), KnowledgeServiceError> {
    let record = request_meta.apply(
        AuditRecord::custom(actor, action)
            .with_outcome(outcome)
            .with_project_id(project_id)
            .with_target_ref(target_type, target_id)
            .with_metadata(metadata),
    );
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|error| {
            tracing::error!(
                error = %crate::audit::redact_log_message(&error.to_string()),
                "knowledge audit write failed"
            );
            KnowledgeServiceError::Internal("audit write failed")
        })?;
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn claim_or_replay_idempotency(
    tx: &mut Transaction<'_, Postgres>,
    context: &IdempotencyContext,
    now: OffsetDateTime,
) -> Result<Option<WriteOutcome<KnowledgeDocumentView>>, KnowledgeServiceError> {
    validate_idempotency_context(context)?;
    let expired_before = now - KNOWLEDGE_IDEMPOTENCY_TTL;
    sqlx::query(
        "DELETE FROM knowledge_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 AND created_at <= $4",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .bind(expired_before)
    .execute(tx.as_mut())
    .await?;
    let inserted: Option<String> = sqlx::query_scalar(
        "INSERT INTO knowledge_idempotency_keys \
            (actor_key, route, idempotency_key, request_hash, created_at) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (actor_key, route, idempotency_key) DO NOTHING \
         RETURNING idempotency_key",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .bind(&context.request_hash)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    if inserted.is_some() {
        return Ok(None);
    }
    let row = sqlx::query(
        "SELECT request_hash, response_status, response_body FROM knowledge_idempotency_keys \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 FOR UPDATE",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Err(KnowledgeServiceError::Internal(
            "idempotency record disappeared",
        ));
    };
    let request_hash: String = row.try_get("request_hash")?;
    if request_hash != context.request_hash {
        return Err(KnowledgeServiceError::IdempotencyConflict);
    }
    let status: Option<i32> = row.try_get("response_status")?;
    let body: Option<Json<Value>> = row.try_get("response_body")?;
    match (status, body) {
        (Some(status), Some(body)) => {
            let status = u16::try_from(status)
                .map_err(|_| KnowledgeServiceError::Internal("idempotency status"))?;
            Ok(Some(WriteOutcome::Replayed {
                status,
                body: body.0,
            }))
        }
        _ => Err(KnowledgeServiceError::Internal(
            "incomplete idempotency record",
        )),
    }
}

fn validate_idempotency_context(context: &IdempotencyContext) -> Result<(), KnowledgeServiceError> {
    let valid = |value: &str, max: usize| {
        !value.trim().is_empty()
            && value.chars().count() <= max
            && !value.chars().any(char::is_control)
    };
    if !valid(&context.actor_key, MAX_IDEMPOTENCY_KEY_CHARS)
        || !valid(&context.route, 300)
        || !valid(&context.key, MAX_IDEMPOTENCY_KEY_CHARS)
        || context.request_hash.len() != 71
        || !context.request_hash.starts_with("sha256:")
    {
        return Err(KnowledgeServiceError::Internal(
            "invalid idempotency context",
        ));
    }
    Ok(())
}

async fn finish_idempotency<T: serde::Serialize>(
    tx: &mut Transaction<'_, Postgres>,
    context: Option<&IdempotencyContext>,
    status: u16,
    body: &T,
) -> Result<(), KnowledgeServiceError> {
    let Some(context) = context else {
        return Ok(());
    };
    let body = serde_json::to_value(body)
        .map_err(|_| KnowledgeServiceError::Internal("idempotency serialization"))?;
    let status = i32::from(status);
    let updated = sqlx::query(
        "UPDATE knowledge_idempotency_keys \
         SET response_status = $4, response_body = $5 \
         WHERE actor_key = $1 AND route = $2 AND idempotency_key = $3 \
           AND request_hash = $6 AND response_status IS NULL",
    )
    .bind(&context.actor_key)
    .bind(&context.route)
    .bind(&context.key)
    .bind(status)
    .bind(Json(body))
    .bind(&context.request_hash)
    .execute(tx.as_mut())
    .await?;
    if updated.rows_affected() != 1 {
        return Err(KnowledgeServiceError::Internal(
            "idempotency completion failed",
        ));
    }
    Ok(())
}

/// Builds a deterministic request fingerprint for idempotency caching.
#[must_use]
pub fn request_fingerprint(parts: &[&[u8]]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part);
    }
    let mut output = String::from("sha256:");
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}
