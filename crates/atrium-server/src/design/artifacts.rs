//! Design evidence is a reference to the shared artifact store. A matching
//! hash alone cannot establish which worker and command produced an output.

use std::collections::BTreeMap;

use atrium_contracts::renderer::{RenderArtifactKind, RenderManifest};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::artifacts::{
    ARTIFACT_COLUMNS, ArtifactRecord, ArtifactStore, VerifiedFiles, map_artifact_row,
};
use crate::preview::serving::inspect_artifact_record;
use crate::queue::evidence::Guard;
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
    pub(super) files: Option<VerifiedFiles>,
    /// A rebuild can also fund the linked implementation. Its own Capture
    /// inputs are independent of the source image and the renderer's files.
    pub(super) admission: Option<Guard>,
}

impl<'a> Inspection<'a> {
    pub(crate) fn locked(store: Option<&'a ArtifactStore>) -> Self {
        Self {
            store,
            locked: true,
            files: None,
            admission: None,
        }
    }

    pub(crate) fn expired(&self, now: OffsetDateTime) -> bool {
        self.files.as_ref().is_some_and(|files| files.expired(now))
            || self
                .admission
                .as_ref()
                .is_some_and(|guard| guard.ensure_current(now).is_err())
    }

    /// Dispatch and lease recovery commit an entire batch together. Keep
    /// both the study source and any implementation admission until then.
    pub(super) fn into_guards(self) -> impl Iterator<Item = Guard> {
        self.files
            .map(Guard::design)
            .into_iter()
            .chain(self.admission)
    }

    pub(crate) async fn available(&self) -> Result<bool, QueueError> {
        if let Some(guard) = &self.admission
            && !guard.available().await?
        {
            return Ok(false);
        }
        match &self.files {
            Some(files) => files.available().await,
            None => Ok(true),
        }
    }

    pub(crate) async fn verify_files(&self) -> Result<(), QueueError> {
        if !self.available().await? {
            return Err(QueueError::Conflict(super::handoff::UNAVAILABLE));
        }
        Ok(())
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

    fn include(&mut self, store: &ArtifactStore, record: &ArtifactRecord) {
        self.files
            .get_or_insert_with(|| VerifiedFiles::new(store))
            .include(record);
    }

    pub(super) fn snapshot(store: &'a ArtifactStore) -> Self {
        Self {
            store: Some(store),
            locked: false,
            files: None,
            admission: None,
        }
    }

    pub(super) const fn share(&self) -> &'static str {
        if self.locked { " FOR SHARE" } else { "" }
    }

    pub(super) fn limit(&self, deadline: OffsetDateTime) -> OffsetDateTime {
        self.files
            .as_ref()
            .and_then(|files| files.expires_at)
            .map_or(deadline, |end| end.min(deadline))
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
        inspection.include(store, record);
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
        inspection.include(store, &record);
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
