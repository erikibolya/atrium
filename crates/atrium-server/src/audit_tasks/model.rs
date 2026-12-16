//! Persisted audit report/link records and typed service errors (P3-06).

use atrium_contracts::audit_tasks::{
    AuditFinding, AuditRedactionInfo, AuditReportPayload, AuditScope,
};
use atrium_contracts::validation::ValidationIssue;
use atrium_contracts::worker::WorkerArtifactRef;
use time::OffsetDateTime;
use uuid::Uuid;

/// Persisted immutable audit report row plus remediation links.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditReportRecord {
    /// Report UUID.
    pub id: Uuid,
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Audit task UUID.
    pub task_id: Uuid,
    /// Run UUID that produced the report.
    pub run_id: Uuid,
    /// Report schema version (1).
    pub schema_version: u32,
    /// Redacted summary.
    pub summary: String,
    /// Redacted scope.
    pub scope: AuditScope,
    /// Redacted findings.
    pub findings: Vec<AuditFinding>,
    /// Serialized validated report payload bytes.
    pub content_bytes: u64,
    /// Redaction metadata.
    pub redaction: AuditRedactionInfo,
    /// Bounded artifact references declared by the run.
    pub artifact_refs: Vec<WorkerArtifactRef>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Linked remediation tasks.
    pub links: Vec<AuditRemediationLinkRecord>,
}

impl AuditReportRecord {
    /// Rebuilds the strict report payload from persisted redacted fields.
    #[must_use]
    pub fn payload(&self) -> AuditReportPayload {
        AuditReportPayload {
            schema_version: self.schema_version,
            summary: self.summary.clone(),
            scope: self.scope.clone(),
            findings: self.findings.clone(),
        }
    }
}

/// Persisted finding-to-remediation-task link row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRemediationLinkRecord {
    /// Source report UUID.
    pub report_id: Uuid,
    /// Source finding key.
    pub finding_key: String,
    /// Generated remediation task UUID.
    pub remediation_task_id: Uuid,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

/// Persisted remediation link plus loaded task record for response mapping.
#[derive(Debug, Clone)]
pub struct RemediationLinkWithTask {
    /// Link row.
    pub link: AuditRemediationLinkRecord,
    /// Task row.
    pub task: crate::queue::TaskRecord,
}

/// Audit read/remediation service errors mapped to the shared error envelope.
#[derive(Debug, thiserror::Error)]
pub enum AuditTaskError {
    /// Request/body failed contract validation.
    #[error("audit request validation failed")]
    Validation(Vec<ValidationIssue>),
    /// Resource does not exist or is hidden from the actor.
    #[error("audit resource not found")]
    NotFound,
    /// The owning project is archived and rejects mutations.
    #[error("project is archived")]
    Archived,
    /// Idempotency key was reused with a different request body.
    #[error("idempotency key conflict")]
    IdempotencyConflict,
    /// Domain state conflict.
    #[error("{0}")]
    Conflict(&'static str),
    /// Stored row was malformed.
    #[error("stored audit row is malformed: {0}")]
    CorruptRow(&'static str),
    /// Unexpected internal failure with safe context.
    #[error("audit internal error: {0}")]
    Internal(&'static str),
    /// PostgreSQL error.
    #[error("audit database error")]
    Database(#[from] sqlx::Error),
}

impl From<crate::queue::QueueError> for AuditTaskError {
    fn from(error: crate::queue::QueueError) -> Self {
        match error {
            crate::queue::QueueError::NotFound(_) => Self::NotFound,
            crate::queue::QueueError::Conflict(message) => {
                if message.to_ascii_lowercase().contains("archived") {
                    Self::Archived
                } else {
                    Self::Conflict("Audit remediation operation conflicted with current state.")
                }
            }
            crate::queue::QueueError::Validation(_) => Self::Validation(Vec::new()),
            crate::queue::QueueError::IdempotencyConflict(_) => Self::IdempotencyConflict,
            crate::queue::QueueError::Database(error) => Self::Database(error),
            _ => Self::Internal("queue persistence failed"),
        }
    }
}
