//! Supervisor Ready-queue idle-wait diagnostics and incident read models (AT-S04).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::Metadata;
use crate::ids::{ProjectId, TaskId};
use crate::time::Timestamp;

/// Why long-waiting Ready work is not being picked up.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitCause {
    /// No active worker is registered/heartbeating to claim work.
    WorkerUnavailable,
    /// Active workers exist but capacity is saturated.
    Capacity,
    /// Ready work is waiting on an open dependency.
    Dependencies,
    /// The project working-hours schedule is closed or schedule-paused.
    WorkingHours,
    /// Review work awaiting a decision is occupying saturated capacity.
    Review,
    /// An open budget wait blocks the task.
    Budget,
}

impl ReadyWaitCause {
    /// Every cause in deterministic priority order.
    pub const ALL: [Self; 6] = [
        Self::WorkerUnavailable,
        Self::Capacity,
        Self::Review,
        Self::WorkingHours,
        Self::Budget,
        Self::Dependencies,
    ];

    /// Stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkerUnavailable => "worker_unavailable",
            Self::Capacity => "capacity",
            Self::Dependencies => "dependencies",
            Self::WorkingHours => "working_hours",
            Self::Review => "review",
            Self::Budget => "budget",
        }
    }

    /// Parses a persisted/wire cause name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|cause| cause.as_str() == value)
    }

    /// True when this cause opens an incident alert.
    #[must_use]
    pub const fn is_actionable(self) -> bool {
        matches!(self, Self::WorkerUnavailable | Self::Capacity)
    }
}

/// Overall Ready-queue wait disposition at an explicit time.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitState {
    /// No Ready task has waited longer than the threshold.
    Healthy,
    /// Long-waiting Ready work is legitimately waiting (no alert).
    Waiting,
    /// Long-waiting Ready work is actionable (incident alert).
    Alert,
    /// Long-waiting Ready work is paused or draining (no alert).
    Suppressed,
}

/// Incident lifecycle status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitIncidentStatus {
    /// Incident is active for the project.
    Open,
    /// Incident was automatically or explicitly resolved.
    Resolved,
}

/// How an incident was resolved.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitResolution {
    /// A listed Ready task was claimed or started.
    PickedUp,
    /// The remaining wait became a legitimate explained wait or pause/drain.
    LegitimateWait,
    /// Ready work disappeared for another reason (cancelled, deleted, threshold changed).
    Cleared,
}

/// Severity derived from the primary cause.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitSeverity {
    /// Actionable capacity saturation.
    Warning,
    /// No active worker available.
    Critical,
}

/// Persisted Ready-wait incident history item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadyWaitIncidentView {
    /// Incident id.
    pub id: String,
    /// Owning project.
    pub project_id: ProjectId,
    /// Actionable cause.
    pub cause: ReadyWaitCause,
    /// Current incident status.
    pub status: ReadyWaitIncidentStatus,
    /// Severity derived from the cause.
    pub severity: ReadyWaitSeverity,
    /// Number of long-waiting Ready tasks covered by the incident.
    pub ready_task_count: u32,
    /// Oldest Ready task timestamp.
    pub oldest_ready_at: Timestamp,
    /// Oldest wait duration in milliseconds at the latest observation.
    pub oldest_wait_ms: u64,
    /// Bounded summary sentence.
    pub summary: String,
    /// Human-readable explanation.
    pub explanation: String,
    /// Deterministic operator recommendation.
    pub recommendation: String,
    /// Representative Ready task ids (bounded, sorted).
    pub task_ids: Vec<TaskId>,
    /// When the incident opened.
    pub opened_at: Timestamp,
    /// When the incident was last observed while open (or `resolved_at`).
    pub last_observed_at: Timestamp,
    /// Resolution timestamp when resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<Timestamp>,
    /// Resolution kind when resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<ReadyWaitResolution>,
}

/// A project-wide limit independent of individual incident thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadyHoldReason {
    /// The project reached its time limit.
    Deadline,
    /// Only one Design preview has permission to start.
    PreviewOnly,
    /// The preview scope remains in place until an explicit operator decision.
    PreviewPaused,
    /// Working hours have temporarily paused the selected preview.
    WorkingHours,
}

/// The number of Ready tasks on hold, without exposing restricted resource identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadyHoldView {
    /// Which project gate is holding the queue.
    pub reason: ReadyHoldReason,
    /// Count across the project before any single-job filter.
    pub ready_count: u32,
    /// Revision for an explicit change of scope after a preview, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_revision: Option<u64>,
}

/// `GET /api/v1/projects/{project_id}/supervisor/ready-wait` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadyWaitView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Independent of the waiting threshold; a healthy incident check can coexist with a hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<ReadyHoldView>,
    /// Explicit evaluation time.
    pub evaluated_at: Timestamp,
    /// Configured long-wait threshold in milliseconds.
    pub threshold_ms: u64,
    /// Current disposition.
    pub state: ReadyWaitState,
    /// Primary cause when waiting/alerting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<ReadyWaitCause>,
    /// True when an incident alert is currently open for this project.
    pub alert: bool,
    /// Ready tasks in the current selection, excluding work outside the selected scope.
    pub total_ready_count: u32,
    /// Number of Ready tasks that exceeded the threshold.
    pub long_waiting_count: u32,
    /// Number of long-waiting Ready tasks contributing to the primary disposition/cause.
    pub primary_task_count: u32,
    /// Subset of the primary dependency waits requiring a Design preview or source.
    #[serde(default)]
    pub design_waiting_count: u32,
    /// Primary dependency waits missing a human Capture input. May overlap Design waits.
    #[serde(default)]
    pub capture_waiting_count: u32,
    /// Oldest Ready task timestamp among the tasks contributing to the primary cause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_oldest_ready_at: Option<Timestamp>,
    /// Oldest wait duration in milliseconds among the tasks contributing to the primary cause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_oldest_wait_ms: Option<u64>,
    /// Oldest Ready task timestamp when any Ready task exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_ready_at: Option<Timestamp>,
    /// Oldest wait duration in milliseconds when any Ready task exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_wait_ms: Option<u64>,
    /// Task ids contributing to the current primary cause (bounded).
    pub task_ids: Vec<TaskId>,
    /// Bounded summary sentence.
    pub summary: String,
    /// Human-readable explanation shown in the Hub.
    pub explanation: String,
    /// Deterministic operator recommendation shown in the Hub.
    pub recommendation: String,
    /// Per-cause counts for long-waiting Ready tasks.
    pub cause_counts: Metadata,
    /// Currently open incident, when any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_incident: Option<ReadyWaitIncidentView>,
    /// Recent incident history for the project (newest first, bounded).
    pub incidents: Vec<ReadyWaitIncidentView>,
}
