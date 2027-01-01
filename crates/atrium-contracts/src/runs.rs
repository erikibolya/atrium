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

/// Completeness of one usage counter across the billed model phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UsageCompleteness {
    /// Every phase reported a complete amount, including explicit zero.
    Known,
    /// The amount is the subtotal of the available observations.
    Partial,
    /// No amount was reported. Ignore the numeric placeholder in `usage`.
    Unknown,
}

/// Interpretation of the matching `usage` fields, when available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunUsageStatus {
    /// Completeness of the input token count.
    pub input_tokens: UsageCompleteness,
    /// Completeness of the output token count.
    pub output_tokens: UsageCompleteness,
    /// Completeness of the cost in integer micro-units.
    pub cost_micros: UsageCompleteness,
}

/// Visible escalation context attached to a run (triggering or escalated attempt).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunEscalationView {
    /// Stable reason label explaining why escalation occurred.
    pub reason: String,
    /// Failure reason that triggered the escalation, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<FailureReason>,
    /// New failure hypothesis/signature that justified escalation.
    pub hypothesis: String,
    /// Approved stronger model selected for the next attempt.
    pub model: String,
    /// Estimated cost of the escalated attempt in integer micro-units.
    pub estimated_cost_micros: u64,
    /// Run that triggered the escalation (self for the triggering run).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_run_id: Option<RunId>,
}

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
    /// When a suspended review released its agent. The original assignment
    /// and model remain visible in history even after a merge resumes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_released_at: Option<Timestamp>,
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
    /// Since when a merge retry is held pending verification of its original review inputs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_evidence_held_at: Option<Timestamp>,
    /// Verify command that was executed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Verify process exit code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_exit_code: Option<i32>,
    /// Bounded/redacted verify output summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_output: Option<String>,
    /// Whether verification exceeded its deadline, when recorded. A timeout overrides exit zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_timed_out: Option<bool>,
    /// Verification wall time in milliseconds, when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_duration_ms: Option<u64>,
    /// Whether the worker or this response shortened the output. Omitted when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_output_truncated: Option<bool>,
    /// Token/cost usage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    /// Per-counter completeness. Older servers may omit this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_status: Option<RunUsageStatus>,
    /// Optional bounded escalation context (reason, model, estimated cost) for this run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation: Option<RunEscalationView>,
    /// Agent model recorded when this run was claimed (distinct from the current effective
    /// model configured for subsequent work).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_model: Option<String>,
    /// Source layer of the recorded agent model (`agent`, `team_role`, `project_role`,
    /// `global_default`, `worker_default` or `escalation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_model_source: Option<String>,
    /// Resolved team scope used for the recorded task-role model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_team_id: Option<String>,
    /// Independent reviewer model recorded when this run was claimed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_model: Option<String>,
    /// Source layer of the recorded reviewer model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_model_source: Option<String>,
    /// Deterministic reviewer agent whose model was recorded when this run was claimed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_agent_id: Option<String>,
    /// Resolved team scope used for the recorded independent reviewer model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_team_id: Option<String>,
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
    /// True when the command exited zero without a recorded timeout.
    pub passed: bool,
    /// Whether the command timed out. Absent when the receipt has no timing flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out: Option<bool>,
    /// Duration in integer milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// Truncation reported by the worker or applied to this copy. Absent when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_truncated: Option<bool>,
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
    /// True when structured worker/server diagnostics identify an expired or revoked provider
    /// sign-in that requires operator re-authentication (for example `opencode_error_code` =
    /// `provider.auth`). Freeform failure text never sets this flag.
    #[serde(default)]
    pub provider_auth_required: bool,
    /// An issued merge failed without a confirmed Git outcome. Check the target
    /// branch for the approved commit before starting another implementation.
    #[serde(default)]
    pub merge_reconciliation_required: bool,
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
    /// Actual model reported by the runtime for the implementation agent session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_model: Option<String>,
    /// Actual model reported by the runtime for the independent reviewer session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_model: Option<String>,
    /// Token/cost usage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<TokenUsage>,
    /// Per-counter completeness. Older servers may omit this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_status: Option<RunUsageStatus>,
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
