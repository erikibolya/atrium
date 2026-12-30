//! Validate the bounded multipart input before locking a project. Only a
//! scrubbed trace may reach staging, including when it is the only part.

use atrium_contracts::capture::CaptureKind;
use atrium_contracts::ids::{ArtifactId, Sha256Hash};
use atrium_contracts::validation::ValidationIssue;
use atrium_contracts::visual::UploadPartMetadata;
use atrium_core::redaction::RedactionConfig;
use atrium_core::visual::TraceSummary;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::{body_validation_failed, database_error};
use crate::artifacts::service::{PendingBlob, PublishedBlobs, store_error};
use crate::artifacts::{ArtifactService, ArtifactStore, StagedUpload, storage_key_for};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::visual::derivation::{self, Preview};
use crate::visual::media::{
    ParsedCaptureUpload, detect_media, parse_and_scrub_trace, validate_staged_video, visual_config,
};
use crate::visual::repo;
use crate::visual::write::CaptureWrite;

// Field order is significant: remove newly installed files before dropping
// the transaction that holds their per-hash locks. This also applies if the
// request goes away while the blocking task is running or returning its result.
pub(super) struct Publication {
    pub files: Vec<PublishedBlobs>,
    pub tx: Transaction<'static, Postgres>,
}

impl Publication {
    pub async fn finish(
        mut self,
        write: &CaptureWrite<'_>,
        capability: Capability,
        expiry: Option<OffsetDateTime>,
        pending: Vec<PendingBlob>,
    ) -> ApiResult<()> {
        write.check(&mut self.tx, capability, None, expiry).await?;
        // Promotion rehashes the staged file and any deduplicated destination.
        // Move the entire publication, including previews, across this await.
        let store = write.state.artifact_store().clone();
        let mut published = tokio::task::spawn_blocking(move || {
            self.files.push(PendingBlob::publish_all(&store, pending)?);
            Ok::<_, ApiError>(self)
        })
        .await
        .map_err(|_| ApiError::internal_error())??;
        write
            .check(&mut published.tx, capability, None, expiry)
            .await?;
        for files in published.files {
            files.before_commit();
        }
        published.tx.commit().await.map_err(|e| database_error(&e))
    }
}

pub(super) struct PreparedUpload {
    pub request_hash: String,
    pub video_error: Option<ApiError>,
    pub parts: Vec<UploadPartMetadata>,
    pub trace: Option<TraceSummary>,
    pub previews: Vec<Preview>,
    files: Vec<StagedUpload>,
}

impl PreparedUpload {
    pub async fn prepare(store: &ArtifactStore, upload: ParsedCaptureUpload) -> ApiResult<Self> {
        let store = store.clone();
        tokio::task::spawn_blocking(move || Self::stage(&store, upload))
            .await
            .map_err(|_| ApiError::internal_error())?
    }

    fn stage(store: &ArtifactStore, upload: ParsedCaptureUpload) -> ApiResult<Self> {
        let config = visual_config();
        let metadata = &upload.metadata;
        let scrubbed = upload
            .trace
            .as_deref()
            .map(|bytes| parse_and_scrub_trace(bytes, &config.caps, &RedactionConfig::default()))
            .transpose()?;
        if metadata.kind == CaptureKind::Trace && scrubbed.is_none() {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/trace",
                "required",
                "A trace JSON part is required for trace captures.",
            )]));
        }
        let mut prepared = Self {
            // Fingerprint the streamed digest and the original, pre-redaction
            // trace exactly as before. Only the scrubbed trace goes to disk.
            request_hash: super::upload_request_hash(&upload)?,
            video_error: None,
            parts: Vec::with_capacity(2),
            trace: None,
            previews: Vec::new(),
            files: Vec::with_capacity(2),
        };
        if let Some(mut file) = upload.media {
            let mut reader = file.finish_reader().map_err(|e| store_error(&e))?;
            let detected = detect_media(
                metadata.kind,
                metadata.media.width,
                metadata.media.height,
                &mut reader,
                file.size_bytes(),
                config,
            )?;
            // Only defer metadata mismatches for historical receipts. Actual
            // disk errors fail preparation, even on a duplicate request.
            match validate_staged_video(
                &detected,
                &mut reader,
                file.size_bytes(),
                &metadata.annotations,
                config,
            ) {
                Err(error) if error.status().is_server_error() => return Err(error),
                Err(error) => prepared.video_error = Some(error),
                Ok(()) => {
                    prepared.previews =
                        derivation::prepare(store, config, metadata, &detected, &file, &mut reader);
                }
            }
            prepared.add("media", detected.mime, file)?;
        } else if metadata.kind != CaptureKind::Trace {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/media",
                "required",
                "A media file part is required.",
            )]));
        }
        if let Some(trace) = scrubbed {
            let mut file = store.stage_upload().map_err(|e| store_error(&e))?;
            file.append(&trace.canonical_bytes)
                .and_then(|()| file.finish())
                .map_err(|e| store_error(&e))?;
            prepared.add("trace", "application/json".to_owned(), file)?;
            prepared.trace = Some(trace.summary);
        }
        Ok(prepared)
    }

    fn add(&mut self, name: &str, mime: String, file: StagedUpload) -> ApiResult<()> {
        self.parts.push(UploadPartMetadata {
            part_name: name.to_owned(),
            artifact_id: ArtifactId::from_uuid(Uuid::now_v7()),
            mime,
            size_bytes: file.size_bytes(),
            sha256: Sha256Hash::parse(&file.content_hash())
                .map_err(|_| ApiError::internal_error())?,
        });
        self.files.push(file);
        Ok(())
    }

    pub async fn record(
        &mut self,
        tx: &mut Transaction<'_, Postgres>,
        write: &CaptureWrite<'_>,
        task: Option<Uuid>,
        run: Option<Uuid>,
        now: OffsetDateTime,
        retention: Option<OffsetDateTime>,
    ) -> ApiResult<Vec<PendingBlob>> {
        let service = ArtifactService::new(
            write.state.pool().clone(),
            write.state.artifact_store().clone(),
        );
        let bytes = self
            .parts
            .iter()
            .try_fold(0_u64, |total, part| total.checked_add(part.size_bytes))
            .and_then(|n| i64::try_from(n).ok())
            .ok_or_else(ApiError::internal_error)?;
        let count = i64::try_from(self.parts.len()).map_err(|_| ApiError::internal_error())?;
        service
            .enforce_quota_in_tx(tx, write.project_id, bytes, count)
            .await?;
        let mut pending = Vec::with_capacity(self.parts.len());
        for (part, file) in self.parts.iter().zip(self.files.drain(..)) {
            let trace = part.part_name == "trace";
            let storage_key = storage_key_for(&file.sha256_hex());
            pending.push(PendingBlob::lock(tx, file).await?);
            repo::insert_artifact_in_tx(
                tx,
                part.artifact_id.as_uuid(),
                write.project_id,
                task,
                run,
                Some(write.actor.account_id),
                super::generated_filename(&part.mime, trace),
                &part.mime,
                part.size_bytes,
                part.sha256.as_str(),
                &storage_key,
                if trace {
                    "capture_trace"
                } else {
                    "capture_media"
                },
                now,
                retention,
            )
            .await?;
        }
        Ok(pending)
    }
}
