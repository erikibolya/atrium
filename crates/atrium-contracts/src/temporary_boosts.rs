//! Contracts for temporary externalist boost modes (P9-11).
//!
//! Strict additive wire DTOs for Duration / TaskSet / Auto temporary agent boosts. Existing
//! `capacity_slots` budget boosts remain on their original `/boosts` surface.

#![allow(clippy::doc_markdown)]

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{
    AccountId, ProjectId, RunId, TaskId, TeamId, TemporaryAgentBoostId, TemporaryAgentId,
};
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};

/// Maximum externalists one boost may request.
pub const MAX_TEMPORARY_AGENTS_PER_BOOST: u32 = 8;
/// Minimum duration/auto boost length in minutes.
pub const MIN_TEMPORARY_BOOST_MINUTES: u32 = 1;
/// Maximum duration/auto boost length in minutes.
pub const MAX_TEMPORARY_BOOST_MINUTES: u32 = 240;
/// Maximum tasks in an immutable TaskSet snapshot.
pub const MAX_TEMPORARY_BOOST_TASK_IDS: usize = 500;
/// Maximum roles requested in one boost.
pub const MAX_TEMPORARY_BOOST_ROLES: usize = 16;

/// How a temporary externalist boost decides when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemporaryAgentBoostMode {
    /// Ends at a chosen duration boundary.
    Duration,
    /// Ends when every task in its immutable snapshot is terminal, or on stop.
    Taskset,
    /// Ends at a chosen ceiling with auto demand allocation.
    Auto,
}

impl TemporaryAgentBoostMode {
    /// Stable wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Duration => "duration",
            Self::Taskset => "taskset",
            Self::Auto => "auto",
        }
    }
}

/// Lifecycle status of one temporary externalist boost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemporaryAgentBoostStatus {
    /// Contributing temporary agents and eligible for new claims.
    Active,
    /// Duration/auto boundary elapsed.
    Expired,
    /// Every TaskSet snapshot task became terminal.
    Completed,
    /// A human stopped the boost.
    Stopped,
}

/// One role's requested/granted agent allocation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemporaryAgentBoostRole {
    /// Project role key.
    pub role_key: String,
    /// Requested or granted externalists.
    pub agents: u32,
}

/// Strict start/preview request for one temporary externalist boost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemporaryAgentBoostStartRequest {
    /// Optional team scope (defaults to project default team).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Duration, TaskSet or Auto mode.
    pub mode: TemporaryAgentBoostMode,
    /// Requested role mix (required for Duration/TaskSet, ignored for Auto).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<TemporaryAgentBoostRole>,
    /// Duration in minutes (required for Duration/Auto; clamped 1..=240 by validation).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_minutes: Option<u32>,
    /// TaskSet immutable task snapshot (required for TaskSet unless snapshot flag is set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_ids: Option<Vec<TaskId>>,
    /// Snapshot current claimable project tasks when `task_ids` is omitted (TaskSet only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_claimable_tasks: Option<bool>,
    /// Hard ceiling for Auto mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<u32>,
}

impl Validate for TemporaryAgentBoostStartRequest {
    #[allow(clippy::too_many_lines)]
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if self.roles.len() > MAX_TEMPORARY_BOOST_ROLES {
            issues.push(ValidationIssue::body(
                "/roles",
                "out_of_range",
                "Too many role allocations.",
            ));
        }
        let mut total = 0_u32;
        for (index, role) in self.roles.iter().enumerate() {
            let path = format!("/roles/{index}");
            if role.role_key.trim().is_empty() || role.role_key.chars().count() > 64 {
                issues.push(ValidationIssue::body(
                    format!("{path}/role_key"),
                    "invalid_value",
                    "Role key must be 1..=64 characters.",
                ));
            }
            if role.agents == 0 || role.agents > MAX_TEMPORARY_AGENTS_PER_BOOST {
                issues.push(ValidationIssue::body(
                    format!("{path}/agents"),
                    "out_of_range",
                    "Agents must be between 1 and 8.",
                ));
            }
            total = total.saturating_add(role.agents);
        }
        match self.mode {
            TemporaryAgentBoostMode::Duration => {
                if self.roles.is_empty() || total == 0 {
                    issues.push(ValidationIssue::body(
                        "/roles",
                        "required",
                        "At least one role allocation is required.",
                    ));
                }
                match self.duration_minutes {
                    Some(minutes)
                        if (MIN_TEMPORARY_BOOST_MINUTES..=MAX_TEMPORARY_BOOST_MINUTES)
                            .contains(&minutes) => {}
                    _ => issues.push(ValidationIssue::body(
                        "/duration_minutes",
                        "out_of_range",
                        "Duration must be between 1 and 240 minutes.",
                    )),
                }
                if self.ceiling.is_some() {
                    issues.push(ValidationIssue::body(
                        "/ceiling",
                        "invalid_value",
                        "Ceiling is only valid for Auto mode.",
                    ));
                }
                if self.task_ids.as_ref().is_some_and(|ids| !ids.is_empty()) {
                    issues.push(ValidationIssue::body(
                        "/task_ids",
                        "invalid_value",
                        "Task ids are only valid for TaskSet mode.",
                    ));
                }
            }
            TemporaryAgentBoostMode::Taskset => {
                if self.duration_minutes.is_some() {
                    issues.push(ValidationIssue::body(
                        "/duration_minutes",
                        "invalid_value",
                        "Duration is not valid for TaskSet mode.",
                    ));
                }
                if self.ceiling.is_some() {
                    issues.push(ValidationIssue::body(
                        "/ceiling",
                        "invalid_value",
                        "Ceiling is only valid for Auto mode.",
                    ));
                }
                let has_ids = self.task_ids.as_ref().is_some_and(|ids| !ids.is_empty());
                let snapshot = self.snapshot_claimable_tasks.unwrap_or(false);
                if !has_ids && !snapshot {
                    issues.push(ValidationIssue::body(
                        "/task_ids",
                        "required",
                        "TaskSet mode requires task_ids or snapshot_claimable_tasks=true.",
                    ));
                }
                if let Some(ids) = &self.task_ids {
                    if ids.len() > MAX_TEMPORARY_BOOST_TASK_IDS {
                        issues.push(ValidationIssue::body(
                            "/task_ids",
                            "out_of_range",
                            "Too many task ids in the snapshot.",
                        ));
                    }
                    let mut seen = std::collections::BTreeSet::new();
                    if ids.iter().any(|id| !seen.insert(id.as_uuid())) {
                        issues.push(ValidationIssue::body(
                            "/task_ids",
                            "duplicate",
                            "Task ids must be unique.",
                        ));
                    }
                }
                if self.roles.is_empty() || total == 0 {
                    issues.push(ValidationIssue::body(
                        "/roles",
                        "required",
                        "At least one role allocation is required.",
                    ));
                }
            }
            TemporaryAgentBoostMode::Auto => {
                if self.roles.iter().any(|role| role.agents > 0) {
                    issues.push(ValidationIssue::body(
                        "/roles",
                        "invalid_value",
                        "Auto mode derives roles from claimable demand.",
                    ));
                }
                match self.duration_minutes {
                    Some(minutes)
                        if (MIN_TEMPORARY_BOOST_MINUTES..=MAX_TEMPORARY_BOOST_MINUTES)
                            .contains(&minutes) => {}
                    _ => issues.push(ValidationIssue::body(
                        "/duration_minutes",
                        "out_of_range",
                        "Duration must be between 1 and 240 minutes.",
                    )),
                }
                match self.ceiling {
                    Some(ceiling) if (1..=MAX_TEMPORARY_AGENTS_PER_BOOST).contains(&ceiling) => {}
                    _ => issues.push(ValidationIssue::body(
                        "/ceiling",
                        "out_of_range",
                        "Ceiling must be between 1 and 8.",
                    )),
                }
                if self.task_ids.as_ref().is_some_and(|ids| !ids.is_empty()) {
                    issues.push(ValidationIssue::body(
                        "/task_ids",
                        "invalid_value",
                        "Task ids are only valid for TaskSet mode.",
                    ));
                }
            }
        }
        issues
    }
}

/// Preview of the deterministic capacity plan (never creates agents).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemporaryAgentBoostPreviewView {
    /// Owning team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Requested mode.
    pub mode: TemporaryAgentBoostMode,
    /// Requested externalists.
    pub requested_agents: u32,
    /// Granted externalists after caps.
    pub granted_agents: u32,
    /// Requested minus granted.
    pub capped_agents: u32,
    /// True when any request was capped.
    pub capped: bool,
    /// Worker lane capacity used for the plan.
    pub worker_lane_capacity: u32,
    /// Lanes reserved for review/live work.
    pub reviewer_reserved_lanes: u32,
    /// Remaining worker lanes for permanent + temporary agents.
    pub worker_available_slots: u32,
    /// Fair-share extra allowance when another ready project exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair_share_limit: Option<u32>,
    /// Other ready projects observed.
    pub other_ready_projects: u32,
    /// Remaining project temporary-agent allowance.
    pub project_temporary_remaining: u32,
    /// Active temporary agents in this project.
    pub active_temporary_agents_in_project: u32,
    /// Permanent agents in this project.
    pub permanent_agents_in_project: u32,
    /// Granted role mix in request/demand order.
    pub role_mix: Vec<TemporaryAgentBoostRole>,
    /// Immutable TaskSet snapshot (empty for other modes).
    pub task_ids: Vec<TaskId>,
    /// Proposed duration/auto expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// True when the request can be started.
    pub can_start: bool,
    /// Visible cap explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Validation/configuration error preventing start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One temporary externalist agent row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemporaryAgentView {
    /// Temporary agent id.
    pub id: TemporaryAgentId,
    /// Role key.
    pub role_key: String,
    /// Display name.
    pub name: String,
    /// `active` or `released`.
    pub status: String,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Release timestamp when released.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released_at: Option<Timestamp>,
    /// Current active run assigned to this temporary agent, when busy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_run_id: Option<RunId>,
    /// Task of the current active run, when busy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_task_id: Option<TaskId>,
}

/// Durable temporary boost read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemporaryAgentBoostView {
    /// Boost id.
    pub id: TemporaryAgentBoostId,
    /// Owning project.
    pub project_id: ProjectId,
    /// Owning team when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
    /// Requested mode.
    pub mode: TemporaryAgentBoostMode,
    /// Lifecycle status.
    pub status: TemporaryAgentBoostStatus,
    /// Requested externalists.
    pub requested_agents: u32,
    /// Granted externalists.
    pub granted_agents: u32,
    /// Auto ceiling when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ceiling: Option<u32>,
    /// Granted role mix.
    pub roles: Vec<TemporaryAgentBoostRole>,
    /// Immutable TaskSet snapshot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub task_ids: Vec<TaskId>,
    /// Visible cap explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// Creating account when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<AccountId>,
    /// Start timestamp.
    pub starts_at: Timestamp,
    /// Expiry for duration/auto modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Completion timestamp for TaskSet boosts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<Timestamp>,
    /// Stop timestamp for human-stopped boosts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<Timestamp>,
    /// Last lifecycle change timestamp.
    pub status_changed_at: Timestamp,
    /// Last reaper evaluation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_evaluated_at: Option<Timestamp>,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Temporary agent rows belonging to this boost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<TemporaryAgentView>,
}

/// List response for one project's temporary externalist boosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemporaryAgentBoostListView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Active agents across current active boosts.
    pub active_agents: u32,
    /// Boosts newest first.
    pub boosts: Vec<TemporaryAgentBoostView>,
}

/// Start response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemporaryAgentBoostStartResponse {
    /// Durable created boost.
    pub boost: TemporaryAgentBoostView,
    /// Deterministic capacity preview used for the decision.
    pub preview: TemporaryAgentBoostPreviewView,
}

/// Stop-all response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemporaryAgentBoostStopResponse {
    /// Agents released by this stop.
    pub released_agents: u32,
    /// Current boosts newest first.
    pub boosts: Vec<TemporaryAgentBoostView>,
}
