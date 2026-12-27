//! A Brief import is one publication, including an optional thumbnail.
//! The caller holds the project, document and global quota locks. An exact
//! reimport can repair bytes but cannot revive a deleted or expired record.

use super::{
    ARTIFACT_COLUMNS, Actor, ApiError, ApiResult, AppState, ArtifactService, BriefImageView,
    Capability, IMAGE_MIME_TYPES, ImageRecord, MutationCredential, OffsetDateTime, Postgres,
    RequestContext, StagedUpload, Transaction, Uuid, artifact_actor, build_image_view,
    database_error, map_artifact_row,
};
use crate::api::http::{conflict_error, datetime_from_timestamp, lock_error};
use crate::artifacts::service::{PendingBlob, require_unexpired};
use crate::artifacts::{IngestInput, parse_content_hash, storage_key_for};

fn unavailable() -> ApiError {
    conflict_error("The original image or its preview is missing, expired or changed.")
}

pub(super) struct Publication<'a> {
    state: &'a AppState,
    actor: &'a Actor<'a>,
    context: &'a RequestContext,
    project: Uuid,
    credential: MutationCredential<'a>,
    files: Vec<PendingBlob>,
    expiry: Option<OffsetDateTime>,
}

impl<'a> Publication<'a> {
    pub(super) fn new(
        state: &'a AppState,
        actor: &'a Actor<'a>,
        context: &'a RequestContext,
        project: Uuid,
        credential: MutationCredential<'a>,
    ) -> Self {
        Self {
            state,
            actor,
            context,
            project,
            credential,
            files: Vec::new(),
            expiry: None,
        }
    }

    fn retain_until(&mut self, end: Option<OffsetDateTime>) {
        self.expiry = self.expiry.into_iter().chain(end).min();
    }

    pub(super) async fn reuse(
        &mut self,
        tx: &mut Transaction<'_, Postgres>,
        id: Uuid,
        candidate: Option<StagedUpload>,
        original_mime: Option<&str>,
    ) -> ApiResult<()> {
        let sql = format!(
            "SELECT {ARTIFACT_COLUMNS} FROM artifacts
             WHERE project_id=$1 AND id=$2 AND deleted_at IS NULL AND purged_at IS NULL
             AND NOT active_content FOR SHARE NOWAIT"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(self.project)
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|e| lock_error(&e))?
            .ok_or_else(unavailable)?;
        let file = map_artifact_row(&row)?;
        require_unexpired(file.retention_until, self.state.auth().now())?;
        if !IMAGE_MIME_TYPES.contains(&file.mime.as_str())
            || original_mime.is_some_and(|mime| file.mime != mime)
            || file.storage_key
                != storage_key_for(parse_content_hash(&file.sha256).map_err(|_| unavailable())?)
        {
            return Err(unavailable());
        }
        self.retain_until(file.retention_until);
        // A client may supply a different thumbnail on reimport. Ignore it
        // only if the existing thumbnail still verifies at publication.
        if let Some(staged) = candidate
            .filter(|f| f.content_hash() == file.sha256 && f.size_bytes() == file.size_bytes)
        {
            self.files.push(PendingBlob::lock(tx, staged).await?);
        } else if original_mime.is_some() {
            return Err(unavailable());
        }
        Ok(())
    }

    pub(super) async fn stage(
        &mut self,
        tx: &mut Transaction<'_, Postgres>,
        staged: StagedUpload,
        filename: &str,
        kind: &str,
        mime: &str,
    ) -> ApiResult<Uuid> {
        let now = self.state.auth().now();
        let existing: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM artifacts WHERE project_id=$1 AND sha256=$2 AND mime=$3
             AND size_bytes=$4 AND deleted_at IS NULL AND purged_at IS NULL AND NOT active_content
             AND (retention_until IS NULL OR retention_until>$5)
             ORDER BY created_at,id LIMIT 1 FOR SHARE NOWAIT",
        )
        .bind(self.project)
        .bind(staged.content_hash())
        .bind(mime)
        .bind(i64::try_from(staged.size_bytes()).map_err(|_| unavailable())?)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|e| lock_error(&e))?;
        if let Some(id) = existing {
            self.reuse(tx, id, Some(staged), Some(mime)).await?;
            return Ok(id);
        }
        let service = ArtifactService::new(
            self.state.pool().clone(),
            self.state.artifact_store().clone(),
        );
        let input = IngestInput {
            project_id: self.project,
            task_id: None,
            run_id: None,
            filename: filename.to_owned(),
            kind: Some(kind.to_owned()),
            source: kind.to_owned(),
            retention_until: None,
            actor: artifact_actor(self.actor),
        };
        let (view, blob) = service
            .stage_user_in_tx(tx, staged, input, now, Some(self.context), None)
            .await?;
        self.retain_until(
            view.retention_until
                .map(datetime_from_timestamp)
                .transpose()?,
        );
        self.files.push(blob);
        Ok(view.artifact.id.as_uuid())
    }

    async fn check(&self, tx: &mut Transaction<'_, Postgres>) -> ApiResult<()> {
        self.credential
            .check(self.state, tx.as_mut(), self.project, Capability::TaskWrite)
            .await?;
        let now = self
            .credential
            .check(
                self.state,
                tx.as_mut(),
                self.project,
                Capability::ArtifactWrite,
            )
            .await?;
        require_unexpired(self.expiry, now)
    }

    pub(super) async fn commit(
        mut self,
        mut tx: Transaction<'_, Postgres>,
        image: &ImageRecord,
    ) -> ApiResult<BriefImageView> {
        self.check(&mut tx).await?;
        let published =
            PendingBlob::publish_all(self.state.artifact_store(), std::mem::take(&mut self.files))?;
        let view = build_image_view(
            self.state,
            tx.as_mut(),
            image,
            self.state.auth().now(),
            true,
        )
        .await?;
        if !view.available || (image.preview_artifact_id.is_some() && !view.preview_available) {
            return Err(unavailable());
        }
        self.check(&mut tx).await?;
        published.before_commit();
        tx.commit().await.map_err(|e| database_error(&e))?;
        Ok(view)
    }
}
