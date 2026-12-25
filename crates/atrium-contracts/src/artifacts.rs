//! Artifact metadata read/upload DTOs.
//!
//! Artifact content is content-addressed by `sha256:<hex>`; a content hash is never an
//! authorization token and every download/preview checks project access. Storage paths are
//! server-generated and never exposed in API views.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::CursorPage;
use crate::ids::{AccountId, ArtifactId, ProjectId, RunId, Sha256Hash, TaskId};
use crate::time::Timestamp;

/// Artifact metadata read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ArtifactView {
    /// Artifact metadata id.
    pub id: ArtifactId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Linked task when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Linked run when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Uploading account when uploaded by a user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded_by: Option<AccountId>,
    /// Safe display filename (never a storage path).
    pub filename: String,
    /// Lowercase IANA MIME type.
    pub mime: String,
    /// Artifact byte size.
    pub size_bytes: u64,
    /// Content hash in `sha256:<64 lowercase hex>` form.
    pub sha256: Sha256Hash,
    /// Optional artifact kind (`screenshot`, `preview_html`, `video`, `trace`, `manifest`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Cursor page of artifact metadata.
pub type ArtifactPage = CursorPage<ArtifactView>;
