//! Task and goal HTTP resource DTOs.
//!
//! Task status/kind values mirror `atrium-core` and are converted to core enums before invoking
//! the pure state machines, goal derivation and retry/review policies. A goal is a task with
//! children; goal cards read the derived summary rather than inventing a second status.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::artifacts::ArtifactView;
use crate::capabilities::normalize_requirement_tags;
use crate::common::CursorPage;
use crate::domain::{TaskKind, TaskStatus};
use crate::ids::{AccountId, ProjectId, TaskId, TeamId};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds, push_bounds_i64, push_optional_text, push_required_text,
};

/// Maximum task title length.
pub const MAX_TASK_TITLE_CHARS: usize = 200;
/// Maximum number of direct task dependencies per task.
pub const MAX_TASK_DEPENDENCIES: usize = 100;
/// Maximum task description/acceptance/retry-guidance length.
pub const MAX_TASK_TEXT_CHARS: usize = 16_000;
/// JSON body limit for task creation, receipt lookup and editing. Allows up to
/// 12 bytes per escaped Unicode scalar in the three full-length text fields.
pub const MAX_TASK_JSON_BODY_BYTES: usize = 640 * 1024;
/// JSON body limit for goal intake and its receipt lookup, including base64 overhead.
pub const MAX_INTAKE_JSON_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Maximum intake message length.
pub const MAX_INTAKE_MESSAGE_CHARS: usize = 8_000;
/// Maximum attachments per intake request.
pub const MAX_INTAKE_ATTACHMENTS: usize = 5;
/// Maximum decoded bytes per intake attachment.
pub const MAX_INTAKE_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;
/// Maximum decoded bytes across all intake attachments.
pub const MAX_INTAKE_TOTAL_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;

/// One base64-encoded attachment supplied with goal intake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntakeAttachmentInput {
    /// User-visible filename.
    pub filename: String,
    /// Base64-encoded file content.
    pub data_base64: String,
}

impl Validate for IntakeAttachmentInput {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_required_text(&mut issues, "/filename", &self.filename, 255);
        push_required_text(&mut issues, "/data_base64", &self.data_base64, 16_000_000);
        issues
    }
}

/// `POST /api/v1/projects/{project_id}/intake` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GoalIntakeRequest {
    /// Free-form request text (becomes the task/goal description).
    pub message: String,
    /// Target team. Team-restricted PATs must specify it; otherwise omission uses the project default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Optional acceptance criteria shown in Advanced mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Implementation requests default to the orchestrator. Custom roles must be
    /// active in the target team or shared across the project at creation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Optional task kind; defaults to `implementation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TaskKind>,
    /// Optional priority; defaults to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Optional attachments (at most 5, 5 MiB each, 10 MiB total decoded).
    #[serde(default)]
    pub attachments: Vec<IntakeAttachmentInput>,
}

fn check_board_kind(issues: &mut Vec<ValidationIssue>, kind: Option<TaskKind>) {
    if kind == Some(TaskKind::DesignStudy) {
        issues.push(ValidationIssue::body(
            "/kind",
            "invalid_value",
            "Create design studies in Design Studio or from Capture.",
        ));
    }
}

impl Validate for GoalIntakeRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        check_board_kind(&mut issues, self.kind);
        push_required_text(
            &mut issues,
            "/message",
            &self.message,
            MAX_INTAKE_MESSAGE_CHARS,
        );
        push_optional_text(
            &mut issues,
            "/acceptance_criteria",
            self.acceptance_criteria.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(&mut issues, "/role_key", self.role_key.as_deref(), 64);
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        if self.attachments.len() > MAX_INTAKE_ATTACHMENTS {
            issues.push(ValidationIssue::body(
                "/attachments",
                "too_long",
                "At most 5 attachments are allowed.",
            ));
        }
        for (index, attachment) in self.attachments.iter().enumerate() {
            for mut issue in attachment.validation_issues() {
                issue.path = format!("/attachments/{index}{}", issue.path);
                issues.push(issue);
            }
        }
        issues
    }
}

/// `POST /api/v1/projects/{project_id}/intake` response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoalIntakeResponse {
    /// Created (and queued) task or goal.
    pub task: TaskView,
    /// Stored attachment artifacts linked to the task.
    #[serde(default)]
    pub artifacts: Vec<ArtifactView>,
}

/// Task read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskView {
    /// Task id.
    pub id: TaskId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Parent goal task when this task is a child.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
    /// Owning team scope used for worker/token isolation and planner fair-share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Worker capability tags required to run this task (in addition to its role requirements).
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    /// Task ids that must be `done` before this task may be claimed.
    #[serde(default)]
    pub depends_on_task_ids: Vec<TaskId>,
    /// Short title.
    pub title: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Task kind.
    pub kind: TaskKind,
    /// Lifecycle status.
    pub status: TaskStatus,
    /// Priority; higher values are claimed first.
    pub priority: i32,
    /// Optional role key used to select the agent role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Acceptance criteria text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Retry guidance carried into the next prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_guidance: Option<String>,
    /// Normal agent attempts spent.
    pub attempts_used: u32,
    /// Maximum normal agent attempts.
    pub max_attempts: u32,
    /// Infrastructure failures spent on the separate infrastructure budget.
    pub infrastructure_attempts: u32,
    /// Canonical signature of the latest review rejection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_feedback_signature: Option<String>,
    /// Consecutive repeats of the current feedback signature.
    pub same_signature_streak: u32,
    /// Why the task needs human attention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention_reason: Option<String>,
    /// Task branch name when prepared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_name: Option<String>,
    /// Autonomy session that introduced this task, when autonomy-origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy_session_id: Option<crate::ids::AutonomySessionId>,
    /// Autonomy proposal promoted into this task, when autonomy-origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy_proposal_id: Option<crate::ids::AutonomyProposalId>,
    /// Immutable autonomy provenance scope (`autonomy:<scheduleId>`), when autonomy-origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy_scope: Option<String>,
    /// Creating account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Creator's current display name, omitted for system tasks or when unavailable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by_name: Option<String>,
    /// Account designated to approve this submission before queueing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_approver_id: Option<AccountId>,
    /// Last updating account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<AccountId>,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Goal summary used by board/goal projections; counts come from the same snapshot query as the
/// child cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoalSummaryView {
    /// Goal task id.
    pub task_id: TaskId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Persisted goal status.
    pub status: TaskStatus,
    /// Status derived from children by the core parent-goal rule.
    pub derived_status: TaskStatus,
    /// Total child count.
    pub child_count: u32,
    /// Children that are not `done`/`cancelled`.
    pub open_child_count: u32,
    /// Children that are `done`/`cancelled`.
    pub closed_child_count: u32,
}

/// `POST /api/v1/projects/{project_id}/tasks` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTaskRequest {
    /// Task title.
    pub title: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Task kind; defaults to `implementation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TaskKind>,
    /// Priority; defaults to 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Parent goal task id in the same project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
    /// Target team. Team-restricted PATs must specify it; otherwise omission uses the project default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Optional worker capability tags required for this task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<String>,
    /// Acceptance criteria text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Retry guidance text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_guidance: Option<String>,
    /// Optional role key. Custom roles must be active in the target team or
    /// shared across the project at creation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Task ids in the same project that must be `done` before this task can be claimed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on_task_ids: Vec<TaskId>,
}

impl Validate for CreateTaskRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        check_board_kind(&mut issues, self.kind);
        push_required_text(&mut issues, "/title", &self.title, MAX_TASK_TITLE_CHARS);
        push_optional_text(
            &mut issues,
            "/description",
            self.description.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(
            &mut issues,
            "/acceptance_criteria",
            self.acceptance_criteria.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(
            &mut issues,
            "/retry_guidance",
            self.retry_guidance.as_deref(),
            MAX_TASK_TEXT_CHARS,
        );
        push_optional_text(&mut issues, "/role_key", self.role_key.as_deref(), 64);
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        push_dependency_issues(
            &mut issues,
            "/depends_on_task_ids",
            &self.depends_on_task_ids,
        );
        issues.extend(validate_required_capabilities(&self.required_capabilities));
        issues
    }
}

/// `PATCH /api/v1/tasks/{task_id}` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaskRequest {
    /// New title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// New description; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub description: Option<Option<String>>,
    /// New priority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// New parent goal; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub parent_id: Option<Option<TaskId>>,
    /// New acceptance criteria; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub acceptance_criteria: Option<Option<String>>,
    /// New retry guidance; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub retry_guidance: Option<Option<String>>,
    /// New role key; `Some(None)` clears it with explicit `null`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub role_key: Option<Option<String>>,
    /// New dependencies; omitted leaves them unchanged, `null` clears them, an array replaces
    /// them (an empty array also clears).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub depends_on_task_ids: Option<Option<Vec<TaskId>>>,
    /// New team scope in the same project; omitted leaves it unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Replacement capability requirements; omitted leaves them unchanged, an empty array clears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_capabilities: Option<Vec<String>>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateTaskRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(title) = self.title.as_deref() {
            push_required_text(&mut issues, "/title", title, MAX_TASK_TITLE_CHARS);
        }
        if let Some(Some(description)) = &self.description {
            push_optional_text(
                &mut issues,
                "/description",
                Some(description),
                MAX_TASK_TEXT_CHARS,
            );
        }
        if let Some(Some(criteria)) = &self.acceptance_criteria {
            push_optional_text(
                &mut issues,
                "/acceptance_criteria",
                Some(criteria),
                MAX_TASK_TEXT_CHARS,
            );
        }
        if let Some(Some(guidance)) = &self.retry_guidance {
            push_optional_text(
                &mut issues,
                "/retry_guidance",
                Some(guidance),
                MAX_TASK_TEXT_CHARS,
            );
        }
        if let Some(Some(role_key)) = &self.role_key {
            push_optional_text(&mut issues, "/role_key", Some(role_key), 64);
        }
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        if let Some(Some(dependencies)) = &self.depends_on_task_ids {
            push_dependency_issues(&mut issues, "/depends_on_task_ids", dependencies);
        }
        if let Some(required) = &self.required_capabilities {
            issues.extend(validate_required_capabilities(required));
        }
        let has_mutation = self.title.is_some()
            || self.description.is_some()
            || self.priority.is_some()
            || self.parent_id.is_some()
            || self.acceptance_criteria.is_some()
            || self.retry_guidance.is_some()
            || self.role_key.is_some()
            || self.depends_on_task_ids.is_some()
            || self.team_id.is_some()
            || self.required_capabilities.is_some();
        if !has_mutation {
            issues.push(ValidationIssue::body(
                "",
                "required",
                "At least one mutable field must be provided.",
            ));
        }
        issues
    }
}

fn validate_required_capabilities(required: &[String]) -> Vec<ValidationIssue> {
    let (issues, _) = normalize_requirement_tags(Vec::new(), "/required_capabilities", required);
    issues
}

fn push_dependency_issues(issues: &mut Vec<ValidationIssue>, base: &str, dependencies: &[TaskId]) {
    if dependencies.len() > MAX_TASK_DEPENDENCIES {
        issues.push(ValidationIssue::body(
            base,
            "too_long",
            format!("At most {MAX_TASK_DEPENDENCIES} task dependencies are allowed."),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (index, dependency) in dependencies.iter().enumerate() {
        if !seen.insert(*dependency) {
            issues.push(ValidationIssue::body(
                format!("{base}/{index}"),
                "duplicate",
                "Task dependency ids must be unique.",
            ));
        }
    }
}

/// Task list query; multi-value filters repeat the query parameter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Status filters (repeatable).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub status: Vec<TaskStatus>,
    /// Kind filters (repeatable).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kind: Vec<TaskKind>,
    /// Parent goal filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
    /// Team scope filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Priority filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Text search (trimmed, max 200 chars).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    /// Allowlisted `field:asc|desc` sort expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    /// Include `created_after` filter timestamp (inclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<Timestamp>,
    /// Include `created_before` filter timestamp (exclusive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<Timestamp>,
}

impl Validate for TaskListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/q", self.q.as_deref(), 200);
        if let Some(priority) = self.priority {
            push_bounds_i64(
                &mut issues,
                "/priority",
                i64::from(priority),
                -1_000_000,
                1_000_000,
            );
        }
        issues
    }
}

/// Cursor page of tasks.
pub type TaskPage = CursorPage<TaskView>;

/// `POST /api/v1/tasks/{task_id}/queue` request body.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskQueueRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

/// `POST /api/v1/tasks/{task_id}/queue` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskQueueResponse {
    /// Updated task after `Backlog -> Ready`.
    pub task: TaskView,
}

/// `POST /api/v1/tasks/{task_id}/verify-existing`, also accepted on a single-task resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyExistingRequest {
    /// Task revision, independent of the loop revision.
    pub expected_revision: u64,
    /// Exact nonzero, lowercase 40- or 64-digit Git object ID on the local task branch.
    #[schemars(regex(pattern = r"^(?:[0-9a-f]{40}|[0-9a-f]{64})$"))]
    pub commit_sha: String,
    /// Operator's ticket reference. This is never fetched or treated as a verdict.
    #[schemars(regex(pattern = r"^ticket:[1-9][0-9]{0,17}$"))]
    pub evidence_ref: String,
}

impl Validate for VerifyExistingRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if !crate::worker::is_full_commit_sha(&self.commit_sha) {
            issues.push(ValidationIssue::body(
                "/commit_sha",
                "invalid_format",
                "Supply the full lowercase Git commit SHA.",
            ));
        }
        if !self.evidence_ref.strip_prefix("ticket:").is_some_and(|id| {
            (1..=18).contains(&id.len())
                && !id.starts_with('0')
                && id.bytes().all(|b| b.is_ascii_digit())
        }) {
            issues.push(ValidationIssue::body(
                "/evidence_ref",
                "invalid_format",
                "Supply ticket:<positive number> (at most 18 digits).",
            ));
        }
        issues
    }
}

/// Queued verification. A successful response is not a review or completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VerifyExistingResponse {
    /// Single unclaimed command carrying the pinned SHA.
    pub command_id: crate::ids::CommandId,
    /// An identical verification request was already queued.
    pub replayed: bool,
}

/// `POST /api/v1/tasks/{task_id}/cancel` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskCancelRequest {
    /// Optional human-readable cancellation reason (bounded, redacted before storage).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for TaskCancelRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/reason", self.reason.as_deref(), 1000);
        issues
    }
}

/// `POST /api/v1/tasks/{task_id}/cancel` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskCancelResponse {
    /// Updated cancelled task.
    pub task: TaskView,
}
