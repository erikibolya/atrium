//! JSON DTOs and persisted row shapes for scheduled autonomy.

#![allow(missing_docs)]

use atrium_contracts::time::Timestamp;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

/// Hard cap for a single session budget in integer micro-units ($1000).
pub const MAX_SESSION_BUDGET_MICROS: u64 = 1_000_000_000;
/// Minimum session duration in minutes.
pub const MIN_DURATION_MINUTES: u32 = 5;
/// Maximum session duration in minutes.
pub const MAX_DURATION_MINUTES: u32 = 480;
/// Minimum interval cadence in minutes.
pub const MIN_INTERVAL_MINUTES: u32 = 15;
/// Maximum interval cadence in minutes (one week).
pub const MAX_INTERVAL_MINUTES: u32 = 10_080;
/// Maximum proposals per session.
pub const MAX_PROPOSALS: u32 = 10;
/// Maximum consecutive skipped occurrences before auto-pause.
pub const MAX_CONSECUTIVE_SKIPPED: u32 = 3;
/// Normative message for the human-review-mode requirement.
pub const HUMAN_REVIEW_REQUIRED_MESSAGE: &str = "Autonomy requires human_approval review mode; switch the project review policy to \
     human_approval or cancel this schedule.";

/// Schedule lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyScheduleState {
    /// Created but not enabled.
    Draft,
    /// Enabled; due at `next_occurrence_at`.
    Enabled,
    /// Paused by a human or auto-paused after repeated skips.
    Paused,
    /// Terminal: all occurrences consumed or end reached.
    Completed,
    /// Terminal: cancelled by a human.
    Cancelled,
}

impl AutonomyScheduleState {
    /// Stable database/wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Enabled => "enabled",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses a stored state name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "enabled" => Some(Self::Enabled),
            "paused" => Some(Self::Paused),
            "completed" => Some(Self::Completed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// Schedule cadence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyCadence {
    /// Single occurrence at `starts_at`.
    Once,
    /// Recurring every `interval_minutes`.
    Interval,
    /// Daily at `local_time` in `timezone`.
    Daily,
    /// Weekly on `days_of_week` at `local_time` in `timezone`.
    Weekly,
}

impl AutonomyCadence {
    /// Stable database/wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Interval => "interval",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
        }
    }

    /// Parses a stored cadence name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "once" => Some(Self::Once),
            "interval" => Some(Self::Interval),
            "daily" => Some(Self::Daily),
            "weekly" => Some(Self::Weekly),
            _ => None,
        }
    }
}

/// Persisted schedule row.
#[derive(Debug, Clone)]
pub struct AutonomyScheduleRow {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub state: AutonomyScheduleState,
    pub cadence: AutonomyCadence,
    pub timezone: String,
    pub starts_at: OffsetDateTime,
    pub local_time: Option<String>,
    pub days_of_week: Vec<u8>,
    pub interval_minutes: Option<u32>,
    pub duration_minutes: u32,
    pub budget_cap_micros: u64,
    pub max_proposals: u32,
    pub ends_at: Option<OffsetDateTime>,
    pub max_occurrences: Option<u32>,
    pub occurrence_count: u32,
    pub consecutive_skipped: u32,
    pub next_occurrence_at: Option<OffsetDateTime>,
    pub revision: u64,
    pub created_by: Option<Uuid>,
    pub updated_by: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Schedule read model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyScheduleView {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub state: AutonomyScheduleState,
    pub cadence: AutonomyCadence,
    pub timezone: String,
    pub starts_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_time: Option<String>,
    pub days_of_week: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval_minutes: Option<u32>,
    pub duration_minutes: u32,
    pub budget_cap_micros: u64,
    pub max_proposals: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_occurrences: Option<u32>,
    pub occurrence_count: u32,
    pub consecutive_skipped: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_occurrence_at: Option<Timestamp>,
    pub revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_by: Option<Uuid>,
    pub updated_by: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// `POST /api/v1/projects/{project_id}/autonomy/schedules` request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAutonomyScheduleRequest {
    /// Schedule name.
    pub name: String,
    /// Cadence.
    pub cadence: AutonomyCadence,
    /// IANA timezone id.
    pub timezone: String,
    /// First occurrence/anchor timestamp (UTC).
    pub starts_at: Timestamp,
    /// Local start `HH:mm` required for daily/weekly cadences.
    #[serde(default)]
    pub local_time: Option<String>,
    /// ISO weekdays `1..=7` required for weekly cadences.
    #[serde(default, alias = "days")]
    pub days_of_week: Option<Vec<u8>>,
    /// Interval minutes for interval cadences.
    #[serde(default)]
    pub interval_minutes: Option<u32>,
    /// Session window duration in minutes (5..=480).
    pub duration_minutes: u32,
    /// Finite session budget cap in integer micro-units.
    pub budget_cap_micros: u64,
    /// Maximum proposals per session (0..=10, defaults to 3).
    #[serde(default)]
    pub max_proposals: Option<u32>,
    /// Optional recurring terminator.
    #[serde(default)]
    pub ends_at: Option<Timestamp>,
    /// Optional maximum number of occurrences (recurring cadences only).
    #[serde(default)]
    pub max_occurrences: Option<u32>,
    /// When true the schedule is created enabled (defaults to draft).
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// `PATCH /api/v1/projects/{project_id}/autonomy/schedules/{schedule_id}` request body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateAutonomyScheduleRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub starts_at: Option<Timestamp>,
    #[serde(
        default,
        deserialize_with = "crate::autonomy::handlers::deserialize_double_string"
    )]
    pub local_time: Option<Option<String>>,
    #[serde(default)]
    pub days_of_week: Option<Vec<u8>>,
    #[serde(
        default,
        deserialize_with = "crate::autonomy::handlers::deserialize_double_u32"
    )]
    pub interval_minutes: Option<Option<u32>>,
    #[serde(default)]
    pub duration_minutes: Option<u32>,
    #[serde(default)]
    pub budget_cap_micros: Option<u64>,
    #[serde(default)]
    pub max_proposals: Option<u32>,
    #[serde(
        default,
        deserialize_with = "crate::autonomy::handlers::deserialize_double_timestamp"
    )]
    pub ends_at: Option<Option<Timestamp>>,
    #[serde(
        default,
        deserialize_with = "crate::autonomy::handlers::deserialize_double_u32"
    )]
    pub max_occurrences: Option<Option<u32>>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// Optional action request (`enable`, `pause`, `resume`, `cancel`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleActionRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// Persisted session row.
#[derive(Debug, Clone)]
pub struct AutonomySessionRow {
    pub id: Uuid,
    pub schedule_id: Uuid,
    pub project_id: Uuid,
    pub occurrence_at: OffsetDateTime,
    pub occurrence_at_local: String,
    pub timezone: String,
    pub dst_adjustment: String,
    pub idempotency_key: String,
    pub state: String,
    pub stop_reason: Option<String>,
    pub stop_detail: Option<String>,
    pub started_at: Option<OffsetDateTime>,
    pub ends_at: Option<OffsetDateTime>,
    pub ended_at: Option<OffsetDateTime>,
    pub finalized_at: Option<OffsetDateTime>,
    pub budget_cap_micros: u64,
    pub spend_micros: u64,
    pub proposal_spend_micros: u64,
    pub loop_started_by_session: bool,
    pub loop_status_at_start: Option<String>,
    pub loop_status_at_end: Option<String>,
    pub report_version: Option<u32>,
    pub report_generated_at: Option<OffsetDateTime>,
    pub report_error: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Session read model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomySessionView {
    pub id: Uuid,
    pub schedule_id: Uuid,
    pub project_id: Uuid,
    pub occurrence_at: Timestamp,
    pub occurrence_at_local: String,
    pub timezone: String,
    pub dst_adjustment: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finalized_at: Option<Timestamp>,
    pub budget_cap_micros: u64,
    pub spend_micros: u64,
    pub proposal_spend_micros: u64,
    pub loop_started_by_session: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_status_at_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loop_status_at_end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_version: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_generated_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Feature cards for the session review surface (present on session detail reads).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features: Option<Vec<AutonomyFeatureView>>,
    /// Continuation for GET .../features when the inline page is incomplete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub features_next_cursor: Option<String>,
}

#[derive(Default, Serialize)]
pub(super) struct FeaturePage {
    pub items: Vec<AutonomyFeatureView>,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `POST .../sessions/{session_id}/stop` optional request body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopSessionRequest {
    /// Optional human stop detail (bounded/redacted).
    #[serde(default)]
    pub detail: Option<String>,
}

/// Proposal read model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyProposalView {
    pub id: Uuid,
    pub session_id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub acceptance_criteria: String,
    pub rationale: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    pub priority: u32,
    pub estimated_budget_micros: u64,
    pub state: String,
    pub ordinal: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Persisted proposal row.
#[derive(Debug, Clone)]
pub struct AutonomyProposalRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub description: String,
    pub acceptance_criteria: String,
    pub rationale: String,
    pub role_key: Option<String>,
    pub priority: u32,
    pub estimated_budget_micros: u64,
    pub state: String,
    pub ordinal: u32,
    pub task_id: Option<Uuid>,
    pub feedback: Option<String>,
    pub decided_by: Option<Uuid>,
    pub decided_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// `POST .../proposals/{proposal_id}/reject` request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RejectProposalRequest {
    /// Required human feedback (1..=4000 chars).
    pub feedback: String,
}

/// Report read model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyReportView {
    pub id: Uuid,
    pub session_id: Uuid,
    pub project_id: Uuid,
    pub version: u32,
    pub schema_version: String,
    pub trigger: String,
    pub report: Value,
    pub content_hash: String,
    pub generated_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed_by: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_note: Option<String>,
}

/// Persisted report row.
#[derive(Debug, Clone)]
pub struct AutonomyReportRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub project_id: Uuid,
    pub version: u32,
    pub schema_version: String,
    pub trigger: String,
    pub report: Value,
    pub content_hash: String,
    pub generated_at: OffsetDateTime,
    pub reviewed_at: Option<OffsetDateTime>,
    pub reviewed_by: Option<Uuid>,
    pub review_note: Option<String>,
}

/// `POST .../report/reviewed` request body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewReportRequest {
    /// Version displayed to the reviewer; older clients omit this check.
    #[serde(default)]
    pub expected_version: Option<u32>,
    /// Optional bounded review note.
    #[serde(default)]
    pub note: Option<String>,
}

/// Decision/audit row view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyDecisionView {
    pub id: Uuid,
    pub project_id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<Uuid>,
    pub kind: String,
    pub actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_account_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    pub payload: Value,
    pub created_at: Timestamp,
}

/// Human decision on one autonomy-linked feature run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureDecision {
    /// Approve the feature; the shared review service enqueues the merge when permitted.
    Approve,
    /// Request changes with a required note; the shared feedback gate requeues the task.
    RequestChanges,
    /// Reject the feature with a required note; the task is blocked and the branch kept.
    Reject,
}

impl FeatureDecision {
    /// Stable wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::RequestChanges => "request_changes",
            Self::Reject => "reject",
        }
    }

    /// Human review-decision verdict persisted in `review_decisions.verdict`.
    #[must_use]
    pub const fn review_verdict(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::RequestChanges => "request_changes",
            Self::Reject => "reject",
        }
    }
}

impl<'de> Deserialize<'de> for FeatureDecision {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
        match normalized.as_str() {
            "approve" | "approved" => Ok(Self::Approve),
            "reject" | "rejected" => Ok(Self::Reject),
            "request_changes" | "requestchanges" | "changes" | "request_change" => {
                Ok(Self::RequestChanges)
            }
            _ => Err(serde::de::Error::custom(
                "decision must be approve, request_changes or reject",
            )),
        }
    }
}

/// `POST .../sessions/{session_id}/features/{task_id}/decision` request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureDecisionRequest {
    /// Approve, request changes or reject.
    pub decision: FeatureDecision,
    /// Optional note for approve; required non-empty note for request changes and reject.
    #[serde(default, alias = "feedback")]
    pub note: Option<String>,
    /// Expected run id so a stale review page can never decide a newer run.
    #[serde(alias = "runId")]
    pub run_id: Uuid,
}

/// Persisted human decision on one feature run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyFeatureDecisionView {
    /// Decision label (`approve`, `request_changes`, `reject`).
    pub decision: String,
    /// Always `human` for this surface.
    pub actor: String,
    /// Deciding account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor_account_id: Option<Uuid>,
    /// Human note/feedback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Persisted review decision id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_decision_id: Option<Uuid>,
    /// Task status after the decision.
    pub task_status: String,
    /// Run status after the decision.
    pub run_status: String,
    /// True when an approve authorized a merge command.
    pub merged: bool,
    /// Merge command id when authorized.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_command_id: Option<Uuid>,
    /// Replacement run command id when the task returned to Ready.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_run_command_id: Option<Uuid>,
    /// When the decision was recorded.
    pub decided_at: Timestamp,
}

/// Feature review card for an autonomy-linked task and its latest run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomyFeatureView {
    /// Task id.
    pub task_id: Uuid,
    /// Owning autonomy session.
    pub session_id: Uuid,
    /// Proposal that created this task, when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<Uuid>,
    /// Task title.
    pub title: String,
    /// Task description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Task acceptance criteria.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    /// Persisted task status.
    pub status: String,
    /// Latest run id, when a run exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_id: Option<Uuid>,
    /// Latest run status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_status: Option<String>,
    /// Latest run attempt number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_number: Option<u32>,
    /// Latest run branch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch_name: Option<String>,
    /// Latest run head commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
    /// Latest run merge commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    /// Verify command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Verify exit code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_exit_code: Option<i32>,
    /// Bounded verify output excerpt.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_output: Option<String>,
    /// Timeout takes precedence over exit zero when recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_timed_out: Option<bool>,
    /// Verification wall time in milliseconds, when recorded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_duration_ms: Option<u64>,
    /// The output was shortened by the worker or the server, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify_output_truncated: Option<bool>,
    /// Latest reviewer-agent verdict (`approve`/`reject`/`error`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer_verdict: Option<String>,
    /// Latest reviewer-agent feedback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewer_feedback: Option<String>,
    /// Latest reviewer-agent findings array.
    #[serde(default)]
    pub reviewer_findings: Value,
    /// Persisted human decision, when made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<AutonomyFeatureDecisionView>,
    /// True when a human decision can be applied to the latest run now.
    pub can_decide: bool,
    /// True when `request_changes` may requeue the task (session still active).
    pub can_request_changes: bool,
}

/// Response for one per-feature autonomy review decision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureDecisionResponse {
    /// Owning autonomy session.
    pub session_id: Uuid,
    /// Decided task.
    pub task_id: Uuid,
    /// Decided run.
    pub run_id: Uuid,
    /// Applied decision.
    pub decision: FeatureDecision,
    /// Human note/feedback.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Persisted human review decision id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_decision_id: Option<Uuid>,
    /// Task status after applying the decision.
    pub task_status: String,
    /// Run status after applying the decision.
    pub run_status: String,
    /// True when approve authorized a merge command.
    pub merged: bool,
    /// Merge command id when authorized.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_command_id: Option<Uuid>,
    /// Replacement `run_task` command id when the task returned to Ready.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_run_command_id: Option<Uuid>,
    /// True when the same decision was already persisted and returned idempotently.
    pub replayed: bool,
    /// Re-read feature card after the decision.
    pub feature: AutonomyFeatureView,
}

/// Generic list response for autonomy collections.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListView<T> {
    pub items: Vec<T>,
}
