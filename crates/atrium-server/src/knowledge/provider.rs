//! Active knowledge slice provider for prompts and read APIs.
//!
//! The provider queries only `active` documents for one project, filters by project/role in the
//! pure core selector, applies canonical ordering, citations, redaction and byte caps, and converts
//! the result to P2-05 prompt renderer entries. Proposed, rejected, superseded and other-project
//! rows can never be returned.

use atrium_contracts::ids::{KnowledgeDocumentId, ProjectId};
use atrium_contracts::knowledge::{
    KnowledgeActiveDocumentView, KnowledgeActiveSliceView, KnowledgeScope as WireScope,
};
use atrium_core::knowledge::{ActiveKnowledgeSlice, KnowledgeCaps, build_active_slice};
use atrium_core::prompt::KnowledgeEntry;
use atrium_core::redaction::RedactionConfig;
use sqlx::PgPool;
use uuid::Uuid;

use crate::knowledge::model::KnowledgeServiceError;
use crate::knowledge::service::load_active_snapshots;

/// PostgreSQL-backed active knowledge slice provider.
#[derive(Debug, Clone)]
pub struct ActiveKnowledgeProvider {
    pool: PgPool,
}

impl ActiveKnowledgeProvider {
    /// Creates a provider over the shared connection pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Loads the bounded, redacted, deterministically ordered active slice for a project/role.
    ///
    /// `role_key` selects role-scoped guidance for that canonical role plus all project-scoped
    /// guidance; `None` selects project-scoped guidance only.
    ///
    /// # Errors
    ///
    /// Returns a database or corrupt-row error.
    pub async fn load_slice(
        &self,
        project_id: Uuid,
        role_key: Option<&str>,
    ) -> Result<ActiveKnowledgeSlice, KnowledgeServiceError> {
        let snapshots = load_active_snapshots(&self.pool, project_id).await?;
        let project_id_string = project_id.to_string();
        Ok(build_active_slice(
            &snapshots,
            &project_id_string,
            role_key,
            &KnowledgeCaps::default(),
            &RedactionConfig::default(),
        ))
    }

    /// Loads active knowledge converted to P2-05 prompt renderer entries.
    ///
    /// # Errors
    ///
    /// Returns a database or corrupt-row error.
    pub async fn load_prompt_entries(
        &self,
        project_id: Uuid,
        role_key: Option<&str>,
    ) -> Result<Vec<KnowledgeEntry>, KnowledgeServiceError> {
        let slice = self.load_slice(project_id, role_key).await?;
        Ok(slice.to_prompt_entries())
    }

    /// Loads the active slice as the public wire read model.
    ///
    /// # Errors
    ///
    /// Returns a database, corrupt-row or internal conversion error.
    pub async fn load_slice_view(
        &self,
        project_id: Uuid,
        role_key: Option<&str>,
    ) -> Result<KnowledgeActiveSliceView, KnowledgeServiceError> {
        let slice = self.load_slice(project_id, role_key).await?;
        active_slice_to_view(&slice, project_id)
    }
}

/// Converts a core active slice to the additive contracts read model.
///
/// # Errors
///
/// Returns an internal error when a stored document id is not a canonical `UUIDv7` string.
pub fn active_slice_to_view(
    slice: &ActiveKnowledgeSlice,
    project_id: Uuid,
) -> Result<KnowledgeActiveSliceView, KnowledgeServiceError> {
    let mut documents = Vec::with_capacity(slice.documents.len());
    for document in &slice.documents {
        let id = KnowledgeDocumentId::parse(&document.document_id)
            .map_err(|_| KnowledgeServiceError::CorruptRow("document id"))?;
        documents.push(KnowledgeActiveDocumentView {
            document_id: id,
            stable_key: document.stable_key.clone(),
            scope: WireScope::from(document.scope),
            role_key: document.role_key.clone(),
            title: document.title.clone(),
            summary: document.summary.clone(),
            body: document.body.clone(),
            citations: document.citations.iter().cloned().map(Into::into).collect(),
            content_bytes: document.content_bytes,
            revision: document.revision,
        });
    }
    Ok(KnowledgeActiveSliceView {
        project_id: ProjectId::from_uuid(project_id),
        role_key: slice.role_key.clone(),
        documents,
        total_bytes: slice.total_bytes,
        truncated: slice.truncated,
    })
}
