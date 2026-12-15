//! Minimal P2-07 artifact metadata, store and HTTP routes.
//!
//! This module intentionally covers only the P2 vertical-slice basics: bounded multipart upload
//! for run evidence, MIME sniffing/allowlist, safe filename validation, content-addressed local
//! storage under a contained root, metadata rows in `artifacts`, `artifact.created` event/audit,
//! and access-checked downloads. Full retention/quota/preview/blob-store features belong to P4-01;
//! the storage interface is kept replaceable.

mod handlers;
pub mod storage;

use atrium_contracts::artifacts::ArtifactView;
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::error::ApiResult;

pub use storage::{
    ARTIFACT_MAX_BYTES_ENV, ARTIFACT_ROOT_ENV, ArtifactConfig, ArtifactStore, ArtifactStoreError,
    DEFAULT_ARTIFACT_MAX_BYTES, detect_mime, encode_content_disposition_filename,
    validate_filename, validate_kind,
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
