//! Pure temporary externalist boost rules (P9-11).
//!
//! A temporary boost is additive capacity: it never edits the permanent roster, never removes an
//! existing agent and never exceeds the worker's reported `OpenCode` lane capacity. This module is
//! deterministic and I/O-free; callers pass explicit counts, budget ceilings and the current time.

use uuid::Uuid;

/// Hard per-boost requested externalist ceiling.
pub const MAX_AGENTS_PER_BOOST: u32 = 8;
/// Hard active temporary externalist ceiling per project.
pub const MAX_TEMPORARY_AGENTS_PER_PROJECT: u32 = 8;
/// Conservative lane capacity used when no worker reported its capacity.
pub const DEFAULT_WORKER_LANE_CAPACITY: u32 = 8;
/// Lanes always reserved for reviewer/QA work so a boost cannot starve review.
pub const REVIEWER_RESERVED_LANES: u32 = 1;
/// Minimum duration boost in minutes.
pub const MIN_DURATION_MINUTES: u32 = 1;
/// Maximum duration/auto boost ceiling in minutes.
pub const MAX_DURATION_MINUTES: u32 = 240;
/// Default duration choice in minutes.
pub const DEFAULT_DURATION_MINUTES: u32 = 30;

/// How a temporary boost decides when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemporaryBoostMode {
    /// Ends at a chosen instant.
    Duration,
    /// Ends when every task in its immutable snapshot is terminal, or on human stop.
    TaskSet,
    /// Ends at a chosen ceiling instant; auto staffing adds externalists only for roles with
    /// waiting work and no available agent.
    Auto,
}

impl TemporaryBoostMode {
    /// Stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Duration => "duration",
            Self::TaskSet => "taskset",
            Self::Auto => "auto",
        }
    }

    /// Parses a persisted/wire mode name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "duration" | "time" => Some(Self::Duration),
            "taskset" | "task-set" | "tasks" => Some(Self::TaskSet),
            "auto" | "elastic" => Some(Self::Auto),
            _ => None,
        }
    }
}

/// Lifecycle of a temporary externalist boost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemporaryBoostStatus {
    /// The boost is contributing temporary agents and may claim work.
    Active,
    /// Its duration boundary elapsed.
    Expired,
    /// Every task in its immutable snapshot became terminal.
    Completed,
    /// A human stopped it.
    Stopped,
}

impl TemporaryBoostStatus {
    /// Stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Expired => "expired",
            Self::Completed => "completed",
            Self::Stopped => "stopped",
        }
    }

    /// True while the boost can contribute temporary agents.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}

/// One role's allocation in a temporary boost.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct TemporaryBoostRoleAllocation {
    /// Project role key.
    pub role_key: String,
    /// Requested or granted temporary agents.
    pub agents: u32,
}

/// Inputs for one deterministic capacity decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemporaryBoostPlanInput {
    /// Externalists requested by the human.
    pub requested_agents: u32,
    /// Hard per-boost ceiling.
    pub max_agents_per_boost: u32,
    /// Hard active temporary ceiling per project.
    pub max_temporary_agents_per_project: u32,
    /// Active temporary agents already in this project.
    pub active_temporary_agents_in_project: u32,
    /// Permanent roster agents in this project.
    pub permanent_agents_in_project: u32,
    /// Permanent roster agents across all active projects.
    pub total_permanent_agents: u32,
    /// Active temporary agents across all projects.
    pub active_temporary_agents_global: u32,
    /// Worker `OpenCode` lane capacity (run + review + live sessions).
    pub worker_lane_capacity: u32,
    /// Lanes reserved for review/QA.
    pub reviewer_reserved_lanes: u32,
    /// Other active projects with claimable work (triggers fair-share cap).
    pub other_ready_projects: u32,
}

/// Transparent deterministic capacity decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemporaryBoostPlan {
    /// Requested externalists.
    pub requested_agents: u32,
    /// Granted externalists after all caps.
    pub granted_agents: u32,
    /// Hard per-boost ceiling.
    pub max_agents_per_boost: u32,
    /// Remaining project temporary allowance before this boost.
    pub project_temporary_remaining: u32,
    /// Permanent agents across active projects.
    pub total_permanent_agents: u32,
    /// Active temporary agents across all projects.
    pub active_temporary_agents_global: u32,
    /// Active temporary agents in this project.
    pub active_temporary_agents_in_project: u32,
    /// Permanent agents in this project.
    pub permanent_agents_in_project: u32,
    /// Worker `OpenCode` lane capacity.
    pub worker_lane_capacity: u32,
    /// Reserved review/QA lanes.
    pub reviewer_reserved_lanes: u32,
    /// Remaining worker lanes after permanent and active temporary agents.
    pub worker_available_slots: u32,
    /// Fair-share extra-agent limit when other ready projects exist.
    pub fair_share_limit: Option<u32>,
    /// Other ready projects observed.
    pub other_ready_projects: u32,
    /// Human-readable explanation when capped below requested.
    pub warning: Option<String>,
}

impl TemporaryBoostPlan {
    /// Number of agents requested but not granted.
    #[must_use]
    pub const fn capped_agents(&self) -> u32 {
        self.requested_agents.saturating_sub(self.granted_agents)
    }

    /// True when the plan granted fewer agents than requested.
    #[must_use]
    pub const fn capped(&self) -> bool {
        self.capped_agents() > 0
    }
}

/// Computes the bounded temporary-boost plan without creating anything.
#[must_use]
pub fn plan_temporary_boost(input: &TemporaryBoostPlanInput) -> TemporaryBoostPlan {
    let requested = input.requested_agents;
    let lane_capacity = input.worker_lane_capacity;
    let reviewer_reserved = input.reviewer_reserved_lanes.min(lane_capacity);
    let work_lanes = lane_capacity.saturating_sub(reviewer_reserved);
    let total_permanent = input.total_permanent_agents;
    let active_global = input.active_temporary_agents_global;
    let worker_available = work_lanes
        .saturating_sub(total_permanent)
        .saturating_sub(active_global);
    let project_limit = input.max_temporary_agents_per_project.max(1);
    let project_remaining = project_limit.saturating_sub(input.active_temporary_agents_in_project);
    let per_boost_limit = input.max_agents_per_boost.max(1);
    let other_ready = input.other_ready_projects;

    let fair_share_limit = if other_ready > 0 {
        let share_count = other_ready.saturating_add(1);
        let lanes_per_project = work_lanes / share_count;
        Some(
            lanes_per_project
                .saturating_sub(input.permanent_agents_in_project)
                .saturating_sub(input.active_temporary_agents_in_project),
        )
    } else {
        None
    };

    let mut limit = per_boost_limit.min(project_remaining).min(worker_available);
    if let Some(fair) = fair_share_limit {
        limit = limit.min(fair);
    }
    let granted = requested.min(limit);

    let warning = if granted < requested {
        let mut reasons: Vec<String> = Vec::new();
        if worker_available < requested {
            reasons.push(format!(
                "the worker has {lane_capacity} `OpenCode` lane(s), {reviewer_reserved} reserved for review/live and {} already used by the permanent roster and active boosts, leaving {worker_available}",
                total_permanent.saturating_add(active_global)
            ));
        }
        if let Some(fair) = fair_share_limit.filter(|fair| *fair < requested) {
            reasons.push(format!(
                "the fair share for this project beside {other_ready} other ready project(s) is {fair} extra agent(s)"
            ));
        }
        if project_remaining < requested {
            reasons.push(format!(
                "this project may hold at most {project_limit} temporary agent(s) at once"
            ));
        }
        if per_boost_limit < requested {
            reasons.push(format!(
                "one boost may request at most {per_boost_limit} externalist(s)"
            ));
        }
        Some(format!(
            "Capped at {granted} of {requested} externalist(s): {}. No additional OpenCode session is opened.",
            reasons.join("; ")
        ))
    } else {
        None
    };

    TemporaryBoostPlan {
        requested_agents: requested,
        granted_agents: granted,
        max_agents_per_boost: per_boost_limit,
        project_temporary_remaining: project_remaining,
        total_permanent_agents: total_permanent,
        active_temporary_agents_global: active_global,
        active_temporary_agents_in_project: input.active_temporary_agents_in_project,
        permanent_agents_in_project: input.permanent_agents_in_project,
        worker_lane_capacity: lane_capacity,
        reviewer_reserved_lanes: reviewer_reserved,
        worker_available_slots: worker_available,
        fair_share_limit,
        other_ready_projects: other_ready,
        warning,
    }
}

/// Distributes a granted total across requested roles in request order.
#[must_use]
pub fn distribute_roles(
    requested: &[TemporaryBoostRoleAllocation],
    granted: u32,
) -> Vec<TemporaryBoostRoleAllocation> {
    let mut remaining = granted;
    let mut result = Vec::new();
    for allocation in requested {
        if remaining == 0 {
            break;
        }
        let take = allocation.agents.min(remaining);
        if take == 0 {
            continue;
        }
        result.push(TemporaryBoostRoleAllocation {
            role_key: allocation.role_key.clone(),
            agents: take,
        });
        remaining -= take;
    }
    result
}

/// Distributes an auto grant round-robin across roles with waiting demand in demand order.
#[must_use]
pub fn distribute_demand(
    demand: &[TemporaryBoostRoleAllocation],
    granted: u32,
) -> Vec<TemporaryBoostRoleAllocation> {
    let mut remaining = granted;
    let mut result: Vec<TemporaryBoostRoleAllocation> = demand
        .iter()
        .map(|allocation| TemporaryBoostRoleAllocation {
            role_key: allocation.role_key.clone(),
            agents: 0,
        })
        .collect();
    let caps: Vec<u32> = demand.iter().map(|allocation| allocation.agents).collect();
    let mut progress = true;
    while remaining > 0 && progress {
        progress = false;
        for (index, allocation) in result.iter_mut().enumerate() {
            if remaining == 0 {
                break;
            }
            if allocation.agents >= caps[index] {
                continue;
            }
            allocation.agents += 1;
            remaining -= 1;
            progress = true;
        }
    }
    result
        .into_iter()
        .filter(|allocation| allocation.agents > 0)
        .collect()
}

/// True when a boost is active and inside its optional duration boundary at `now_ms`.
#[must_use]
pub fn temporary_boost_is_live(
    status: TemporaryBoostStatus,
    expires_at_ms: Option<i64>,
    now_ms: i64,
) -> bool {
    status.is_active() && expires_at_ms.is_none_or(|expires| expires > now_ms)
}

/// True when the boost mode covers the task; `TaskSet` only covers its immutable snapshot.
#[must_use]
pub fn temporary_boost_covers_task(
    mode: TemporaryBoostMode,
    task_set: &[Uuid],
    task_id: Option<Uuid>,
) -> bool {
    match mode {
        TemporaryBoostMode::Duration | TemporaryBoostMode::Auto => true,
        TemporaryBoostMode::TaskSet => task_id.is_some_and(|id| task_set.contains(&id)),
    }
}

/// True when a temporary agent is live and its boost covers the candidate task at `now_ms`.
#[must_use]
pub fn temporary_agent_is_eligible(
    temporary_until_ms: Option<i64>,
    boost_is_live: bool,
    mode: TemporaryBoostMode,
    task_set: &[Uuid],
    task_id: Option<Uuid>,
    now_ms: i64,
) -> bool {
    temporary_until_ms.is_none_or(|until| until > now_ms)
        && boost_is_live
        && temporary_boost_covers_task(mode, task_set, task_id)
}
