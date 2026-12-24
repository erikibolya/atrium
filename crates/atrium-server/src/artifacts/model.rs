//! Artifact metadata rows, wire views, actors and cleanup/quota models (P4-01).

use std::fmt;

use atrium_contracts::artifacts::ArtifactView;
use atrium_contracts::ids::{
    AccountId, ArtifactId, CommandId, ProjectId, RunId, Sha256Hash, TaskId, WorkerId,
};
use atrium_contracts::time::Timestamp;
use serde::Serialize;
use serde_json::Value;
use sqlx::Row;
use sqlx::postgres::PgRow;
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use crate::api::http::timestamp_from_datetime;
use crate::artifacts::storage::ArtifactConfig;
use crate::audit::AuditActor;
use crate::error::{ApiError, ApiResult};
use crate::queue::QueueActor;

/// Selected artifact metadata columns (never returns storage paths to clients).
pub const ARTIFACT_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, uploaded_by, filename, mime, size_bytes, sha256, ",
    "storage_key, kind, created_at, deleted_at, source, worker_id, worker_command_id, ",
    "retention_until, purged_at, deleted_by, active_content, security_flags, metadata, ",
    "revision, updated_at, gc_attempts, last_gc_at"
);

/// Persisted artifact metadata row including P4-01 retention/quota/GC fields.
#[derive(Debug, Clone)]
pub struct ArtifactRecord {
    /// Metadata `UUIDv7`.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Linked task when applicable.
    pub task_id: Option<Uuid>,
    /// Linked run when applicable.
    pub run_id: Option<Uuid>,
    /// Uploading account when uploaded by a user.
    pub uploaded_by: Option<Uuid>,
    /// Safe display filename (metadata only; never a storage path).
    pub filename: String,
    /// Sniffed lowercase IANA MIME type.
    pub mime: String,
    /// Content byte size.
    pub size_bytes: u64,
    /// Content hash `sha256:<64 lowercase hex>`.
    pub sha256: String,
    /// Server-generated content-addressed storage key (never exposed on the wire).
    pub storage_key: String,
    /// Optional artifact kind label.
    pub kind: Option<String>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Soft-delete timestamp.
    pub deleted_at: Option<OffsetDateTime>,
    /// Source label (`upload`, `run`, `worker`, ...).
    pub source: String,
    /// Bound worker when ingested through the worker path.
    pub worker_id: Option<Uuid>,
    /// Worker command when ingested through the worker path.
    pub worker_command_id: Option<Uuid>,
    /// Optional retention expiry timestamp.
    pub retention_until: Option<OffsetDateTime>,
    /// Purge tombstone timestamp.
    pub purged_at: Option<OffsetDateTime>,
    /// Account that soft-deleted the artifact.
    pub deleted_by: Option<Uuid>,
    /// True for active-content MIME types (HTML/CSS/SVG).
    pub active_content: bool,
    /// Security metadata flags.
    pub security_flags: Value,
    /// Bounded technical metadata (for example decoded media dimensions).
    pub metadata: Value,
    /// Optimistic revision incremented on metadata mutations.
    pub revision: i64,
    /// Last metadata mutation timestamp.
    pub updated_at: OffsetDateTime,
    /// Number of GC attempts touching this row.
    pub gc_attempts: i32,
    /// Last GC timestamp touching this row.
    pub last_gc_at: Option<OffsetDateTime>,
}

impl ArtifactRecord {
    /// Returns true when the row is a purged tombstone (blob deleted).
    #[must_use]
    pub const fn is_purged(&self) -> bool {
        self.purged_at.is_some()
    }

    /// Returns true when the artifact is soft-deleted (or purged).
    #[must_use]
    pub const fn is_deleted(&self) -> bool {
        self.deleted_at.is_some() || self.purged_at.is_some()
    }

    /// Returns true when retention expiry has passed.
    #[must_use]
    pub fn is_retention_expired(&self, now: OffsetDateTime) -> bool {
        self.retention_until.is_some_and(|until| until <= now)
    }

    /// Builds the base contract view used by run detail/list callers.
    ///
    /// # Errors
    ///
    /// Returns a redacted internal error when stored metadata is malformed.
    pub fn base_view(&self) -> ApiResult<ArtifactView> {
        let hash = Sha256Hash::parse(&self.sha256).map_err(|_| ApiError::internal_error())?;
        Ok(ArtifactView {
            id: ArtifactId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            task_id: self.task_id.map(TaskId::from_uuid),
            run_id: self.run_id.map(RunId::from_uuid),
            uploaded_by: self.uploaded_by.map(AccountId::from_uuid),
            filename: self.filename.clone(),
            mime: self.mime.clone(),
            size_bytes: self.size_bytes,
            sha256: hash,
            kind: self.kind.clone(),
            created_at: timestamp_from_datetime(self.created_at)?,
        })
    }

    /// Builds the additive artifact metadata view (base contract fields + retention/revision).
    ///
    /// # Errors
    ///
    /// Returns a redacted internal error when stored metadata is malformed.
    pub fn metadata_view(&self) -> ApiResult<ArtifactMetadataView> {
        Ok(ArtifactMetadataView {
            artifact: self.base_view()?,
            deleted_at: self.deleted_at.map(timestamp_from_datetime).transpose()?,
            retention_until: self
                .retention_until
                .map(timestamp_from_datetime)
                .transpose()?,
            purged_at: self.purged_at.map(timestamp_from_datetime).transpose()?,
            deleted_by: self.deleted_by.map(AccountId::from_uuid),
            revision: u64::try_from(self.revision).map_err(|_| ApiError::internal_error())?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
            source: self.source.clone(),
            active_content: self.active_content,
            worker_id: self.worker_id.map(WorkerId::from_uuid),
            worker_command_id: self.worker_command_id.map(CommandId::from_uuid),
            security_flags: self.security_flags.clone(),
            metadata: self.metadata.clone(),
        })
    }
}

/// Maps a PostgreSQL artifact row into [`ArtifactRecord`].
///
/// # Errors
///
/// Returns a redacted internal error when a column is missing or malformed.
pub fn map_artifact_row(row: &PgRow) -> ApiResult<ArtifactRecord> {
    let size_raw: i64 = row
        .try_get("size_bytes")
        .map_err(|_| ApiError::internal_error())?;
    let size_bytes = u64::try_from(size_raw).map_err(|_| ApiError::internal_error())?;
    Ok(ArtifactRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?,
        run_id: row
            .try_get("run_id")
            .map_err(|_| ApiError::internal_error())?,
        uploaded_by: row
            .try_get("uploaded_by")
            .map_err(|_| ApiError::internal_error())?,
        filename: row
            .try_get("filename")
            .map_err(|_| ApiError::internal_error())?,
        mime: row
            .try_get("mime")
            .map_err(|_| ApiError::internal_error())?,
        size_bytes,
        sha256: row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?,
        storage_key: row
            .try_get("storage_key")
            .map_err(|_| ApiError::internal_error())?,
        kind: row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        deleted_at: row
            .try_get("deleted_at")
            .map_err(|_| ApiError::internal_error())?,
        source: row
            .try_get("source")
            .map_err(|_| ApiError::internal_error())?,
        worker_id: row
            .try_get("worker_id")
            .map_err(|_| ApiError::internal_error())?,
        worker_command_id: row
            .try_get("worker_command_id")
            .map_err(|_| ApiError::internal_error())?,
        retention_until: row
            .try_get("retention_until")
            .map_err(|_| ApiError::internal_error())?,
        purged_at: row
            .try_get("purged_at")
            .map_err(|_| ApiError::internal_error())?,
        deleted_by: row
            .try_get("deleted_by")
            .map_err(|_| ApiError::internal_error())?,
        active_content: row
            .try_get("active_content")
            .map_err(|_| ApiError::internal_error())?,
        security_flags: row
            .try_get("security_flags")
            .map_err(|_| ApiError::internal_error())?,
        metadata: row
            .try_get("metadata")
            .map_err(|_| ApiError::internal_error())?,
        revision: row
            .try_get("revision")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
        gc_attempts: row
            .try_get("gc_attempts")
            .map_err(|_| ApiError::internal_error())?,
        last_gc_at: row
            .try_get("last_gc_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Additive artifact metadata wire view (base `ArtifactView` fields plus P4-01 fields).
#[derive(Debug, Clone, Serialize)]
pub struct ArtifactMetadataView {
    /// Base contract fields (flattened).
    #[serde(flatten)]
    pub artifact: ArtifactView,
    /// Soft-delete timestamp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<Timestamp>,
    /// Retention expiry timestamp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retention_until: Option<Timestamp>,
    /// Purge tombstone timestamp.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purged_at: Option<Timestamp>,
    /// Account that soft-deleted the artifact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_by: Option<AccountId>,
    /// Metadata revision.
    pub revision: u64,
    /// Last mutation timestamp.
    pub updated_at: Timestamp,
    /// Source label.
    pub source: String,
    /// Active-content flag for HTML/CSS/SVG.
    pub active_content: bool,
    /// Bound worker id when worker-ingested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Worker command id when worker-ingested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worker_command_id: Option<CommandId>,
    /// Security metadata flags.
    pub security_flags: Value,
    /// Bounded technical metadata.
    pub metadata: Value,
}

/// Cursor page of artifact metadata views.
#[derive(Debug, Clone, Serialize)]
pub struct ArtifactPageView {
    /// Page items.
    pub items: Vec<ArtifactMetadataView>,
    /// Opaque next cursor present only when `has_more` is true.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// Whether more rows follow.
    pub has_more: bool,
}

/// Actor performing an artifact mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactActor {
    /// Account-backed human/session/PAT actor.
    User {
        /// Owning account id.
        account_id: Uuid,
        /// PAT id when bearer-authenticated.
        token_id: Option<Uuid>,
    },
    /// Worker-bound agent token actor.
    Worker {
        /// Bound worker id.
        worker_id: Uuid,
        /// Agent token id.
        agent_token_id: Option<Uuid>,
    },
    /// Server/system automation (cleanup jobs).
    System,
}

impl ArtifactActor {
    /// Builds an audit actor including token id when present.
    #[must_use]
    pub fn audit_actor(self) -> AuditActor {
        match self {
            Self::User {
                account_id,
                token_id,
            } => {
                let mut actor = AuditActor::user(account_id);
                if let Some(token_id) = token_id {
                    actor = actor.with_token_id(token_id);
                }
                actor
            }
            Self::Worker {
                worker_id,
                agent_token_id,
            } => {
                let mut actor = AuditActor::worker(worker_id);
                if let Some(token_id) = agent_token_id {
                    actor = actor.with_token_id(token_id);
                }
                actor
            }
            Self::System => AuditActor::system(),
        }
    }

    /// Builds the queue event actor.
    #[must_use]
    pub const fn queue_actor(self) -> QueueActor {
        match self {
            Self::User { account_id, .. } => QueueActor::User(account_id),
            Self::Worker { worker_id, .. } => QueueActor::Worker(worker_id),
            Self::System => QueueActor::System,
        }
    }

    /// Returns the owning account id for user actors.
    #[must_use]
    pub const fn account_id(self) -> Option<Uuid> {
        match self {
            Self::User { account_id, .. } => Some(account_id),
            Self::Worker { .. } | Self::System => None,
        }
    }
}

/// User/project/task/run artifact ingest input.
#[derive(Debug, Clone)]
pub struct IngestInput {
    /// Owning project.
    pub project_id: Uuid,
    /// Linked task (validated same-project by the caller/service).
    pub task_id: Option<Uuid>,
    /// Linked run (validated same-project by the caller/service).
    pub run_id: Option<Uuid>,
    /// Safe validated display filename.
    pub filename: String,
    /// Optional validated kind label.
    pub kind: Option<String>,
    /// Source label (`upload`, `run`, ...).
    pub source: String,
    /// Optional retention expiry timestamp.
    pub retention_until: Option<OffsetDateTime>,
    /// Actor performing the upload.
    pub actor: ArtifactActor,
}

/// Worker-leased artifact ingest input. Debug redacts the lease token.
#[derive(Clone)]
pub struct WorkerIngestInput {
    /// Active worker command id.
    pub command_id: Uuid,
    /// Lease id bound to the command.
    pub lease_id: Uuid,
    /// Single-use lease token (never logged/audited).
    pub lease_token: String,
    /// Bound worker id from the agent token.
    pub worker_id: Uuid,
    /// Agent token id from the principal.
    pub agent_token_id: Option<Uuid>,
    /// Safe validated display filename.
    pub filename: String,
    /// Optional validated kind label.
    pub kind: Option<String>,
}

impl fmt::Debug for WorkerIngestInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerIngestInput")
            .field("command_id", &self.command_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .field("worker_id", &self.worker_id)
            .field("agent_token_id", &self.agent_token_id)
            .field("filename", &self.filename)
            .field("kind", &self.kind)
            .finish()
    }
}

/// Artifact list filters.
#[derive(Debug, Clone, Default)]
pub struct ArtifactListFilter {
    /// Only include artifacts linked to this run.
    pub run_id: Option<Uuid>,
    /// Only include artifacts linked to this task.
    pub task_id: Option<Uuid>,
    /// Only include artifacts with this kind.
    pub kind: Option<String>,
    /// Include soft-deleted rows (never includes purged tombstones).
    pub include_deleted: bool,
    /// Set only after the caller passes the Brief project read policy.
    pub include_brief_images: bool,
}

/// Cleanup policy parameters (defaults come from [`ArtifactConfig`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupPolicy {
    /// Grace period after soft-delete before purge.
    pub soft_delete_grace: TimeDuration,
    /// Retention of purged metadata tombstones before deletion.
    pub tombstone_retention: TimeDuration,
    /// Rows processed per batch.
    pub batch_size: i64,
    /// Maximum age for orphan temp files removed.
    pub temp_max_age: std::time::Duration,
}

impl CleanupPolicy {
    /// Builds a cleanup policy from the artifact store configuration.
    #[must_use]
    pub fn from_config(config: &ArtifactConfig) -> Self {
        Self {
            soft_delete_grace: config.soft_delete_grace(),
            tombstone_retention: config.tombstone_retention(),
            batch_size: 100,
            temp_max_age: std::time::Duration::from_secs(config.orphan_temp_max_age_seconds),
        }
    }
}

/// Cleanup/GC result counts (never paths or secrets).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CleanupReport {
    /// Active artifacts expired by `retention_until` that were soft-deleted.
    pub soft_deleted: u64,
    /// Soft-deleted artifacts purged (subtrees/tombstones).
    pub purged_artifacts: u64,
    /// Physical blob files removed after their last reference was purged/orphaned.
    pub blobs_removed: u64,
    /// Purged metadata tombstones deleted after the tombstone retention window.
    pub tombstones_deleted: u64,
    /// Unreferenced blob files discovered and removed under the canonical root.
    pub orphan_blobs_removed: u64,
    /// Orphan temporary upload files removed.
    pub temp_files_removed: u64,
    /// Unsafe symlink/escape blob paths skipped without deleting outside the root.
    pub unsafe_paths_skipped: u64,
    /// Logical bytes reclaimed by removed blobs.
    pub bytes_reclaimed: u64,
}

/// Effective quota limits for a project (config defaults overridden by per-project row).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EffectiveQuota {
    /// Maximum non-purged bytes (`None` = unlimited).
    pub max_bytes: Option<u64>,
    /// Maximum non-purged artifact count (`None` = unlimited).
    pub max_count: Option<u64>,
}
