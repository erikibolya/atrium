//! Artifact-store seam for Design Studio (P4-06).
//!
//! Design Studio never stores blobs itself and never duplicates the shared artifact store. It
//! references artifact metadata rows by id/hash only, verifying that every artifact belongs to the
//! same project and is not soft-deleted. All artifact SQL stays in this module so the P4-01 public
//! artifact service can replace/tighten it without touching design domain code.

use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::api::http::database_error;
use crate::error::{ApiError, ApiResult};

/// Artifact metadata fields needed by Design Studio (never storage keys/paths).
#[derive(Debug, Clone)]
pub(crate) struct ArtifactRecord {
    pub id: Uuid,
    pub mime: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub kind: Option<String>,
}

const ARTIFACT_SELECT: &str = "id, mime, size_bytes, sha256, kind";

fn map_artifact_row(row: &sqlx::postgres::PgRow) -> ApiResult<ArtifactRecord> {
    let size_raw: i64 = row
        .try_get("size_bytes")
        .map_err(|_| ApiError::internal_error())?;
    let size_bytes = u64::try_from(size_raw).map_err(|_| ApiError::internal_error())?;
    Ok(ArtifactRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        mime: row
            .try_get("mime")
            .map_err(|_| ApiError::internal_error())?,
        size_bytes,
        sha256: row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?,
        kind: row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Loads an artifact metadata row in the same project, returning `None` when missing,
/// soft-deleted/purged or cross-project (project isolation).
pub(crate) async fn load_project_artifact(
    connection: &mut PgConnection,
    project_id: Uuid,
    artifact_id: Uuid,
) -> ApiResult<Option<ArtifactRecord>> {
    let sql = format!(
        "SELECT {ARTIFACT_SELECT} FROM artifacts \
         WHERE id = $1 AND project_id = $2 AND deleted_at IS NULL"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(artifact_id)
        .bind(project_id)
        .fetch_optional(connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_artifact_row).transpose()
}

/// Finds a project artifact matching a manifest declaration by content hash, size and MIME.
///
/// Newest matching metadata row wins. Returns `None` when no uploaded artifact exists in the
/// project (never reads blobs and never crosses projects).
pub(crate) async fn find_project_artifact_for_manifest(
    connection: &mut PgConnection,
    project_id: Uuid,
    sha256: &str,
    size_bytes: u64,
    mime: &str,
) -> ApiResult<Option<ArtifactRecord>> {
    let size = i64::try_from(size_bytes).map_err(|_| ApiError::internal_error())?;
    let sql = format!(
        "SELECT {ARTIFACT_SELECT} FROM artifacts \
         WHERE project_id = $1 AND sha256 = $2 AND size_bytes = $3 \
           AND lower(mime) = lower($4) AND deleted_at IS NULL \
         ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(sha256)
        .bind(size)
        .bind(mime)
        .fetch_optional(connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_artifact_row).transpose()
}
