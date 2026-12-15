//! Review decision submit/summary DTOs.
//!
//! Reviewer-agent verdicts, human decisions and deterministic policy outcomes are distinct:
//! reviewer approval is evidence only, human approval is recorded with `source = human`, and the
//! server policy gate decides whether a merge command may be enqueued. Visual proof or design
//! approval never bypasses verify/review.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::Metadata;
use crate::domain::{ReviewFinding, ReviewVerdict, RunStatus, TaskStatus};
use crate::ids::{AccountId, ReviewDecisionId, RunId, TaskId};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue, push_optional_text};

/// Source of a recorded review decision.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecisionSource {
    /// Reviewer agent verdict stored as evidence/pre-policy input.
    ReviewerAgent,
    /// Explicit human decision.
    Human,
    /// Server/system policy decision.
    System,
}

/// Verdict recorded on a review decision.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecisionVerdict {
    /// Approve the run.
    Approve,
    /// Reject the run and apply the feedback gate.
    Reject,
    /// Request changes with feedback; treated as rejection feedback.
    RequestChanges,
}

/// Review decision read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewDecisionView {
    /// Decision id.
    pub id: ReviewDecisionId,
    /// Run the decision applies to.
    pub run_id: RunId,
    /// Task owning the run.
    pub task_id: TaskId,
    /// Decision source.
    pub source: ReviewDecisionSource,
    /// Human account when `source` is `human`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_account_id: Option<AccountId>,
    /// Decision verdict.
    pub verdict: ReviewDecisionVerdict,
    /// Reviewer or human feedback text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Canonical feedback signature when computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_signature: Option<String>,
    /// Structured findings.
    #[serde(default)]
    pub findings: Vec<ReviewFinding>,
    /// Policy snapshot at decision time.
    #[serde(default)]
    pub policy_snapshot: Metadata,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// `POST /api/v1/runs/{run_id}/review` request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewSubmitRequest {
    /// Human decision.
    pub decision: ReviewDecisionVerdict,
    /// Feedback for rejection/request-changes (or optional notes for approval).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// Optional structured findings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<ReviewFinding>,
}

impl Validate for ReviewSubmitRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(&mut issues, "/feedback", self.feedback.as_deref(), 16_000);
        let has_feedback = self
            .feedback
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
        if self.decision != ReviewDecisionVerdict::Approve
            && !has_feedback
            && self.findings.is_empty()
        {
            issues.push(ValidationIssue::body(
                "/feedback",
                "required",
                "Reject and request_changes decisions require feedback or findings.",
            ));
        }
        for (index, finding) in self.findings.iter().enumerate() {
            if finding.message.trim().is_empty() {
                issues.push(ValidationIssue::body(
                    format!("/findings/{index}/message"),
                    "required",
                    "Finding message must not be empty.",
                ));
            }
            if finding.message.chars().count() > 4000 {
                issues.push(ValidationIssue::body(
                    format!("/findings/{index}/message"),
                    "too_long",
                    "Finding message must be at most 4000 characters.",
                ));
            }
        }
        issues
    }
}

/// `POST /api/v1/runs/{run_id}/review` response carrying the resulting statuses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewSubmitResponse {
    /// Stored decision.
    pub decision: ReviewDecisionView,
    /// Run status after applying the decision.
    pub run_status: RunStatus,
    /// Task status after applying policy/feedback rules.
    pub task_status: TaskStatus,
}

/// Review summary embedded in run detail responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewSummaryView {
    /// True when the run is waiting for a human decision.
    pub awaiting_human: bool,
    /// Latest recorded decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_decision: Option<ReviewDecisionView>,
    /// Reviewer-agent verdict when one was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_verdict: Option<ReviewVerdict>,
    /// Reviewer-agent findings.
    #[serde(default)]
    pub reviewer_findings: Vec<ReviewFinding>,
    /// Reviewer-agent feedback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_feedback: Option<String>,
    /// Canonical feedback signature of the latest rejection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_signature: Option<String>,
}
