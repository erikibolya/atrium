//! Additive wire contracts for review feedback history, task unblock and split goals (P3-02).
//!
//! All request DTOs are strict (`deny_unknown_fields`) and implement [`Validate`]. Responses are
//! additive v1 shapes: [`TaskFeedbackView`] carries the current task feedback/attempt state plus
//! a cursor page of persisted review decisions; [`UnblockResponse`] and [`SplitTaskResponse`]
//! carry the resulting task rows and follow-up identifiers. Event payload structs are defined here
//! for the additive `task.unblocked`, `task.split` and `task.feedback_updated` event types; the
//! event catalog registration/schema export is wired by the orchestrator in the shared contract
//! files.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{CursorPage, Metadata};
use crate::domain::{ReviewFinding, TaskKind, TaskStatus};
use crate::ids::{AccountId, CommandId, ProjectId, ReviewDecisionId, RunId, TaskId};
use crate::reviews::{ReviewDecisionSource, ReviewDecisionVerdict};
use crate::tasks::{MAX_TASK_TEXT_CHARS, MAX_TASK_TITLE_CHARS, TaskView};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds, push_bounds_i64, push_optional_text, push_required_text,
};

/// Maximum child drafts (or findings converted into drafts) accepted by one split request.
pub const MAX_SPLIT_CHILDREN: usize = 20;
/// Maximum length of a stable child key.
pub const MAX_SPLIT_CHILD_KEY_CHARS: usize = 64;
/// Maximum extra attempts granted by one unblock request.
pub const MAX_UNBLOCK_EXTRA_ATTEMPTS: u32 = 25;
/// Maximum length of the optional unblock reason/audit note.
pub const MAX_UNBLOCK_REASON_CHARS: usize = 1_000;
/// Maximum length of a finding message on a split request.
pub const MAX_SPLIT_FINDING_MESSAGE_CHARS: usize = 4_000;
/// Maximum length of a finding file path on a split request.
pub const MAX_SPLIT_FINDING_FILE_CHARS: usize = 512;

/// Query for `GET /api/v1/tasks/{task_id}/feedback`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FeedbackHistoryQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque keyset cursor returned as `next_cursor` by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for FeedbackHistoryQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        issues
    }
}

/// One persisted review decision in feedback history (redacted/bounded on read).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FeedbackDecisionView {
    /// Decision id.
    pub id: ReviewDecisionId,
    /// Run the decision applies to.
    pub run_id: RunId,
    /// Task owning the run.
    pub task_id: TaskId,
    /// Decision source (reviewer agent, human or system).
    pub source: ReviewDecisionSource,
    /// Human account when `source` is `human`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_account_id: Option<AccountId>,
    /// Decision verdict.
    pub verdict: ReviewDecisionVerdict,
    /// Reviewer/human/system feedback text (redacted and bounded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Canonical feedback signature when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_signature: Option<String>,
    /// Structured findings (redacted and bounded).
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
    /// Redacted policy snapshot stored with the decision.
    #[serde(default)]
    pub policy_snapshot: Metadata,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Human input required by the unblock gate at the displayed task revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnblockGuidance {
    /// An owner must supply evidence for the next review.
    Evidence,
    /// A reviewer must describe the revised scope before any further attempt.
    RevisedScope,
    /// A scope change is required only when granting additional attempts.
    ExtraAttempts,
}

/// Task feedback summary and review-decision history returned by `GET /api/v1/tasks/{task_id}/feedback`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskFeedbackView {
    /// Task id.
    pub task_id: TaskId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Current persisted task status.
    pub task_status: TaskStatus,
    /// Optimistic concurrency revision of the task row.
    pub task_revision: u64,
    /// Human retry guidance carried into the next prompt (redacted/bounded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_guidance: Option<String>,
    /// Latest persisted review feedback signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_feedback_signature: Option<String>,
    /// Consecutive repeats of the current feedback signature.
    pub same_signature_streak: u32,
    /// Why the task currently needs human attention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention_reason: Option<String>,
    /// The server rechecks this requirement under the task lock at unblock time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unblock_guidance: Option<UnblockGuidance>,
    /// Normal agent attempts spent.
    pub attempts_used: u32,
    /// Maximum normal agent attempts.
    pub max_attempts: u32,
    /// Infrastructure failures spent on the separate infrastructure budget.
    pub infrastructure_attempts: u32,
    /// Maximum infrastructure failures.
    pub max_infrastructure_attempts: u32,
    /// Cursor page of review decisions newest first.
    pub decisions: CursorPage<FeedbackDecisionView>,
}

/// `PATCH /api/v1/tasks/{task_id}/feedback` retry-guidance update body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateRetryGuidanceRequest {
    /// New retry guidance; explicit `null` clears it.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::common::deserialize_double_option"
    )]
    pub retry_guidance: Option<Option<String>>,
    /// Expected current task revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UpdateRetryGuidanceRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        match &self.retry_guidance {
            None => issues.push(ValidationIssue::body(
                "",
                "required",
                "retry_guidance must be provided (use null to clear it).",
            )),
            Some(Some(text)) => push_optional_text(
                &mut issues,
                "/retry_guidance",
                Some(text),
                MAX_TASK_TEXT_CHARS,
            ),
            Some(None) => {}
        }
        issues
    }
}

/// `PATCH /api/v1/tasks/{task_id}/feedback` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RetryGuidanceResponse {
    /// Updated task after persisting redacted/bounded retry guidance.
    pub task: TaskView,
}

/// `POST /api/v1/tasks/{task_id}/unblock` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UnblockRequest {
    /// Explicitly reset the review feedback signature streak (and chain) for the next attempt.
    #[serde(default)]
    pub reset_signature_streak: bool,
    /// Explicit number of additional agent attempts to grant (0..=25).
    #[serde(default)]
    pub grant_extra_attempts: u32,
    /// Optional bounded reason/audit note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Expected current task revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for UnblockRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(
            &mut issues,
            "/grant_extra_attempts",
            u64::from(self.grant_extra_attempts),
            0,
            u64::from(MAX_UNBLOCK_EXTRA_ATTEMPTS),
        );
        push_optional_text(
            &mut issues,
            "/reason",
            self.reason.as_deref(),
            MAX_UNBLOCK_REASON_CHARS,
        );
        issues
    }
}

/// `POST /api/v1/tasks/{task_id}/unblock` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnblockResponse {
    /// Task after transitioning `Blocked -> Ready` (revision incremented).
    pub task: TaskView,
    /// Whether the signature streak/chain was reset.
    pub reset_signature_streak: bool,
    /// Extra attempts granted by this unblock.
    pub granted_extra_attempts: u32,
    /// Enqueued `run_task` command id when a command was created/replayed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_command_id: Option<CommandId>,
}

/// One child draft in a split request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitChildDraftRequest {
    /// Optional stable key (normalized to lowercase; missing keys derive from the title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Child title.
    pub title: String,
    /// Optional child description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional child acceptance criteria.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Child kind; defaults to `implementation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<TaskKind>,
    /// Child priority; defaults to the parent priority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i32>,
    /// Optional explicit parent id; must equal the split parent task id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<TaskId>,
    /// Optional client draft id for cycle/self-parent validation (server assigns new ids).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<TaskId>,
}

/// `POST /api/v1/tasks/{task_id}/split` request body.
///
/// Provide either explicit `children` drafts or structured `findings` (converted into stable
/// remediation drafts); providing both or neither is a validation error.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitTaskRequest {
    /// Explicit child drafts (bounded to 20).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<SplitChildDraftRequest>,
    /// Structured findings converted into deterministic child drafts (bounded to 20).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<ReviewFinding>,
    /// Expected current parent task revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
}

impl Validate for SplitTaskRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let has_children = !self.children.is_empty();
        let has_findings = !self.findings.is_empty();
        if !has_children && !has_findings {
            issues.push(ValidationIssue::body(
                "/children",
                "required",
                "Provide at least one child draft or finding to split.",
            ));
        }
        if has_children && has_findings {
            issues.push(ValidationIssue::body(
                "/findings",
                "conflict",
                "Provide either children or findings, not both.",
            ));
        }
        let total = self.children.len() + self.findings.len();
        if total > MAX_SPLIT_CHILDREN {
            issues.push(ValidationIssue::body(
                if has_children {
                    "/children"
                } else {
                    "/findings"
                },
                "too_long",
                format!("A split may create at most {MAX_SPLIT_CHILDREN} children."),
            ));
        }
        for (index, child) in self.children.iter().enumerate() {
            let prefix = format!("/children/{index}");
            push_required_text(
                &mut issues,
                &format!("{prefix}/title"),
                &child.title,
                MAX_TASK_TITLE_CHARS,
            );
            push_optional_text(
                &mut issues,
                &format!("{prefix}/description"),
                child.description.as_deref(),
                MAX_TASK_TEXT_CHARS,
            );
            push_optional_text(
                &mut issues,
                &format!("{prefix}/acceptance_criteria"),
                child.acceptance_criteria.as_deref(),
                MAX_TASK_TEXT_CHARS,
            );
            push_optional_text(
                &mut issues,
                &format!("{prefix}/key"),
                child.key.as_deref(),
                MAX_SPLIT_CHILD_KEY_CHARS,
            );
            if let Some(priority) = child.priority {
                push_bounds_i64(
                    &mut issues,
                    &format!("{prefix}/priority"),
                    i64::from(priority),
                    -1_000_000,
                    1_000_000,
                );
            }
        }
        for (index, finding) in self.findings.iter().enumerate() {
            let prefix = format!("/findings/{index}");
            push_required_text(
                &mut issues,
                &format!("{prefix}/message"),
                &finding.message,
                MAX_SPLIT_FINDING_MESSAGE_CHARS,
            );
            push_optional_text(
                &mut issues,
                &format!("{prefix}/file"),
                Some(&finding.file),
                MAX_SPLIT_FINDING_FILE_CHARS,
            );
        }
        issues
    }
}

/// One planned child in the split response, carrying its stable key and created task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SplitChildView {
    /// Normalized stable child key.
    pub key: String,
    /// Created child task (persisted in `Backlog` with `parent_id` set to the split parent).
    pub task: TaskView,
}

/// `POST /api/v1/tasks/{task_id}/split` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SplitTaskResponse {
    /// Parent task after the split (now a goal with children).
    pub parent: TaskView,
    /// Status derived from children by the core parent-goal rule (`backlog` while any child is
    /// open).
    pub parent_derived_status: TaskStatus,
    /// Created children in deterministic stable-key order.
    pub children: Vec<SplitChildView>,
}

/// Child reference in a `task.split` event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SplitChildEventRef {
    /// Normalized stable child key.
    pub key: String,
    /// Created child task id.
    pub task_id: TaskId,
}

/// Payload of the additive `task.split` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskSplitEventPayload {
    /// Parent task id.
    pub parent_task_id: TaskId,
    /// Derived parent goal status.
    pub parent_derived_status: TaskStatus,
    /// Persisted parent status after the split.
    pub parent_status_after: TaskStatus,
    /// Number of created children.
    pub child_count: u32,
    /// Created children in stable-key order.
    pub children: Vec<SplitChildEventRef>,
}

/// Payload of the additive `task.unblocked` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskUnblockedEventPayload {
    /// Task id.
    pub task_id: TaskId,
    /// Previous status (`blocked`).
    pub from_status: TaskStatus,
    /// New status (`ready`).
    pub to_status: TaskStatus,
    /// Whether the review signature streak/chain was reset.
    pub reset_signature_streak: bool,
    /// Extra attempts granted.
    pub granted_extra_attempts: u32,
    /// Attempts used at unblock time.
    pub attempts_used: u32,
    /// Effective max attempts after unblock.
    pub max_attempts: u32,
    /// Enqueued `run_task` command id when created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_command_id: Option<CommandId>,
    /// Previous needs-attention reason, when present (redacted/bounded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_needs_attention_reason: Option<String>,
}

/// Payload of the additive `task.feedback_updated` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskFeedbackUpdatedEventPayload {
    /// Task id.
    pub task_id: TaskId,
    /// True when redacted retry guidance is present after the update.
    pub retry_guidance_present: bool,
    /// Character length of the stored redacted retry guidance (0 when cleared).
    pub retry_guidance_chars: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ReviewFindingSeverity, TaskStatus};
    use serde_json::json;
    use uuid::Uuid;

    fn uuid(seed: u32) -> Uuid {
        Uuid::parse_str(&format!("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e{seed:02x}"))
            .expect("fixture UUIDv7")
    }

    fn task_id() -> TaskId {
        TaskId::from_uuid(uuid(1))
    }

    #[test]
    fn update_retry_guidance_distinguishes_missing_from_null_and_validates() {
        let missing: Result<UpdateRetryGuidanceRequest, _> =
            serde_json::from_value(json!({ "expected_revision": 2 }));
        let missing = missing.expect("missing is valid syntax");
        assert!(missing.retry_guidance.is_none());
        assert!(missing.validate().is_err());

        let cleared: UpdateRetryGuidanceRequest = serde_json::from_value(json!({
            "retry_guidance": null
        }))
        .expect("null clears");
        assert_eq!(cleared.retry_guidance, Some(None));
        assert!(cleared.validate().is_ok());

        let set: UpdateRetryGuidanceRequest = serde_json::from_value(json!({
            "retry_guidance": "Focus on the failing test",
            "expected_revision": 3
        }))
        .expect("value sets");
        assert_eq!(
            set.retry_guidance,
            Some(Some("Focus on the failing test".to_owned()))
        );
        assert_eq!(set.expected_revision, Some(3));

        let too_long = UpdateRetryGuidanceRequest {
            retry_guidance: Some(Some("x".repeat(MAX_TASK_TEXT_CHARS + 1))),
            expected_revision: None,
        };
        let issues = too_long.validate().expect_err("too long");
        assert_eq!(issues[0].path, "/retry_guidance");
        assert_eq!(issues[0].code, "too_long");

        assert!(
            serde_json::from_value::<UpdateRetryGuidanceRequest>(json!({
                "retry_guidance": "ok",
                "unknown_field": true
            }))
            .is_err()
        );
    }

    #[test]
    fn unblock_request_defaults_and_bounds() {
        let empty: UnblockRequest = serde_json::from_value(json!({})).expect("defaults");
        assert!(!empty.reset_signature_streak);
        assert_eq!(empty.grant_extra_attempts, 0);
        assert!(empty.validate().is_ok());

        let valid: UnblockRequest = serde_json::from_value(json!({
            "reset_signature_streak": true,
            "grant_extra_attempts": MAX_UNBLOCK_EXTRA_ATTEMPTS,
            "reason": "Human checked the failure",
            "expected_revision": 4
        }))
        .expect("valid unblock");
        assert!(valid.validate().is_ok());

        let invalid = UnblockRequest {
            reset_signature_streak: false,
            grant_extra_attempts: MAX_UNBLOCK_EXTRA_ATTEMPTS + 1,
            reason: Some("r".repeat(MAX_UNBLOCK_REASON_CHARS + 1)),
            expected_revision: None,
        };
        let issues = invalid.validate().expect_err("invalid bounds");
        assert!(
            issues
                .iter()
                .any(|issue| issue.path == "/grant_extra_attempts")
        );
        assert!(issues.iter().any(|issue| issue.path == "/reason"));

        assert!(
            serde_json::from_value::<UnblockRequest>(json!({
                "reset_signature_streak": true,
                "surprise": 1
            }))
            .is_err()
        );
    }

    #[test]
    fn split_request_validation_covers_children_findings_and_caps() {
        let empty = SplitTaskRequest::default();
        assert!(empty.validate().is_err());

        let both = SplitTaskRequest {
            children: vec![SplitChildDraftRequest {
                key: None,
                title: "Child".to_owned(),
                description: None,
                acceptance_criteria: None,
                kind: None,
                priority: None,
                parent_id: None,
                draft_id: None,
            }],
            findings: vec![ReviewFinding {
                file: "src/lib.rs".to_owned(),
                line: Some(1),
                severity: ReviewFindingSeverity::Major,
                message: "Fix it".to_owned(),
            }],
            expected_revision: None,
        };
        let issues = both.validate().expect_err("both provided");
        assert!(issues.iter().any(|issue| issue.path == "/findings"));

        let too_many = SplitTaskRequest {
            children: (0..=MAX_SPLIT_CHILDREN)
                .map(|index| SplitChildDraftRequest {
                    key: Some(format!("child-{index}")),
                    title: format!("Child {index}"),
                    description: None,
                    acceptance_criteria: None,
                    kind: None,
                    priority: None,
                    parent_id: None,
                    draft_id: None,
                })
                .collect(),
            findings: Vec::new(),
            expected_revision: None,
        };
        let issues = too_many.validate().expect_err("cap");
        assert!(issues.iter().any(|issue| issue.path == "/children"));

        let valid = SplitTaskRequest {
            children: vec![SplitChildDraftRequest {
                key: Some("fix-footer".to_owned()),
                title: "Fix footer overlap".to_owned(),
                description: Some("Move the button above the footer.".to_owned()),
                acceptance_criteria: Some("Footer no longer overlaps at 1440px.".to_owned()),
                kind: Some(TaskKind::Implementation),
                priority: Some(5),
                parent_id: Some(task_id()),
                draft_id: None,
            }],
            findings: Vec::new(),
            expected_revision: Some(7),
        };
        assert!(valid.validate().is_ok());
        let roundtrip = serde_json::to_value(&valid).expect("serialize");
        let parsed: SplitTaskRequest = serde_json::from_value(roundtrip).expect("roundtrip");
        assert_eq!(parsed, valid);
    }

    #[test]
    fn feedback_history_dtos_roundtrip_and_strict_query_rejects_unknown() {
        let timestamp = Timestamp::from_unix_millis(1_800_000_000_000).expect("timestamp");
        let decision = FeedbackDecisionView {
            id: crate::ids::ReviewDecisionId::from_uuid(uuid(2)),
            run_id: RunId::from_uuid(uuid(3)),
            task_id: task_id(),
            source: ReviewDecisionSource::ReviewerAgent,
            actor_account_id: None,
            verdict: ReviewDecisionVerdict::Reject,
            feedback: Some("Please fix the parser".to_owned()),
            feedback_signature: Some("a".repeat(64)),
            findings: vec![ReviewFinding {
                file: "src/parser.rs".to_owned(),
                line: Some(12),
                severity: ReviewFindingSeverity::Blocker,
                message: "Panic on empty input".to_owned(),
            }],
            policy_snapshot: Metadata::new(),
            created_at: timestamp,
        };
        let view = TaskFeedbackView {
            task_id: task_id(),
            project_id: ProjectId::from_uuid(uuid(4)),
            task_status: TaskStatus::Blocked,
            task_revision: 4,
            retry_guidance: Some("Check empty input".to_owned()),
            last_feedback_signature: Some("a".repeat(64)),
            same_signature_streak: 2,
            needs_attention_reason: Some("same_signature".to_owned()),
            unblock_guidance: Some(UnblockGuidance::RevisedScope),
            attempts_used: 3,
            max_attempts: 3,
            infrastructure_attempts: 1,
            max_infrastructure_attempts: 5,
            decisions: CursorPage::from_items(vec![decision]),
        };
        let value = serde_json::to_value(&view).expect("serialize");
        let parsed: TaskFeedbackView = serde_json::from_value(value).expect("roundtrip");
        assert_eq!(parsed, view);

        let query: FeedbackHistoryQuery =
            serde_json::from_value(json!({ "limit": 20, "cursor": "abc" })).expect("query");
        assert!(query.validate().is_ok());
        assert!(
            serde_json::from_value::<FeedbackHistoryQuery>(json!({ "limit": 20, "q": "x" }))
                .is_err()
        );
        let bad_limit = FeedbackHistoryQuery {
            limit: Some(201),
            cursor: None,
        };
        assert!(bad_limit.validate().is_err());
    }

    #[test]
    fn event_payloads_serialize_snake_case() {
        let payload = TaskSplitEventPayload {
            parent_task_id: task_id(),
            parent_derived_status: TaskStatus::Backlog,
            parent_status_after: TaskStatus::Blocked,
            child_count: 1,
            children: vec![SplitChildEventRef {
                key: "fix-one".to_owned(),
                task_id: task_id(),
            }],
        };
        let value = serde_json::to_value(&payload).expect("split payload");
        assert_eq!(value["parent_derived_status"], "backlog");
        assert_eq!(value["parent_status_after"], "blocked");
        assert_eq!(value["children"][0]["key"], "fix-one");

        let feedback = TaskFeedbackUpdatedEventPayload {
            task_id: task_id(),
            retry_guidance_present: true,
            retry_guidance_chars: 12,
        };
        let value = serde_json::to_value(&feedback).expect("feedback payload");
        assert_eq!(value["retry_guidance_present"], true);
    }
}
