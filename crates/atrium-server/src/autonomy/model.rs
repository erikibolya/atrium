//! JSON DTOs and persisted row shapes for scheduled autonomy.

#![allow(missing_docs)]

use atrium_contracts::time::Timestamp;
use serde::{Deserialize, Serialize};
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

/// Generic list response for autonomy collections.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListView<T> {
    pub items: Vec<T>,
}
