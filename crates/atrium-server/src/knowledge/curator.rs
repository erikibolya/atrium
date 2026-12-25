//! Trusted server-internal Orchestrator auto-curator for the allowlisted guideline documents.
//!
//! This service is intentionally not mounted on any HTTP, MCP or agent-token route. It can only be
//! called in-process by trusted server code (for example the orchestrator/supervisor). Every write
//! validates the exact allowlist, caps, citations, provenance and secret scan, then atomically
//! creates or supersedes the active guideline version with immutable history, event and audit rows
//! in one PostgreSQL transaction.

use atrium_core::knowledge::{
    CURATOR_GUIDELINES, KnowledgeCaps, KnowledgeDocumentDraft, KnowledgeError, curator_guideline,
    default_guideline_draft, validate_curator_draft, validate_curator_provenance,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::{AuditActor, AuditOutcome, AuditRecord, AuditRepository};
use crate::knowledge::model::{
    CuratorError, DOCUMENT_COLUMNS, KnowledgeDocumentRecord, caps_metadata, map_document_row,
};
use crate::knowledge::service::{HistoryInsert, append_knowledge_event, insert_history};
use crate::queue::QueueActor;

const MAX_CURATOR_IDEMPOTENCY_KEY_CHARS: usize = 128;

/// Trusted input for one auto-curator guideline write.
#[derive(Debug, Clone)]
pub struct CuratorWriteInput {
    /// Owning project.
    pub project_id: Uuid,
    /// Exact allowlisted stable guideline key (one of `CURATOR_GUIDELINES`).
    pub stable_key: String,
    /// Guideline title.
    pub title: String,
    /// Optional guideline summary.
    pub summary: Option<String>,
    /// Guideline body.
    pub body: String,
    /// Typed citations.
    pub citations: Vec<atrium_core::knowledge::KnowledgeCitation>,
    /// Trusted actor/provenance label (for example `orchestrator`).
    pub actor: String,
    /// Internal source/path label (for example `auto_curator`).
    pub source: String,
    /// Optional idempotency key for safe retries.
    pub idempotency_key: Option<String>,
    /// Explicit server time.
    pub now: OffsetDateTime,
}

/// Outcome of a trusted curator write.
#[derive(Debug)]
pub enum CuratorWriteOutcome {
    /// Created the first active version for the guideline key.
    Created {
        /// New active document record.
        document: KnowledgeDocumentRecord,
    },
    /// Superseded a previous active version atomically.
    Superseded {
        /// New active document record.
        document: KnowledgeDocumentRecord,
        /// Previously active version id now marked `superseded`.
        superseded_document_id: Uuid,
    },
    /// Identical content was already active (or replayed by idempotency key); no new version.
    Unchanged {
        /// Existing active document record.
        document: KnowledgeDocumentRecord,
    },
}

/// Outcome of a trusted default-guideline bootstrap/backfill write.
#[derive(Debug, Clone)]
pub enum GuidelinesSeedOutcome {
    /// The project had zero knowledge documents and received the allowlisted Active guidelines.
    Seeded {
        /// Newly created Active curated documents in allowlist order.
        documents: Vec<KnowledgeDocumentRecord>,
    },
    /// The project already had knowledge documents; nothing was added or overwritten.
    SkippedExisting {
        /// Number of existing knowledge documents that caused the skip.
        existing_count: i64,
    },
}

impl GuidelinesSeedOutcome {
    /// Returns the newly seeded documents (empty when skipped).
    #[must_use]
    pub fn documents(&self) -> &[KnowledgeDocumentRecord] {
        match self {
            Self::Seeded { documents } => documents,
            Self::SkippedExisting { .. } => &[],
        }
    }

    /// Returns a stable outcome label for tests/logging.
    #[must_use]
    pub const fn action(&self) -> &'static str {
        match self {
            Self::Seeded { .. } => "seeded",
            Self::SkippedExisting { .. } => "skipped_existing",
        }
    }
}

impl CuratorWriteOutcome {
    /// Returns the resulting (new or unchanged) active document record.
    #[must_use]
    pub const fn document(&self) -> &KnowledgeDocumentRecord {
        match self {
            Self::Created { document }
            | Self::Superseded { document, .. }
            | Self::Unchanged { document } => document,
        }
    }

    /// Returns a stable outcome label for tests/logging.
    #[must_use]
    pub const fn action(&self) -> &'static str {
        match self {
            Self::Created { .. } => "created",
            Self::Superseded { .. } => "superseded",
            Self::Unchanged { .. } => "unchanged",
        }
    }
}

/// Server-internal trusted auto-curator service.
#[derive(Debug, Clone)]
pub struct CuratorService {
    pool: PgPool,
}

impl CuratorService {
    /// Creates a curator service over the shared connection pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the allowlisted guideline definitions.
    #[must_use]
    pub const fn guidelines() -> &'static [atrium_core::knowledge::CuratorGuideline] {
        &CURATOR_GUIDELINES
    }

    /// Idempotently seeds the allowlisted Active guideline documents for a project that has no
    /// knowledge documents yet.
    ///
    /// This is the trusted bootstrap/maintenance path: it writes through the same validated
    /// curator provenance/history/event/audit semantics as [`Self::apply`], skips projects that
    /// already have any knowledge document (never overwriting or duplicating user content), and
    /// returns the created documents or the existing-document skip outcome.
    ///
    /// # Errors
    ///
    /// Returns [`CuratorError::NotFound`] for a missing project, [`CuratorError::Archived`] for
    /// an archived project, validation errors for malformed defaults, or storage/internal errors.
    pub async fn ensure_default_guidelines(
        &self,
        project_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<GuidelinesSeedOutcome, CuratorError> {
        let mut tx = self.pool.begin().await?;
        let outcome = seed_default_guidelines_in_tx(&mut tx, project_id, now).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Applies one allowlisted guideline write with caps, secret scan, provenance, idempotency,
    /// supersede history, audit and events.
    ///
    /// # Errors
    ///
    /// Rejects non-allowlisted keys, invalid/scoped/oversized/secret content, archived or missing
    /// projects and idempotency conflicts with typed [`CuratorError`] values.
    #[allow(clippy::too_many_lines)]
    pub async fn apply(
        &self,
        input: &CuratorWriteInput,
    ) -> Result<CuratorWriteOutcome, CuratorError> {
        let mut tx = self.pool.begin().await?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 FOR UPDATE")
                .bind(input.project_id)
                .fetch_optional(tx.as_mut())
                .await?;
        match status.as_deref() {
            Some("active") => {}
            Some("archived") => {
                record_curator_failure(
                    &mut tx,
                    input,
                    json!({"reason": "project_archived", "outcome": "denied"}),
                )
                .await?;
                tx.commit().await?;
                return Err(CuratorError::Archived);
            }
            Some(_) => {
                return Err(CuratorError::CorruptRow("project status"));
            }
            None => {
                return Err(CuratorError::NotFound);
            }
        }

        if let Err(error) = validate_curator_provenance(&input.actor, &input.source) {
            record_curator_failure(
                &mut tx,
                input,
                json!({
                    "reason": "invalid_provenance",
                    "errors": [error.code()],
                    "outcome": "rejected",
                }),
            )
            .await?;
            tx.commit().await?;
            return Err(CuratorError::Validation(vec![error]));
        }

        let idempotency_key = match input.idempotency_key.as_deref().map(str::trim) {
            None => None,
            Some(key)
                if !key.is_empty()
                    && key.chars().count() <= MAX_CURATOR_IDEMPOTENCY_KEY_CHARS
                    && !key.chars().any(char::is_control) =>
            {
                Some(key.to_owned())
            }
            Some(_) => {
                record_curator_failure(
                    &mut tx,
                    input,
                    json!({"reason": "invalid_idempotency_key", "outcome": "rejected"}),
                )
                .await?;
                tx.commit().await?;
                return Err(CuratorError::InvalidIdempotencyKey);
            }
        };

        let Some(guideline) = curator_guideline(&input.stable_key) else {
            record_curator_failure(
                &mut tx,
                input,
                json!({"reason": "curator_key_not_allowed", "outcome": "rejected"}),
            )
            .await?;
            tx.commit().await?;
            return Err(CuratorError::Validation(vec![
                KnowledgeError::CuratorKeyNotAllowed,
            ]));
        };

        let draft = KnowledgeDocumentDraft {
            stable_key: Some(input.stable_key.clone()),
            scope: guideline.scope,
            role_key: guideline.role_key.map(str::to_owned),
            title: input.title.clone(),
            summary: input.summary.clone(),
            body: input.body.clone(),
            citations: input.citations.clone(),
        };
        let validated = match validate_curator_draft(&draft, &KnowledgeCaps::default()) {
            Ok(validated) => validated,
            Err(errors) => {
                let codes: Vec<&'static str> = errors
                    .iter()
                    .map(KnowledgeError::code)
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                record_curator_failure(
                    &mut tx,
                    input,
                    json!({
                        "reason": "validation_failed",
                        "errors": codes,
                        "stable_key": guideline.stable_key,
                        "outcome": "rejected",
                    }),
                )
                .await?;
                tx.commit().await?;
                return Err(CuratorError::Validation(errors));
            }
        };

        if let Some(key) = idempotency_key.as_deref() {
            let existing_row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
                 WHERE project_id = $1 AND curation_idempotency_key = $2 FOR UPDATE"
            )))
            .bind(input.project_id)
            .bind(key)
            .fetch_optional(tx.as_mut())
            .await?;
            if let Some(row) = existing_row {
                let existing = map_document_row(&row)?;
                if existing.stable_key.as_deref() == Some(guideline.stable_key)
                    && existing.content_hash == validated.content_hash
                {
                    tx.commit().await?;
                    return Ok(CuratorWriteOutcome::Unchanged { document: existing });
                }
                record_curator_failure(
                    &mut tx,
                    input,
                    json!({
                        "reason": "idempotency_conflict",
                        "stable_key": guideline.stable_key,
                        "outcome": "denied",
                    }),
                )
                .await?;
                tx.commit().await?;
                return Err(CuratorError::IdempotencyConflict);
            }
        }

        let existing_active = {
            let row = sqlx::query(sqlx::AssertSqlSafe(format!(
                "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
                 WHERE project_id = $1 AND status = 'active' AND scope = $2 \
                   AND role_key IS NOT DISTINCT FROM $3 AND stable_key = $4 \
                   AND team_id IS NULL \
                 FOR UPDATE"
            )))
            .bind(input.project_id)
            .bind(guideline.scope.as_str())
            .bind(guideline.role_key)
            .bind(guideline.stable_key)
            .fetch_optional(tx.as_mut())
            .await?;
            row.as_ref().map(map_document_row).transpose()?
        };

        if let Some(existing) = existing_active.as_ref()
            && existing.content_hash == validated.content_hash
        {
            tx.commit().await?;
            return Ok(CuratorWriteOutcome::Unchanged {
                document: existing.clone(),
            });
        }

        let new_id = Uuid::now_v7();
        let (version, supersedes_id) = if let Some(existing) = existing_active.as_ref() {
            let new_revision = existing
                .revision
                .checked_add(1)
                .ok_or(CuratorError::Internal("revision overflow"))?;
            let updated_old = sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents \
                 SET status = 'superseded', superseded_by = $1, revision = $2, updated_at = $3 \
                 WHERE id = $4 AND status = 'active' AND revision = $5 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(new_id)
            .bind(
                i64::try_from(new_revision)
                    .map_err(|_| CuratorError::Internal("revision overflow"))?,
            )
            .bind(input.now)
            .bind(existing.id)
            .bind(
                i64::try_from(existing.revision)
                    .map_err(|_| CuratorError::Internal("revision overflow"))?,
            )
            .fetch_optional(tx.as_mut())
            .await?;
            let Some(updated_old) = updated_old else {
                return Err(CuratorError::Internal(
                    "active curator version changed during write",
                ));
            };
            let old_record = map_document_row(&updated_old)?;
            insert_history(
                &mut tx,
                HistoryInsert {
                    document_id: existing.id,
                    project_id: input.project_id,
                    action: "superseded",
                    status_after: "superseded",
                    version: existing.version,
                    actor_type: "system",
                    actor_id: input.actor.clone(),
                    actor_account_id: None,
                    provenance: json!({
                        "actor": input.actor,
                        "source": input.source,
                        "path": "curator_supersede",
                    }),
                    supersedes_id: existing.supersedes_id,
                    superseded_by: Some(new_id),
                    note: None,
                    now: input.now,
                },
            )
            .await
            .map_err(CuratorError::from)?;
            append_knowledge_event(
                &mut tx,
                "knowledge.superseded",
                input.project_id,
                QueueActor::System,
                json!({
                    "document_id": existing.id,
                    "superseded_by": new_id,
                    "scope": existing.scope.as_str(),
                    "key": existing.stable_key,
                    "role_key": existing.role_key,
                    "version": existing.version,
                    "actor": input.actor,
                    "source": input.source,
                    "origin": "curator",
                }),
                existing.id,
                old_record.revision,
                input.now,
            )
            .await
            .map_err(map_service_to_curator)?;
            record_curator_audit(
                &mut tx,
                "knowledge.superseded",
                AuditOutcome::Success,
                input,
                "knowledge_document",
                existing.id,
                json!({
                    "document_id": existing.id,
                    "superseded_by": new_id,
                    "scope": existing.scope.as_str(),
                    "stable_key": existing.stable_key,
                    "role_key": existing.role_key,
                    "version": existing.version,
                    "actor": input.actor,
                    "source": input.source,
                    "origin": "curator",
                }),
            )
            .await?;
            let next_version = existing
                .version
                .checked_add(1)
                .ok_or(CuratorError::Internal("version overflow"))?;
            (next_version, Some(existing.id))
        } else {
            (1_u32, None)
        };

        let provenance = match idempotency_key.as_deref() {
            Some(key) => json!({
                "actor": input.actor,
                "source": input.source,
                "idempotency_key": key,
            }),
            None => json!({
                "actor": input.actor,
                "source": input.source,
            }),
        };
        let citations_json = serde_json::to_value(&validated.citations)
            .map_err(|_| CuratorError::Internal("citation serialization"))?;
        let content_bytes = i32::try_from(validated.content_bytes)
            .map_err(|_| CuratorError::Internal("content byte count"))?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO knowledge_documents ( \
                id, project_id, stable_key, scope, role_key, status, origin, title, summary, body, \
                citations, content_bytes, content_hash, caps, version, supersedes_id, \
                approved_by, approved_at, curation_provenance, curation_idempotency_key, \
                revision, created_at, updated_at \
             ) VALUES ( \
                $1, $2, $3, $4, $5, 'active', 'curator', $6, $7, $8, $9, $10, $11, $12, $13, \
                $14, NULL, $15, $16, $17, 1, $15, $15 \
             ) RETURNING {DOCUMENT_COLUMNS}"
        )))
        .bind(new_id)
        .bind(input.project_id)
        .bind(guideline.stable_key)
        .bind(guideline.scope.as_str())
        .bind(guideline.role_key)
        .bind(&validated.title)
        .bind(validated.summary.as_deref())
        .bind(&validated.body)
        .bind(Json(citations_json))
        .bind(content_bytes)
        .bind(&validated.content_hash)
        .bind(Json(caps_metadata()))
        .bind(i32::try_from(version).map_err(|_| CuratorError::Internal("version"))?)
        .bind(supersedes_id)
        .bind(input.now)
        .bind(Json(provenance))
        .bind(idempotency_key.as_deref())
        .fetch_one(tx.as_mut())
        .await?;
        let record = map_document_row(&row)?;

        insert_history(
            &mut tx,
            HistoryInsert {
                document_id: new_id,
                project_id: input.project_id,
                action: "curated",
                status_after: "active",
                version,
                actor_type: "system",
                actor_id: input.actor.clone(),
                actor_account_id: None,
                provenance: record
                    .curation_provenance
                    .clone()
                    .unwrap_or_else(|| json!({})),
                supersedes_id,
                superseded_by: None,
                note: None,
                now: input.now,
            },
        )
        .await
        .map_err(CuratorError::from)?;

        append_knowledge_event(
            &mut tx,
            "knowledge.curated",
            input.project_id,
            QueueActor::System,
            json!({
                "document_id": new_id,
                "scope": guideline.scope.as_str(),
                "key": guideline.stable_key,
                "role_key": guideline.role_key,
                "version": version,
                "supersedes_id": supersedes_id,
                "actor": input.actor,
                "source": input.source,
                "origin": "curator",
            }),
            new_id,
            record.revision,
            input.now,
        )
        .await
        .map_err(map_service_to_curator)?;

        record_curator_audit(
            &mut tx,
            "knowledge.curated",
            AuditOutcome::Success,
            input,
            "knowledge_document",
            new_id,
            json!({
                "document_id": new_id,
                "scope": guideline.scope.as_str(),
                "stable_key": guideline.stable_key,
                "role_key": guideline.role_key,
                "version": version,
                "supersedes_id": supersedes_id,
                "actor": input.actor,
                "source": input.source,
                "origin": "curator",
            }),
        )
        .await?;

        tx.commit().await?;
        if let Some(superseded_id) = supersedes_id {
            Ok(CuratorWriteOutcome::Superseded {
                document: record,
                superseded_document_id: superseded_id,
            })
        } else {
            Ok(CuratorWriteOutcome::Created { document: record })
        }
    }
}

/// Trusted default-guideline seed helper usable inside an existing project-creation transaction.
///
/// Locks the project row, verifies it is active, and only writes when the project currently has
/// zero knowledge documents. Each default is validated, inserted as an Active curated version
/// with `orchestrator`/`auto_curator` provenance, immutable history, event and audit rows. No
/// existing document is ever modified or duplicated.
///
/// # Errors
///
/// Returns the same typed curator errors as [`CuratorService::ensure_default_guidelines`].
#[allow(clippy::too_many_lines)]
pub async fn seed_default_guidelines_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> Result<GuidelinesSeedOutcome, CuratorError> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 FOR UPDATE")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await?;
    match status.as_deref() {
        Some("active") => {}
        Some("archived") => return Err(CuratorError::Archived),
        Some(_) => return Err(CuratorError::CorruptRow("project status")),
        None => return Err(CuratorError::NotFound),
    }

    let existing_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM knowledge_documents WHERE project_id = $1")
            .bind(project_id)
            .fetch_one(tx.as_mut())
            .await?;
    if existing_count > 0 {
        return Ok(GuidelinesSeedOutcome::SkippedExisting { existing_count });
    }

    let actor = "orchestrator";
    let source = "auto_curator";
    validate_curator_provenance(actor, source)
        .map_err(|error| CuratorError::Validation(vec![error]))?;
    let provenance = json!({"actor": actor, "source": source});

    let mut documents = Vec::with_capacity(CURATOR_GUIDELINES.len());
    for guideline in CURATOR_GUIDELINES {
        let draft = default_guideline_draft(guideline.stable_key)
            .ok_or(CuratorError::Internal("missing default guideline draft"))?;
        let validated = validate_curator_draft(&draft, &KnowledgeCaps::default())
            .map_err(CuratorError::Validation)?;
        let new_id = Uuid::now_v7();
        let citations_json = serde_json::to_value(&validated.citations)
            .map_err(|_| CuratorError::Internal("citation serialization"))?;
        let content_bytes = i32::try_from(validated.content_bytes)
            .map_err(|_| CuratorError::Internal("content byte count"))?;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO knowledge_documents ( \
                id, project_id, stable_key, scope, role_key, status, origin, title, summary, body, \
                citations, content_bytes, content_hash, caps, version, supersedes_id, \
                approved_by, approved_at, curation_provenance, curation_idempotency_key, \
                revision, created_at, updated_at \
             ) VALUES ( \
                $1, $2, $3, $4, $5, 'active', 'curator', $6, $7, $8, $9, $10, $11, $12, 1, \
                NULL, NULL, $13, $14, NULL, 1, $13, $13 \
             ) RETURNING {DOCUMENT_COLUMNS}"
        )))
        .bind(new_id)
        .bind(project_id)
        .bind(guideline.stable_key)
        .bind(guideline.scope.as_str())
        .bind(guideline.role_key)
        .bind(&validated.title)
        .bind(validated.summary.as_deref())
        .bind(&validated.body)
        .bind(Json(citations_json))
        .bind(content_bytes)
        .bind(&validated.content_hash)
        .bind(Json(caps_metadata()))
        .bind(now)
        .bind(Json(provenance.clone()))
        .fetch_one(tx.as_mut())
        .await?;
        let record = map_document_row(&row)?;

        insert_history(
            tx,
            HistoryInsert {
                document_id: new_id,
                project_id,
                action: "curated",
                status_after: "active",
                version: 1,
                actor_type: "system",
                actor_id: actor.to_owned(),
                actor_account_id: None,
                provenance: provenance.clone(),
                supersedes_id: None,
                superseded_by: None,
                note: None,
                now,
            },
        )
        .await
        .map_err(CuratorError::from)?;

        append_knowledge_event(
            tx,
            "knowledge.curated",
            project_id,
            QueueActor::System,
            json!({
                "document_id": new_id,
                "scope": guideline.scope.as_str(),
                "key": guideline.stable_key,
                "role_key": guideline.role_key,
                "version": 1,
                "supersedes_id": null,
                "actor": actor,
                "source": source,
                "origin": "curator",
            }),
            new_id,
            record.revision,
            now,
        )
        .await
        .map_err(map_service_to_curator)?;

        record_curator_audit(
            tx,
            "knowledge.curated",
            AuditOutcome::Success,
            &CuratorWriteInput {
                project_id,
                stable_key: guideline.stable_key.to_owned(),
                title: validated.title.clone(),
                summary: validated.summary.clone(),
                body: validated.body.clone(),
                citations: validated.citations.clone(),
                actor: actor.to_owned(),
                source: source.to_owned(),
                idempotency_key: None,
                now,
            },
            "knowledge_document",
            new_id,
            json!({
                "document_id": new_id,
                "scope": guideline.scope.as_str(),
                "stable_key": guideline.stable_key,
                "role_key": guideline.role_key,
                "version": 1,
                "supersedes_id": null,
                "actor": actor,
                "source": source,
                "origin": "curator",
            }),
        )
        .await?;

        documents.push(record);
    }

    Ok(GuidelinesSeedOutcome::Seeded { documents })
}

fn map_service_to_curator(error: crate::knowledge::model::KnowledgeServiceError) -> CuratorError {
    CuratorError::from(error)
}

#[allow(clippy::too_many_arguments)]
async fn record_curator_audit(
    tx: &mut Transaction<'_, sqlx::Postgres>,
    action: &'static str,
    outcome: AuditOutcome,
    input: &CuratorWriteInput,
    target_type: &'static str,
    target_id: Uuid,
    metadata: Value,
) -> Result<(), CuratorError> {
    let record = AuditRecord::custom(AuditActor::system(), action)
        .with_outcome(outcome)
        .with_project_id(input.project_id)
        .with_target_ref(target_type, target_id)
        .with_metadata(metadata);
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|error| {
            tracing::error!(
                error = %crate::audit::redact_log_message(&error.to_string()),
                "curator audit write failed"
            );
            CuratorError::Internal("audit write failed")
        })?;
    Ok(())
}

async fn record_curator_failure(
    tx: &mut Transaction<'_, sqlx::Postgres>,
    input: &CuratorWriteInput,
    mut metadata: Value,
) -> Result<(), CuratorError> {
    if let Some(object) = metadata.as_object_mut() {
        object.insert("origin".to_owned(), Value::String("curator".to_owned()));
        // Only include provenance actor when it passes the identifier/secret validator.
        if atrium_core::knowledge::validate_curator_provenance(&input.actor, "system").is_ok() {
            object.insert("actor".to_owned(), Value::String(input.actor.clone()));
        }
    }
    let record = AuditRecord::custom(AuditActor::system(), "knowledge.curated")
        .with_outcome(AuditOutcome::Failure)
        .with_project_id(input.project_id)
        .with_target_ref("project", input.project_id)
        .with_metadata(metadata);
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|error| {
            tracing::error!(
                error = %crate::audit::redact_log_message(&error.to_string()),
                "curator failure audit write failed"
            );
            CuratorError::Internal("audit write failed")
        })?;
    Ok(())
}
