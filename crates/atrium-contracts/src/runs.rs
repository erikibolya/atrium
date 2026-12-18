//! Run read models, evidence and run-event DTOs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::artifacts::ArtifactView;
use crate::common::{ActorRef, CursorPage, TokenUsage};
use crate::domain::{FailureClass, FailureReason, RunStatus};
use crate::events::{EventType, KnowledgeScope};
use crate::ids::{AgentInstanceId, EventId, ProjectId, RunId, TaskId, TemporaryAgentId, WorkerId};
use crate::reviews::ReviewSummaryView;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_bounds, push_optional_text};

/// Token usage alias used by run read models.
pub type RunUsageView = TokenUsage;

/// Run read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunView {
    /// Run id.
    pub id: RunId,
    /// Task being executed.
    pub task_id: TaskId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Sequential attempt number per task starting at 1.
    pub attempt_number: u32,
    /// Worker that executed the run, when assigned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Permanent roster agent assigned to execute the run, when assigned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<AgentInstanceId>,
    /// Temporary externalist agent assigned to execute the run, when assigned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary_agent_id: Option<TemporaryAgentId>,
    /// Run lifecycle status.
    pub status: RunStatus,
    /// Classified failure class when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<FailureClass>,
    /// Typed failure reason when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<FailureReason>,
    /// Task branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_name: Option<String>,
    /// Base branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// Base commit SHA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// Head commit SHA produced by the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
    /// Merge commit SHA when merged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    /// Verify command that was executed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Verify process exit code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_exit_code: Option<i32>,
    /// Bounded/redacted verify output summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_output: Option<String>,
    /// Token/cost usage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    /// Timestamp the worker started the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Timestamp the run finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Optimistic concurrency revision.
    pub revision: u64,
}

/// Verify step result summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VerifyResultView {
    /// Verify command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Process exit code when it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// Bounded/redacted output summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// True when the command exited zero.
    pub passed: bool,
    /// True when the command exceeded its timeout.
    #[serde(default)]
    pub timed_out: bool,
    /// Duration in integer milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// Failure summary carried in run evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailureSummaryView {
    /// Failure class.
    pub class: FailureClass,
    /// Typed failure reason.
    pub reason: FailureReason,
    /// Short bounded/redacted diagnostic message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Knowledge citation included in a rendered run prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunPromptCitationView {
    /// Stable citation marker (`[K1]`, ...).
    pub marker: String,
    /// Cited knowledge document id.
    pub document_id: String,
    /// Document scope.
    pub scope: KnowledgeScope,
    /// Redacted, bounded document title.
    pub title: String,
}

/// Prompt metadata and citations captured when the task command was rendered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunPromptEvidenceView {
    /// Agent prompt hash when captured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_prompt_sha256: Option<String>,
    /// Bounded, redacted agent prompt excerpt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_prompt_excerpt: Option<String>,
    /// Knowledge citations included in the agent prompt.
    #[serde(default)]
    pub agent_citations: Vec<RunPromptCitationView>,
    /// Reviewer prompt hash when captured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_prompt_sha256: Option<String>,
    /// Bounded, redacted reviewer prompt excerpt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_prompt_excerpt: Option<String>,
    /// Knowledge citations included in the reviewer prompt.
    #[serde(default)]
    pub reviewer_citations: Vec<RunPromptCitationView>,
}

/// Detailed run evidence read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunEvidenceView {
    /// Run id.
    pub run_id: RunId,
    /// Task id.
    pub task_id: TaskId,
    /// Project id.
    pub project_id: ProjectId,
    /// Task branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_name: Option<String>,
    /// Base branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    /// Base commit SHA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_commit: Option<String>,
    /// Head commit SHA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_commit: Option<String>,
    /// Merge commit SHA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    /// Changed files reported by the run.
    #[serde(default)]
    pub changed_files: Vec<String>,
    /// Bounded diff stat summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<String>,
    /// Bounded, redacted agent run summary when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Bounded, redacted reviewer summary when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_summary: Option<String>,
    /// Prompt hashes, excerpts and knowledge citations captured at claim time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<RunPromptEvidenceView>,
    /// Verify result when executed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify: Option<VerifyResultView>,
    /// Review summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewSummaryView>,
    /// Token/cost usage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    /// Failure summary when failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<FailureSummaryView>,
    /// Linked artifacts.
    #[serde(default)]
    pub artifacts: Vec<ArtifactView>,
}

/// `GET /api/v1/runs/{run_id}` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunDetailView {
    /// Run summary.
    pub run: RunView,
    /// Run evidence.
    pub evidence: RunEvidenceView,
}

/// Cursor-paginated run event history row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RunEventView {
    /// Event id.
    pub id: EventId,
    /// Monotonic stream/event sequence.
    pub seq: u64,
    /// Owning project.
    pub project_id: ProjectId,
    /// Task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    /// Run id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// Worker id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Event type (`run.*`, `task.*`, etc.).
    #[serde(rename = "type")]
    pub event_type: EventType,
    /// Event type schema version.
    pub version: u32,
    /// Event timestamp.
    pub occurred_at: Timestamp,
    /// Actor descriptor.
    pub actor: ActorRef,
    /// Event-specific payload.
    pub payload: serde_json::Value,
}

/// Cursor page of runs.
pub type RunPage = CursorPage<RunView>;
/// Cursor page of run events.
pub type RunEventPage = CursorPage<RunEventView>;

/// Run list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Status filters (repeatable).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub status: Vec<RunStatus>,
}

impl Validate for RunListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        issues
    }
}

/// Run event list query.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunEventListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Only return events with `seq` greater than this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_seq: Option<u64>,
}

impl Validate for RunEventListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        issues
    }
}

/// Optional `POST /api/v1/runs/{run_id}/cancel` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunCancelRequest {
    /// Optional bounded reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl Validate for RunCancelRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/reason", self.reason.as_deref(), 1000);
        issues
    }
}

/// `POST /api/v1/runs/{run_id}/cancel` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunCancelResponse {
    /// Updated run.
    pub run: RunView,
}
