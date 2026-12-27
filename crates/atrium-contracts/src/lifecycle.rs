//! Permanent delete lifecycle contracts (P9-08).
//!
//! Soft delete remains the default `DELETE` behavior. Permanent delete is only reachable through
//! the explicit `POST /api/v1/projects/{project_id}/permanent-delete` and
//! `POST /api/v1/tasks/{task_id}/permanent-delete` endpoints and requires the exact target name or
//! title. Responses carry the immutable receipt, cleanup inventory/job and the explicit
//! `repository_untouched` safety marker.

use crate::ids::{LeaseId, ProjectId, RunId, TaskId, WorkerId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_optional_text, push_required_text};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Maximum typed confirmation length accepted by permanent delete requests.
pub const MAX_PERMANENT_DELETE_CONFIRMATION_CHARS: usize = 200;

fn push_expected_revision(issues: &mut Vec<ValidationIssue>, path: &str, expected: Option<u64>) {
    if let Some(value) = expected
        && !(1..=i64::MAX as u64).contains(&value)
    {
        issues.push(ValidationIssue::body(
            path,
            "out_of_range",
            "Must be a positive revision.",
        ));
    }
}

/// Successful soft deletion of a project. No repository cleanup is requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteProjectResponse {
    /// The project is no longer visible.
    pub deleted: bool,
    /// Project removed from the project list.
    pub project_id: ProjectId,
}

/// Successful soft deletion of a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteTaskResponse {
    /// The task is no longer visible.
    pub deleted: bool,
    /// Task removed from the board.
    pub task_id: TaskId,
}

/// `POST /api/v1/projects/{project_id}/permanent-delete` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PermanentDeleteProjectRequest {
    /// Exact project name (trimmed, case-sensitive).
    pub confirmation: String,
    /// Replacement project when deleting the last active project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement_project_id: Option<ProjectId>,
    /// Revision of the selected replacement before activation. A replay checks
    /// the original receipt even if the replacement has been edited since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_replacement_revision: Option<u64>,
    /// Optional expected project revision (`If-Match` alternative).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for PermanentDeleteProjectRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(
            &mut issues,
            "/confirmation",
            self.confirmation.trim(),
            MAX_PERMANENT_DELETE_CONFIRMATION_CHARS,
        );
        push_expected_revision(&mut issues, "/expected_revision", self.expected_revision);
        push_expected_revision(
            &mut issues,
            "/expected_replacement_revision",
            self.expected_replacement_revision,
        );
        if self.expected_replacement_revision.is_some() && self.replacement_project_id.is_none() {
            issues.push(ValidationIssue::body(
                "/replacement_project_id",
                "required",
                "Select a replacement project when providing its revision.",
            ));
        }
        issues
    }
}

/// `POST /api/v1/tasks/{task_id}/permanent-delete` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PermanentDeleteTaskRequest {
    /// Exact task title (trimmed, case-sensitive).
    pub confirmation: String,
    /// Optional expected task revision (`If-Match` alternative).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for PermanentDeleteTaskRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(
            &mut issues,
            "/confirmation",
            self.confirmation.trim(),
            MAX_PERMANENT_DELETE_CONFIRMATION_CHARS,
        );
        push_expected_revision(&mut issues, "/expected_revision", self.expected_revision);
        issues
    }
}

/// Target type of a permanent delete receipt/job.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PermanentDeleteTargetType {
    /// Project target.
    Project,
    /// Task target.
    Task,
}

impl PermanentDeleteTargetType {
    /// Stable lowercase wire/database value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Task => "task",
        }
    }

    /// Parses a persisted/wire target type.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "project" => Some(Self::Project),
            "task" => Some(Self::Task),
            _ => None,
        }
    }
}

/// Status of a durable workspace cleanup job.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DeleteCleanupJobStatus {
    /// Waiting for a worker.
    Queued,
    /// Claimed by a worker with an active lease.
    Running,
    /// All safe cleanup steps completed.
    Succeeded,
    /// Cleanup completed with preserved/unsafe entries reported.
    Partial,
    /// Cleanup failed; details in the job result/error.
    Failed,
    /// Job cancelled or skipped by a worker.
    Cancelled,
}

impl DeleteCleanupJobStatus {
    /// Stable lowercase wire/database value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses a persisted/wire status value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "succeeded" => Some(Self::Succeeded),
            "partial" => Some(Self::Partial),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// Recorded workspace artifact inventory captured before rows are tombstoned.
///
/// The base repository checkout is never listed here; cleanup jobs only identify recorded task
/// worktrees/branches and `.atrium/evidence` / `.atrium/intake` child folders.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteCleanupInventory {
    /// Task ids whose worktrees/branches and intake folders are recorded.
    #[serde(default)]
    pub task_ids: Vec<TaskId>,
    /// Run ids whose evidence folders are recorded.
    #[serde(default)]
    pub run_ids: Vec<RunId>,
    /// Safe recorded task branches (`atrium/task-<taskId>` variants) to remove after worktrees.
    #[serde(default)]
    pub branches: Vec<String>,
    /// Recorded evidence directory references (`.atrium/evidence/<runId>`).
    #[serde(default)]
    pub evidence_directories: Vec<String>,
    /// Recorded intake directory references (`.atrium/intake/<taskId>`).
    #[serde(default)]
    pub intake_directories: Vec<String>,
    /// Always true: the base repository checkout is never a cleanup target.
    pub repository_untouched: bool,
}

/// Counts of mutable owned rows cleaned/retained by a permanent delete.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermanentDeleteSummary {
    /// Tasks tombstoned permanently (1 for task delete, all project tasks for project delete).
    pub tasks_tombstoned: u64,
    /// Dependency edges removed because they referenced a deleted task.
    pub dependency_edges_removed: u64,
    /// Brief node links removed because they referenced a deleted task.
    pub brief_links_removed: u64,
    /// Visual capture-to-task links removed because they referenced a deleted task.
    pub visual_links_removed: u64,
    /// Notifications removed for the deleted target/tasks/runs.
    pub notifications_removed: u64,
    /// Task-scoped budget limits/reservations/waits removed.
    pub budgets_removed: u64,
    /// Artifact metadata rows marked deleted (blob GC follows the normal retention/grace path).
    pub artifacts_marked_deleted: u64,
    /// Visual comments scrubbed (tombstoned with empty body) for the deleted target.
    pub comments_scrubbed: u64,
    /// Membership/token/quotas links removed (project target only).
    pub membership_links_removed: u64,
    /// Capture proposals detached/removed for deleted tasks/runs.
    pub proposals_removed: u64,
}

/// Durable workspace cleanup job view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeleteCleanupJobView {
    /// Cleanup job id.
    pub id: String,
    /// Immutable delete receipt id.
    pub receipt_id: String,
    /// Target type.
    pub target_type: PermanentDeleteTargetType,
    /// Target id (project or task).
    pub target_id: String,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Cleanup job kind (`workspace_artifacts`).
    pub kind: String,
    /// Current job status.
    pub status: DeleteCleanupJobStatus,
    /// Recorded workspace artifact inventory.
    pub inventory: DeleteCleanupInventory,
    /// Attempts claimed by workers.
    pub attempts: u32,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// First claim timestamp when running/finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Completion timestamp for terminal jobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    /// Last bounded error code for failed/partial jobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
}

/// `POST /api/v1/projects/{project_id}/permanent-delete` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermanentDeleteProjectResponse {
    /// Always true for a successful permanent delete (first call or idempotent replay).
    pub deleted: bool,
    /// True when the target was already permanently deleted and this is an idempotent replay.
    pub already_deleted: bool,
    /// Target type (`project`).
    pub target_type: PermanentDeleteTargetType,
    /// Permanently deleted project id.
    pub project_id: ProjectId,
    /// Immutable receipt id.
    pub receipt_id: String,
    /// Replacement project restored/kept active when the target was the last active project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement_project_id: Option<ProjectId>,
    /// Always true: the repository checkout is never deleted by permanent delete.
    pub repository_untouched: bool,
    /// Owned-row cleanup counts.
    pub summary: PermanentDeleteSummary,
    /// Durable workspace cleanup job for workers.
    pub cleanup_job: DeleteCleanupJobView,
}

/// `POST /api/v1/tasks/{task_id}/permanent-delete` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermanentDeleteTaskResponse {
    /// Always true for a successful permanent delete (first call or idempotent replay).
    pub deleted: bool,
    /// True when the target was already permanently deleted and this is an idempotent replay.
    pub already_deleted: bool,
    /// Target type (`task`).
    pub target_type: PermanentDeleteTargetType,
    /// Permanently deleted task id.
    pub task_id: TaskId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Immutable receipt id.
    pub receipt_id: String,
    /// Always true: the repository checkout is never deleted by permanent delete.
    pub repository_untouched: bool,
    /// Owned-row cleanup counts.
    pub summary: PermanentDeleteSummary,
    /// Durable workspace cleanup job for workers.
    pub cleanup_job: DeleteCleanupJobView,
}

/// Worker claim request for a delete cleanup job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerDeleteCleanupClaimRequest {
    /// Bound worker id.
    pub worker_id: WorkerId,
}

impl Validate for WorkerDeleteCleanupClaimRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        Vec::new()
    }
}

/// Worker dispatch payload for a claimed delete cleanup job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerDeleteCleanupJobDispatch {
    /// Cleanup job id.
    pub job_id: String,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Target type.
    pub target_type: PermanentDeleteTargetType,
    /// Claimed lease id.
    pub lease_id: LeaseId,
    /// Opaque lease credential (never log).
    pub lease_token: String,
    /// Lease expiry.
    pub lease_expires_at: Timestamp,
    /// Recorded workspace inventory.
    pub inventory: DeleteCleanupInventory,
}

/// Worker claim response for a delete cleanup job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerDeleteCleanupClaimResponse {
    /// Claimed cleanup job.
    pub job: WorkerDeleteCleanupJobDispatch,
}

/// Terminal result status for a delete cleanup job.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DeleteCleanupResultStatus {
    /// Every safe recorded artifact was removed or already absent.
    Succeeded,
    /// Some recorded artifacts were preserved/unsafe and reported.
    Partial,
    /// Cleanup failed; details in error fields.
    Failed,
    /// Nothing applicable on this worker (for example no local repo mapping).
    Skipped,
}

impl DeleteCleanupResultStatus {
    /// Stable lowercase wire value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

/// Worker result submission for a delete cleanup job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerDeleteCleanupResultRequest {
    /// Bound worker id.
    pub worker_id: WorkerId,
    /// Lease id.
    pub lease_id: LeaseId,
    /// Lease credential.
    pub lease_token: String,
    /// Terminal result status.
    pub status: DeleteCleanupResultStatus,
    /// Task ids whose worktrees/branches were removed.
    #[serde(default)]
    pub removed_task_ids: Vec<TaskId>,
    /// Branches removed.
    #[serde(default)]
    pub removed_branches: Vec<String>,
    /// Recorded paths/branches preserved because they were dirty/unsafe/in use.
    #[serde(default)]
    pub preserved: Vec<String>,
    /// Bounded safe error code for failed/partial results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Bounded safe error message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

impl Validate for WorkerDeleteCleanupResultRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.lease_token.is_empty() || self.lease_token.len() > 512 {
            issues.push(ValidationIssue::body(
                "/lease_token",
                "invalid_format",
                "Lease token must be 1..=512 characters.",
            ));
        }
        push_optional_text(&mut issues, "/error_code", self.error_code.as_deref(), 128);
        push_optional_text(
            &mut issues,
            "/error_message",
            self.error_message.as_deref(),
            1000,
        );
        if self.removed_task_ids.len() > 1000 {
            issues.push(ValidationIssue::body(
                "/removed_task_ids",
                "too_many",
                "At most 1000 task ids may be reported.",
            ));
        }
        if self.removed_branches.len() > 1000 || self.preserved.len() > 1000 {
            issues.push(ValidationIssue::body(
                "/preserved",
                "too_many",
                "At most 1000 branches or paths may be reported.",
            ));
        }
        if matches!(self.status, DeleteCleanupResultStatus::Failed) && self.error_code.is_none() {
            issues.push(ValidationIssue::body(
                "/error_code",
                "required",
                "Failed cleanup results must report an error code.",
            ));
        }
        issues
    }
}

/// Worker result response for a delete cleanup job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerDeleteCleanupResultResponse {
    /// Cleanup job id.
    pub job_id: String,
    /// Resulting job status.
    pub status: DeleteCleanupJobStatus,
    /// True when this was an idempotent replay.
    pub replayed: bool,
    /// Updated job view.
    pub job: DeleteCleanupJobView,
}
