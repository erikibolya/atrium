//! Persisted audit report/link/state records and typed service errors (P3-06, P9-07).

use std::collections::BTreeMap;

use atrium_contracts::audit_tasks::{
    AuditFinding, AuditFindingStatus, AuditFindingView, AuditRedactionInfo,
    AuditRemediationLinkView, AuditReportId, AuditReportPayload, AuditReportView, AuditScope,
};
use atrium_contracts::ids::{AccountId, ProjectId, RunId, TaskId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use atrium_contracts::worker::WorkerArtifactRef;
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

/// Persisted immutable audit report row plus remediation links and finding workflow states.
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
    /// Explicit finding workflow state rows keyed by finding key (missing means open).
    pub finding_states: BTreeMap<String, AuditFindingStateRecord>,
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

    /// Returns the effective durable status of a finding key.
    ///
    /// Missing state rows default to open; an existing remediation link is authoritative for
    /// `created` (legacy rows remain compatible even before/without a state row).
    #[must_use]
    pub fn finding_status(&self, finding_key: &str) -> AuditFindingStatus {
        if self
            .links
            .iter()
            .any(|link| link.finding_key == finding_key)
        {
            return AuditFindingStatus::Created;
        }
        self.finding_states
            .get(finding_key)
            .map_or(AuditFindingStatus::Open, |state| state.status)
    }

    /// Maps the persisted record to the additive wire read model.
    ///
    /// # Errors
    ///
    /// Returns [`AuditTaskError`] when a timestamp cannot be represented or persisted state is
    /// corrupt.
    pub fn to_view(&self) -> Result<AuditReportView, AuditTaskError> {
        let mut links = Vec::with_capacity(self.links.len());
        for link in &self.links {
            links.push(AuditRemediationLinkView {
                report_id: AuditReportId::from_uuid(link.report_id),
                finding_key: link.finding_key.clone(),
                remediation_task_id: TaskId::from_uuid(link.remediation_task_id),
                created_at: timestamp(link.created_at)?,
            });
        }
        let mut findings = Vec::with_capacity(self.findings.len());
        for finding in &self.findings {
            let mut view = AuditFindingView::open(finding);
            if let Some(state) = self.finding_states.get(&finding.finding_key) {
                view.status = state.status;
                view.dismiss_reason.clone_from(&state.dismiss_reason);
                view.dismissed_at = state.dismissed_at.map(timestamp).transpose()?;
                view.dismissed_by = state.dismissed_by.map(AccountId::from_uuid);
                view.restored_at = state.restored_at.map(timestamp).transpose()?;
                view.restored_by = state.restored_by.map(AccountId::from_uuid);
            }
            if self
                .links
                .iter()
                .any(|link| link.finding_key == finding.finding_key)
            {
                view.status = AuditFindingStatus::Created;
                view.dismiss_reason = None;
                view.dismissed_at = None;
                view.dismissed_by = None;
            }
            findings.push(view);
        }
        Ok(AuditReportView {
            id: AuditReportId::from_uuid(self.id),
            project_id: ProjectId::from_uuid(self.project_id),
            task_id: TaskId::from_uuid(self.task_id),
            run_id: RunId::from_uuid(self.run_id),
            schema_version: self.schema_version,
            summary: self.summary.clone(),
            scope: self.scope.clone(),
            findings,
            content_bytes: self.content_bytes,
            redaction: self.redaction,
            artifact_refs: self.artifact_refs.clone(),
            remediation_links: links,
            created_at: timestamp(self.created_at)?,
        })
    }
}

/// Persisted durable workflow state for one audit finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditFindingStateRecord {
    /// Source audit report UUID.
    pub report_id: Uuid,
    /// Finding key within the report.
    pub finding_key: String,
    /// Durable status.
    pub status: AuditFindingStatus,
    /// Bounded redacted dismiss reason while dismissed.
    pub dismiss_reason: Option<String>,
    /// When the finding was dismissed.
    pub dismissed_at: Option<OffsetDateTime>,
    /// Account that dismissed the finding.
    pub dismissed_by: Option<Uuid>,
    /// When the finding was last restored.
    pub restored_at: Option<OffsetDateTime>,
    /// Account that restored the finding.
    pub restored_by: Option<Uuid>,
    /// Small audit metadata object (actor/request correlation of the last transition).
    pub metadata: Value,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last transition timestamp.
    pub updated_at: OffsetDateTime,
}

fn timestamp(value: OffsetDateTime) -> Result<Timestamp, AuditTaskError> {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| AuditTaskError::Internal("timestamp overflow"))?;
    Timestamp::from_unix_millis(millis)
        .map_err(|_| AuditTaskError::Internal("timestamp conversion"))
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
