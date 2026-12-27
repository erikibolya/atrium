//! Shared content-addressed artifact blob store, metadata, quotas, retention and cleanup (P4-01).
//!
//! This module takes over and extends the P2-07 minimal artifact metadata/store/HTTP routes
//! compatibly:
//!
//! - `storage` owns the canonical root, atomic streamed staging/commit, content-addressed blob
//!   layout, path containment/symlink rejection, MIME magic-byte sniffing/allowlist, filename
//!   validation, bounded media header caps, secret scanning and temp/orphan file scanning;
//! - `model` owns artifact metadata records/views, actors, quota and cleanup models;
//! - `service` owns transactional PostgreSQL ingestion, quota enforcement, soft-delete/restore,
//!   retention, worker-leased ingestion, cleanup/GC and quota overrides;
//! - `backup` owns backup/restore verification counts/hash checks (see `BACKUP.md`);
//! - `handlers` owns the compatible P2 routes plus additive project/artifact/worker routes.
//!
//! Design Studio (P4-06), preview/recovery (P4-07) and visual capture (P5) reference artifact IDs
//! through this single store; they never create a second blob store or duplicate artifact tables.

mod backup;
mod evidence;
mod handlers;
pub mod model;
pub mod service;
pub mod storage;

pub(crate) use evidence::VerifiedFiles;
pub(crate) use handlers::authorize_brief_blobs;

use atrium_contracts::artifacts::ArtifactView;
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::error::ApiResult;

pub use backup::{
    BackupVerificationReport, backup_metadata_digest, backup_scratch_name, verify_backup,
};
pub use model::{
    ARTIFACT_COLUMNS, ArtifactActor, ArtifactListFilter, ArtifactMetadataView, ArtifactPageView,
    ArtifactRecord, CleanupPolicy, CleanupReport, EffectiveQuota, IngestInput, WorkerIngestInput,
    map_artifact_row,
};
pub use service::{
    ARTIFACT_LIST_DEFAULT_LIMIT, ARTIFACT_LIST_MAX_LIMIT, ArtifactService, parse_kind_field,
};
pub use storage::{
    ALLOWED_MIME_TYPES, ARTIFACT_DEFAULT_RETENTION_SECONDS_ENV, ARTIFACT_DOCUMENT_MAX_BYTES_ENV,
    ARTIFACT_IMAGE_MAX_BYTES_ENV, ARTIFACT_JSON_MAX_BYTES_ENV, ARTIFACT_MAX_BYTES_ENV,
    ARTIFACT_PROJECT_QUOTA_BYTES_ENV, ARTIFACT_PROJECT_QUOTA_COUNT_ENV, ARTIFACT_ROOT_ENV,
    ARTIFACT_SOFT_DELETE_GRACE_SECONDS_ENV, ARTIFACT_TEXT_MAX_BYTES_ENV,
    ARTIFACT_TOMBSTONE_RETENTION_SECONDS_ENV, ARTIFACT_TOTAL_QUOTA_BYTES_ENV,
    ARTIFACT_TOTAL_QUOTA_COUNT_ENV, ARTIFACT_VIDEO_MAX_BYTES_ENV, ArtifactConfig,
    ArtifactInspectionError, ArtifactStore, ArtifactStoreError, BlobRemoval,
    DEFAULT_ARTIFACT_MAX_BYTES, DEFAULT_DOCUMENT_MAX_BYTES, DEFAULT_IMAGE_MAX_BYTES,
    DEFAULT_JSON_MAX_BYTES, DEFAULT_MAX_IMAGE_DIMENSION, DEFAULT_MAX_IMAGE_PIXELS,
    DEFAULT_MAX_VIDEO_DIMENSION, DEFAULT_MAX_VIDEO_DURATION_MS,
    DEFAULT_ORPHAN_TEMP_MAX_AGE_SECONDS, DEFAULT_PROJECT_QUOTA_BYTES, DEFAULT_PROJECT_QUOTA_COUNT,
    DEFAULT_SOFT_DELETE_GRACE_SECONDS, DEFAULT_TEXT_MAX_BYTES, DEFAULT_TOMBSTONE_RETENTION_SECONDS,
    DEFAULT_TOTAL_QUOTA_BYTES, DEFAULT_TOTAL_QUOTA_COUNT, DEFAULT_VIDEO_MAX_BYTES,
    InspectedArtifact, MULTIPART_OVERHEAD_BYTES, MediaInfo, StagedUpload, StoredBlob,
    StoredBlobCheck, StoredBlobProbe, ascii_filename_fallback, content_sha256, detect_mime,
    detect_upload_mime, encode_content_disposition_filename, is_active_content_mime,
    is_allowed_mime, is_valid_storage_key, parse_content_hash, sanitize_filename,
    scan_bytes_for_secrets, sha256_hex, storage_key_for, validate_filename, validate_kind,
    validate_media_constraints, validate_sha256_hex, validate_storage_key,
};

/// Returns the artifact router merged by [`crate::api::router`].
pub(crate) fn router() -> axum::Router<AppState> {
    handlers::router()
}

/// Lists non-deleted artifact metadata for one run (newest first, bounded to 100 rows).
///
/// # Errors
///
/// Returns a redacted internal error when PostgreSQL fails or a stored row is malformed.
pub async fn list_artifacts_for_run(pool: &PgPool, run_id: Uuid) -> ApiResult<Vec<ArtifactView>> {
    handlers::list_artifacts_for_run(pool, run_id).await
}
