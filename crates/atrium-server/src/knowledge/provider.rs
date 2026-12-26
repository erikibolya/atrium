//! Active knowledge slice provider for prompts and read APIs.
//!
//! The provider queries only `active` documents for one project, filters by project/role in the
//! pure core selector, applies canonical ordering, citations, redaction and byte caps, and converts
//! the result to P2-05 prompt renderer entries. Proposed, rejected, superseded and other-project
//! rows can never be returned.

use atrium_contracts::ids::{KnowledgeDocumentId, ProjectId, TeamId};
use atrium_contracts::knowledge::{
    KnowledgeActiveDocumentView, KnowledgeActiveSliceView, KnowledgeScope as WireScope,
};
use atrium_core::knowledge::{
    ActiveKnowledgeSlice, DocumentStatus, KnowledgeCaps, KnowledgeDocumentSnapshot,
    build_active_slice, is_curator_stable_key, is_goal_rule_key,
};
use atrium_core::prompt::KnowledgeEntry;
use atrium_core::redaction::RedactionConfig;
use sqlx::PgPool;
use uuid::Uuid;

use crate::knowledge::model::{KnowledgeDocumentRecord, KnowledgeServiceError};
use crate::knowledge::service::load_active_snapshots;

fn rule_slice(
    rules: &[KnowledgeDocumentSnapshot],
    project: &str,
    role: Option<&str>,
) -> Result<ActiveKnowledgeSlice, KnowledgeServiceError> {
    let slice = build_active_slice(
        rules,
        project,
        role,
        &KnowledgeCaps::default().with_max_slice_total_bytes(16 * 1024),
        &RedactionConfig::default(),
    );
    if slice.truncated {
        return Err(KnowledgeServiceError::RuleCapacity);
    }
    Ok(slice)
}

/// Check the exact prompt selection while the project lock and activation transaction
/// are still held. An overflowing approval rolls back, including any supersession.
pub(super) async fn check_rule_capacity(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    document: &KnowledgeDocumentRecord,
) -> Result<(), KnowledgeServiceError> {
    if !document.stable_key.as_deref().is_some_and(is_goal_rule_key)
        || document.status != DocumentStatus::Active
        || document.disabled_at.is_some()
        || document.archived_at.is_some()
    {
        return Ok(());
    }
    let mut teams = vec![document.team_id];
    if document.team_id.is_none() {
        let scoped: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT team_id FROM knowledge_documents WHERE project_id=$1
             AND team_id IS NOT NULL AND status='active' AND stable_key LIKE 'goal-rule-%'",
        )
        .bind(document.project_id)
        .fetch_all(tx.as_mut())
        .await?;
        teams.extend(scoped.into_iter().map(Some));
    }
    let project = document.project_id.to_string();
    for team in teams {
        let mut rules = load_active_snapshots(tx.as_mut(), document.project_id, team).await?;
        rules.retain(|d| d.stable_key.as_deref().is_some_and(is_goal_rule_key));
        for role in atrium_core::roles::CANONICAL_ROLE_KEYS {
            if document.role_key.as_deref().is_none_or(|key| key == role) {
                rule_slice(&rules, &project, Some(role))?;
            }
        }
    }
    Ok(())
}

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
        self.load_slice_for_team(project_id, role_key, None).await
    }

    /// Loads the bounded active slice for a project/role, optionally including one team's scoped
    /// knowledge in addition to project-wide entries.
    ///
    /// # Errors
    ///
    /// Returns a database or corrupt-row error.
    pub async fn load_slice_for_team(
        &self,
        project_id: Uuid,
        role_key: Option<&str>,
        team_id: Option<Uuid>,
    ) -> Result<ActiveKnowledgeSlice, KnowledgeServiceError> {
        let snapshots =
            load_active_snapshots(&mut *self.pool.acquire().await?, project_id, team_id).await?;
        Self::slice(snapshots, project_id, role_key)
    }

    /// The two prompts are part of the same claim. Select both audiences
    /// from a single read so an approval cannot appear in only one prompt.
    pub(crate) async fn claim_slices(
        conn: &mut sqlx::PgConnection,
        project_id: Uuid,
        team_id: Option<Uuid>,
        role_key: &str,
    ) -> Result<(ActiveKnowledgeSlice, ActiveKnowledgeSlice), KnowledgeServiceError> {
        let snapshots = load_active_snapshots(conn, project_id, team_id).await?;
        Ok((
            Self::slice(snapshots.clone(), project_id, Some(role_key))?,
            Self::slice(
                snapshots,
                project_id,
                Some(atrium_core::roles::REVIEWER_ROLE_KEY),
            )?,
        ))
    }

    fn slice(
        snapshots: Vec<KnowledgeDocumentSnapshot>,
        project_id: Uuid,
        role_key: Option<&str>,
    ) -> Result<ActiveKnowledgeSlice, KnowledgeServiceError> {
        // A busy project can exhaust the ordinary 8 KiB slice with run notes alone.
        // Reserve an independent bounded slice for human-approved planning rules.
        let (rules, snapshots): (Vec<_>, Vec<_>) = snapshots
            .into_iter()
            .partition(|d| d.stable_key.as_deref().is_some_and(is_goal_rule_key));
        let project_id_string = project_id.to_string();
        let extra = rule_slice(&rules, &project_id_string, role_key)?;
        let (guidelines, snapshots): (Vec<_>, Vec<_>) = snapshots.into_iter().partition(|d| {
            !extra.documents.is_empty()
                && d.stable_key.as_deref().is_some_and(is_curator_stable_key)
        });
        let mut slice = build_active_slice(
            &snapshots,
            &project_id_string,
            role_key,
            &KnowledgeCaps::default(),
            &RedactionConfig::default(),
        );
        if !extra.documents.is_empty() {
            let baseline = build_active_slice(
                &guidelines,
                &project_id_string,
                role_key,
                &KnowledgeCaps::default()
                    .with_max_slice_entry_bytes(8192)
                    .with_max_slice_total_bytes(40 * 1024),
                &RedactionConfig::default(),
            );
            slice.truncated |= baseline.truncated;
            slice.total_bytes += extra.total_bytes + baseline.total_bytes;
            slice.documents.extend(baseline.documents);
            slice.documents.extend(extra.documents);
        }
        Ok(slice)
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

    /// Loads team-scoped active knowledge converted to prompt renderer entries.
    ///
    /// # Errors
    ///
    /// Returns a database or corrupt-row error.
    pub async fn load_prompt_entries_for_team(
        &self,
        project_id: Uuid,
        role_key: Option<&str>,
        team_id: Option<Uuid>,
    ) -> Result<Vec<KnowledgeEntry>, KnowledgeServiceError> {
        let slice = self
            .load_slice_for_team(project_id, role_key, team_id)
            .await?;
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
        self.load_slice_view_for_team(project_id, role_key, None)
            .await
    }

    /// Loads the team-scoped active slice as the public wire read model.
    ///
    /// # Errors
    ///
    /// Returns a database, corrupt-row or internal conversion error.
    pub async fn load_slice_view_for_team(
        &self,
        project_id: Uuid,
        role_key: Option<&str>,
        team_id: Option<Uuid>,
    ) -> Result<KnowledgeActiveSliceView, KnowledgeServiceError> {
        let slice = self
            .load_slice_for_team(project_id, role_key, team_id)
            .await?;
        active_slice_to_view(&slice, project_id, team_id)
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
    team_id: Option<Uuid>,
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
            team_id: document.team_id.map(TeamId::from_uuid),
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
        team_id: team_id.map(TeamId::from_uuid),
        documents,
        total_bytes: slice.total_bytes,
        truncated: slice.truncated,
    })
}
