//! Backup/snapshot verification helpers for the artifact metadata + blob-root pair (P4-01).
//!
//! Backup operations themselves are operational (PostgreSQL dump + blob-root snapshot under a
//! restricted/encrypted location); see `BACKUP.md` in this module. This file provides the
//! deterministic verification routine used by restore drills, ops jobs and tests: it compares
//! metadata counts/bytes with stored files, verifies sha256/size of every referenced blob, and
//! reports missing/corrupted/orphan/temp counts without revealing storage paths.

use std::collections::HashSet;

use serde::Serialize;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::artifacts::storage::{
    ArtifactStore, ArtifactStoreError, StoredBlobCheck, parse_content_hash,
};
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Verification report for an artifact metadata snapshot + canonical blob root.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BackupVerificationReport {
    /// Total metadata rows (including soft-deleted and purged tombstones).
    pub total_artifacts: u64,
    /// Active metadata rows (not soft-deleted, not purged).
    pub active_artifacts: u64,
    /// Soft-deleted metadata rows awaiting purge.
    pub soft_deleted_artifacts: u64,
    /// Purged metadata tombstones retained for audit.
    pub purged_artifacts: u64,
    /// Logical metadata bytes of non-purged artifacts.
    pub total_metadata_bytes: u64,
    /// Distinct referenced blob keys (non-purged metadata rows).
    pub referenced_blobs: u64,
    /// Referenced blobs whose size and SHA-256 verified successfully.
    pub verified_blobs: u64,
    /// Referenced blobs that were missing on disk.
    pub missing_blobs: u64,
    /// Referenced blobs whose content hash did not match metadata.
    pub hash_mismatches: u64,
    /// Referenced blobs whose byte size did not match metadata.
    pub size_mismatches: u64,
    /// Referenced blobs that were symlinks/escaped the canonical root.
    pub unsafe_blobs: u64,
    /// Regular blob files discovered under the canonical root.
    pub stored_blobs: u64,
    /// Total bytes of regular blob files discovered under the canonical root.
    pub stored_bytes: u64,
    /// Stored blob files not referenced by any non-purged metadata row.
    pub orphan_blobs: u64,
    /// Total bytes of orphan blob files.
    pub orphan_bytes: u64,
    /// Temporary upload files present under the canonical root at verification time.
    pub temp_files: u64,
}

impl BackupVerificationReport {
    /// Returns true when every referenced blob exists with matching size and SHA-256 and no
    /// symlink/unsafe path was observed. Orphan/temp files are warnings tracked separately.
    #[must_use]
    pub const fn is_healthy(&self) -> bool {
        self.missing_blobs == 0
            && self.hash_mismatches == 0
            && self.size_mismatches == 0
            && self.unsafe_blobs == 0
    }
}

/// Verifies metadata counts against stored blobs and checks every referenced blob's hash/size.
///
/// # Errors
///
/// Returns redacted storage/database errors; never includes paths or file contents.
#[allow(clippy::too_many_lines)]
pub async fn verify_backup(
    pool: &PgPool,
    store: &ArtifactStore,
) -> ApiResult<BackupVerificationReport> {
    let row = sqlx::query(
        "SELECT \
            count(*)::bigint AS total_artifacts, \
            count(*) FILTER (WHERE deleted_at IS NULL AND purged_at IS NULL)::bigint \
                AS active_artifacts, \
            count(*) FILTER (WHERE deleted_at IS NOT NULL AND purged_at IS NULL)::bigint \
                AS soft_deleted_artifacts, \
            count(*) FILTER (WHERE purged_at IS NOT NULL)::bigint AS purged_artifacts, \
            COALESCE(sum(size_bytes) FILTER (WHERE purged_at IS NULL), 0)::bigint \
                AS total_metadata_bytes \
         FROM artifacts",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| db_error(&error))?;
    let mut report = BackupVerificationReport {
        total_artifacts: non_negative(
            row.try_get("total_artifacts")
                .map_err(|_| ApiError::internal_error())?,
        ),
        active_artifacts: non_negative(
            row.try_get("active_artifacts")
                .map_err(|_| ApiError::internal_error())?,
        ),
        soft_deleted_artifacts: non_negative(
            row.try_get("soft_deleted_artifacts")
                .map_err(|_| ApiError::internal_error())?,
        ),
        purged_artifacts: non_negative(
            row.try_get("purged_artifacts")
                .map_err(|_| ApiError::internal_error())?,
        ),
        total_metadata_bytes: non_negative(
            row.try_get("total_metadata_bytes")
                .map_err(|_| ApiError::internal_error())?,
        ),
        ..BackupVerificationReport::default()
    };

    let referenced_rows = sqlx::query(
        "SELECT storage_key, sha256, max(size_bytes)::bigint AS size_bytes \
         FROM artifacts WHERE purged_at IS NULL GROUP BY storage_key, sha256",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| db_error(&error))?;
    let mut referenced = HashSet::new();
    for row in &referenced_rows {
        let storage_key: String = row
            .try_get("storage_key")
            .map_err(|_| ApiError::internal_error())?;
        let sha256: String = row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?;
        let expected_size: i64 = row
            .try_get("size_bytes")
            .map_err(|_| ApiError::internal_error())?;
        let expected_size = u64::try_from(expected_size).unwrap_or(0);
        referenced.insert(storage_key.clone());
        report.referenced_blobs = report.referenced_blobs.saturating_add(1);
        let Ok(expected_hex) = parse_content_hash(&sha256) else {
            report.hash_mismatches = report.hash_mismatches.saturating_add(1);
            continue;
        };
        match store.inspect_stored_blob(&storage_key) {
            Ok(StoredBlobCheck::Missing) => {
                report.missing_blobs = report.missing_blobs.saturating_add(1);
            }
            Ok(StoredBlobCheck::Unsafe) => {
                report.unsafe_blobs = report.unsafe_blobs.saturating_add(1);
            }
            Ok(StoredBlobCheck::Present {
                size_bytes,
                sha256_hex,
            }) => {
                if sha256_hex != expected_hex {
                    report.hash_mismatches = report.hash_mismatches.saturating_add(1);
                } else if size_bytes != expected_size {
                    report.size_mismatches = report.size_mismatches.saturating_add(1);
                } else {
                    report.verified_blobs = report.verified_blobs.saturating_add(1);
                }
            }
            Err(error) => return Err(store_error(&error)),
        }
    }

    let stored = store
        .scan_stored_blobs()
        .map_err(|error| store_error(&error))?;
    report.stored_blobs = u64::try_from(stored.len()).unwrap_or(0);
    for blob in &stored {
        report.stored_bytes = report.stored_bytes.saturating_add(blob.size_bytes);
        if !referenced.contains(&blob.storage_key) {
            report.orphan_blobs = report.orphan_blobs.saturating_add(1);
            report.orphan_bytes = report.orphan_bytes.saturating_add(blob.size_bytes);
        }
    }
    report.temp_files = u64::try_from(
        store
            .count_temp_files()
            .map_err(|error| store_error(&error))?,
    )
    .unwrap_or(0);
    Ok(report)
}

fn non_negative(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn db_error(error: &sqlx::Error) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "artifact backup verification database query failed"
    );
    ApiError::internal_error()
}

fn store_error(error: &ArtifactStoreError) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "artifact backup verification storage operation failed"
    );
    ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Artifact storage is temporarily unavailable.",
    )
    .with_retry_after_ms(1_000)
}

/// Returns a deterministic backup tag string from artifact metadata (useful in restore drills).
///
/// # Errors
///
/// Returns redacted database errors.
pub async fn backup_metadata_digest(pool: &PgPool) -> ApiResult<String> {
    let row = sqlx::query(
        "SELECT count(*)::bigint AS total, \
                COALESCE(sum(size_bytes) FILTER (WHERE purged_at IS NULL), 0)::bigint AS bytes, \
                md5(COALESCE(string_agg(id::text || ':' || sha256 || ':' || \
                    COALESCE(purged_at::text, 'active'), ',' ORDER BY id), '')) AS digest \
         FROM artifacts",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| db_error(&error))?;
    let total: i64 = row
        .try_get("total")
        .map_err(|_| ApiError::internal_error())?;
    let bytes: i64 = row
        .try_get("bytes")
        .map_err(|_| ApiError::internal_error())?;
    let digest: Option<String> = row
        .try_get("digest")
        .map_err(|_| ApiError::internal_error())?;
    let _ = (total, bytes);
    Ok(digest.unwrap_or_default())
}

/// Generates a unique backup staging directory name (tests and ops helpers; no backup files are
/// committed to the repository).
#[must_use]
pub fn backup_scratch_name() -> String {
    format!("atrium-artifact-backup-{}", Uuid::now_v7())
}
