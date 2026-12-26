//! Design evidence is a reference to the shared artifact store. A matching
//! hash alone cannot establish which worker and command produced an output.

use std::collections::BTreeMap;

use atrium_contracts::renderer::{RenderArtifactKind, RenderManifest};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::artifacts::{ARTIFACT_COLUMNS, ArtifactRecord, ArtifactStore, map_artifact_row};
use crate::preview::serving::inspect_artifact_record;
use crate::queue::{CompleteCommandRequest, QueueError};

use super::worker::render_artifact_kind_label;

mod published;
pub(crate) use published::PublishedVariant;

/// Queue and decision writes hold the records until commit. A diagnostics
/// GET uses a repeatable-read, read-only snapshot and cannot take row locks.
pub(crate) struct Inspection<'a> {
    pub(super) store: Option<&'a ArtifactStore>,
    pub(super) locked: bool,
    /// Locks protect metadata, but the earliest retention deadline can pass
    /// while a claim is preparing prompts, waiting for funding or auditing.
    pub(super) expires_at: Option<OffsetDateTime>,
}

impl<'a> Inspection<'a> {
    pub(crate) fn locked(store: Option<&'a ArtifactStore>) -> Self {
        Self {
            store,
            locked: true,
            expires_at: None,
        }
    }

    pub(crate) fn expired(&self, now: OffsetDateTime) -> bool {
        self.expires_at.is_some_and(|end| end <= now)
    }

    pub(crate) fn ensure_current(&self, now: OffsetDateTime) -> crate::error::ApiResult<()> {
        if self.expired(now) {
            return Err(crate::api::http::conflict_error(
                "Design evidence expired. Refresh the study before continuing.",
            ));
        }
        Ok(())
    }

    pub(crate) fn require_store(&self) -> Result<&'a ArtifactStore, QueueError> {
        self.store
            .ok_or(QueueError::Internal("design artifact store"))
    }

    pub(crate) fn include_deadline(&mut self, deadline: Option<OffsetDateTime>) {
        if let Some(end) = deadline {
            self.expires_at = Some(self.limit(end));
        }
    }

    pub(super) fn snapshot(store: &'a ArtifactStore) -> Self {
        Self {
            store: Some(store),
            locked: false,
            expires_at: None,
        }
    }

    pub(super) const fn share(&self) -> &'static str {
        if self.locked { " FOR SHARE" } else { "" }
    }

    pub(super) fn limit(&self, deadline: OffsetDateTime) -> OffsetDateTime {
        self.expires_at.map_or(deadline, |end| end.min(deadline))
    }
}

/// Hash outside the async runtime. Keep the matching metadata row share
/// locked until the decision, claim, result or acceptance transaction commits.
async fn inspect(
    store: &ArtifactStore,
    record: ArtifactRecord,
    now: OffsetDateTime,
) -> Result<Option<ArtifactRecord>, QueueError> {
    let store = store.clone();
    let checked =
        tokio::task::spawn_blocking(move || inspect_artifact_record(&store, Some(record), now))
            .await
            .map_err(|_| QueueError::Internal("artifact inspection interrupted"))?;
    Ok(if checked.state.is_available() {
        checked.record
    } else {
        None
    })
}

pub(crate) async fn load_project_artifact(
    connection: &mut PgConnection,
    inspection: &mut Inspection<'_>,
    project_id: Uuid,
    artifact_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<ArtifactRecord>, QueueError> {
    let Some(store) = inspection.store else {
        return Ok(None);
    };
    let sql = format!(
        "SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE id=$1 AND project_id=$2{}",
        inspection.share()
    );
    let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(artifact_id)
        .bind(project_id)
        .fetch_optional(connection)
        .await?
    else {
        return Ok(None);
    };
    let record = map_artifact_row(&row).map_err(|_| QueueError::CorruptRow("design artifact"))?;
    let available = inspect(store, record, now).await?;
    if let Some(record) = &available {
        inspection.include_deadline(record.retention_until);
    }
    Ok(available)
}

/// All declared paths must resolve before publishing even the first variant.
/// A command can upload identical bytes for several paths. Each path still
/// keeps its own manifest entry; never search other commands for a substitute.
pub(crate) async fn resolve_manifest(
    connection: &mut PgConnection,
    inspection: &mut Inspection<'_>,
    project_id: Uuid,
    request: &CompleteCommandRequest,
    manifest: &RenderManifest,
    now: OffsetDateTime,
) -> Result<Option<BTreeMap<String, ArtifactRecord>>, QueueError> {
    let store = inspection.require_store()?;
    let mut resolved = BTreeMap::new();
    let sql = format!(
        "SELECT {ARTIFACT_COLUMNS} FROM artifacts
         WHERE project_id=$1 AND worker_command_id=$2 AND worker_id=$3 AND source='worker'
           AND sha256=$4 AND size_bytes=$5 AND mime=$6 AND kind=$7
           AND deleted_at IS NULL AND purged_at IS NULL
           AND (retention_until IS NULL OR retention_until>$8)
         ORDER BY created_at DESC,id DESC LIMIT 1 FOR SHARE"
    );
    for artifact in &manifest.artifacts {
        let Ok(size) = i64::try_from(artifact.size_bytes) else {
            return Ok(None);
        };
        let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
            .bind(project_id)
            .bind(request.command_id)
            .bind(request.worker_id)
            .bind(artifact.sha256.as_str())
            .bind(size)
            .bind(&artifact.mime)
            .bind(render_artifact_kind_label(artifact.kind))
            .bind(now)
            .fetch_optional(&mut *connection)
            .await?
        else {
            return Ok(None);
        };
        let record = map_artifact_row(&row).map_err(|_| QueueError::CorruptRow("design upload"))?;
        let Some(record) = inspect(store, record, now).await? else {
            return Ok(None);
        };
        inspection.include_deadline(record.retention_until);
        resolved.insert(artifact.path.clone(), record);
    }
    for variant in &manifest.variants {
        for path in &variant.artifact_paths {
            let Some(entry) = manifest.artifacts.iter().find(|item| item.path == *path) else {
                return Ok(None);
            };
            if entry
                .variant_id
                .as_ref()
                .is_some_and(|id| id != &variant.id)
                || (*path == variant.preview_path && entry.kind != RenderArtifactKind::PreviewHtml)
                || (variant.screenshot_path.as_ref() == Some(path)
                    && entry.kind != RenderArtifactKind::Screenshot)
            {
                return Ok(None);
            }
        }
    }
    Ok(Some(resolved))
}
