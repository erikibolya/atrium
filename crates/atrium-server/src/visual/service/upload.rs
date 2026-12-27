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

use crate::api::http::body_validation_failed;
use crate::artifacts::service::{PendingBlob, store_error};
use crate::artifacts::{ArtifactService, ArtifactStore, StagedUpload, storage_key_for};
use crate::error::{ApiError, ApiResult};
use crate::visual::media::{
    ParsedCaptureUpload, detect_and_validate_media, parse_and_scrub_trace, visual_config,
};
use crate::visual::repo;
use crate::visual::write::CaptureWrite;

pub(super) struct PreparedUpload {
    pub request_hash: String,
    pub parts: Vec<UploadPartMetadata>,
    pub trace: Option<TraceSummary>,
    files: Vec<StagedUpload>,
}

impl PreparedUpload {
    pub async fn prepare(store: &ArtifactStore, upload: ParsedCaptureUpload) -> ApiResult<Self> {
        let store = store.clone();
        tokio::task::spawn_blocking(move || Self::stage(&store, &upload))
            .await
            .map_err(|_| ApiError::internal_error())?
    }

    fn stage(store: &ArtifactStore, upload: &ParsedCaptureUpload) -> ApiResult<Self> {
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
            request_hash: String::new(),
            parts: Vec::with_capacity(2),
            trace: None,
            files: Vec::with_capacity(2),
        };
        if let Some(bytes) = &upload.media {
            let detected = detect_and_validate_media(
                metadata.kind,
                metadata.media.width,
                metadata.media.height,
                bytes,
                config,
            )?;
            prepared.add(store, "media", detected.mime, bytes)?;
        } else if metadata.kind != CaptureKind::Trace {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/media",
                "required",
                "A media file part is required.",
            )]));
        }
        // Keep the existing request fingerprint, including the original
        // (pre-redaction) trace hash. Avoid hashing a large video twice.
        prepared.request_hash = super::upload_request_hash(upload, prepared.files.first())?;
        if let Some(trace) = scrubbed {
            prepared.add(
                store,
                "trace",
                "application/json".to_owned(),
                &trace.canonical_bytes,
            )?;
            prepared.trace = Some(trace.summary);
        }
        Ok(prepared)
    }

    fn add(
        &mut self,
        store: &ArtifactStore,
        name: &str,
        mime: String,
        bytes: &[u8],
    ) -> ApiResult<()> {
        let mut file = store.stage_upload().map_err(|e| store_error(&e))?;
        file.append(bytes)
            .and_then(|()| file.finish())
            .map_err(|e| store_error(&e))?;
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
