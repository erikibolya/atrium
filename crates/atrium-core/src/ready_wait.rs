//! Pure deterministic classification of long-waiting Ready work (AT-S04).
//!
//! The supervisor watchdog uses this module to decide whether Ready tasks that have waited longer
//! than an explicit threshold deserve an incident alert or are legitimately waiting. The module is
//! pure: it performs no I/O, reads no clock and never enqueues or mutates work.
//!
//! # Classification rules
//!
//! Task-specific legitimate waits take precedence over global capacity causes so they never raise
//! false alarms:
//!
//! 1. Closed project working hours (schedule closed or loop paused by schedule) → `working_hours`.
//! 2. Explicit project pause, drain or deploy-wide drain → suppressed (no cause, no alert).
//! 3. Open budget wait → `budget`.
//! 4. Open dependency (parent goal/child or referenced dependency task) → `dependencies`.
//! 5. No active worker eligible for the project (fresh, bound token allowlist, active token) →
//!    `worker_unavailable` (actionable alert).
//! 6. Saturated project capacity with review work actually occupying at least one project lane
//!    → `review` (legitimate gate).
//! 7. Saturated worker/project capacity without review-occupied lanes → `capacity` (actionable alert).
//! 8. No blocking cause and available worker capacity → waiting without an alert.
//!
//! Capacity is saturated only when there are no globally free worker slots or the project has
//! reached its effective capacity with actually occupied lanes (a queued command waiting for an
//! idle eligible worker does not occupy worker capacity). Review work only explains a wait while
//! its own lanes actually occupy the saturated project capacity; merely having a task in `review`
//! status never masks global capacity saturation, a worker outage or a free-capacity stall.
//!
//! Only `worker_unavailable` and `capacity` are actionable; the other causes are explained
//! legitimate waits and never open an incident.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Why long-waiting Ready work is not being picked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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
    /// All causes in deterministic priority order (actionable causes first).
    pub const ALL: [Self; 6] = [
        Self::WorkerUnavailable,
        Self::Capacity,
        Self::Review,
        Self::WorkingHours,
        Self::Budget,
        Self::Dependencies,
    ];

    /// Stable `snake_case` wire/DB name.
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

    /// True when this cause should open an operator incident.
    #[must_use]
    pub const fn is_actionable(self) -> bool {
        matches!(self, Self::WorkerUnavailable | Self::Capacity)
    }

    /// Deterministic selection rank (lower wins when multiple causes are observed).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::WorkerUnavailable => 0,
            Self::Capacity => 1,
            Self::Review => 2,
            Self::WorkingHours => 3,
            Self::Budget => 4,
            Self::Dependencies => 5,
        }
    }
}

/// Overall Ready-queue wait disposition at an explicit time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitState {
    /// No Ready task has waited longer than the configured threshold.
    Healthy,
    /// Long-waiting Ready work exists for a legitimate explained reason (no alert).
    Waiting,
    /// Long-waiting Ready work exists for an actionable reason (incident alert).
    Alert,
    /// Long-waiting Ready work is paused or draining (no alert).
    Suppressed,
}

impl ReadyWaitState {
    /// Stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Waiting => "waiting",
            Self::Alert => "alert",
            Self::Suppressed => "suppressed",
        }
    }

    /// True when an incident alert should be open.
    #[must_use]
    pub const fn is_alert(self) -> bool {
        matches!(self, Self::Alert)
    }
}

/// Project loop/scheduling state relevant to the Ready wait check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadyWaitProjectState {
    /// Loop active and eligible for scheduling.
    Active,
    /// Loop explicitly paused.
    Paused,
    /// Loop stopped or its claim deadline has passed.
    Stopped,
    /// Loop draining (no new work).
    Draining,
}

/// One Ready task snapshot consumed by [`evaluate_ready_wait`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyWaitTask {
    /// Task id.
    pub task_id: Uuid,
    /// Time the task entered `ready` (Unix milliseconds; creation time fallback).
    pub ready_since_ms: i64,
    /// True when the task has an open child/dependency task.
    pub has_open_dependency: bool,
    /// True when an open `budget_waits` row exists for the task.
    pub has_open_budget_wait: bool,
}

/// Complete pure input for one Ready wait evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyWaitInput {
    /// Explicit evaluation time (Unix milliseconds).
    pub now_unix_millis: i64,
    /// Threshold in milliseconds before Ready work is considered long-waiting.
    pub threshold_ms: i64,
    /// Persisted project loop state.
    pub project_state: ReadyWaitProjectState,
    /// True when the loop pause is owned by the working-hours schedule.
    pub paused_by_schedule: bool,
    /// True when the project working-hours schedule is open at the evaluation time.
    pub schedule_open: bool,
    /// True when deploy-wide drain is active.
    pub deploy_draining: bool,
    /// Number of fresh active workers.
    pub workers_active: u32,
    /// Total fresh worker capacity slots.
    pub capacity_slots: u32,
    /// Globally free worker capacity slots (saturating).
    pub free_slots: u32,
    /// Global in-flight lanes at evaluation time.
    pub in_flight: u32,
    /// Project in-flight lanes at evaluation time.
    pub project_in_flight: u32,
    /// Effective project capacity including boosts, capped by worker pool capacity.
    pub project_cap: u32,
    /// Runs/tasks awaiting reviewer or human review in the project.
    pub review_pending: u32,
    /// Project capacity lanes actually occupied by review/merge-gate work at evaluation time.
    pub review_occupied_lanes: u32,
    /// Ready tasks in active, non-deleted projects (design studies excluded).
    pub tasks: Vec<ReadyWaitTask>,
}

/// Deterministic result of one Ready wait evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyWaitEvaluation {
    /// Overall disposition.
    pub state: ReadyWaitState,
    /// Primary cause when waiting/alerting.
    pub cause: Option<ReadyWaitCause>,
    /// Total Ready tasks observed (including tasks below threshold).
    pub total_ready_count: u32,
    /// Number of long-waiting Ready tasks observed (all causes).
    pub long_waiting_count: u32,
    /// Number of long-waiting tasks contributing to the primary disposition (all causes when
    /// suppressed, unexplained waits when no cause is classified).
    pub primary_task_count: u32,
    /// Oldest Ready timestamp among the tasks contributing to the primary disposition.
    pub primary_oldest_ready_at_ms: Option<i64>,
    /// Oldest wait duration among the tasks contributing to the primary disposition.
    pub primary_oldest_wait_ms: Option<u64>,
    /// Bounded presentation task ids contributing to the primary cause (sorted, max 50).
    pub task_ids: Vec<Uuid>,
    /// Complete sorted task ids contributing to the primary disposition, used for pickup
    /// attribution without the presentation bound.
    pub pickup_task_ids: Vec<Uuid>,
    /// Oldest Ready timestamp across all Ready tasks, in Unix milliseconds.
    pub oldest_ready_at_ms: Option<i64>,
    /// Oldest wait duration across all Ready tasks, in milliseconds.
    pub oldest_wait_ms: Option<u64>,
    /// Counts of long-waiting tasks per classified cause.
    pub cause_counts: BTreeMap<ReadyWaitCause, u32>,
    /// Bounded summary sentence.
    pub summary: String,
    /// Human-readable explanation of why work is waiting.
    pub explanation: String,
    /// Deterministic recommendation for the operator.
    pub recommendation: String,
}

fn wait_ms(now_ms: i64, ready_since_ms: i64) -> u64 {
    u64::try_from(now_ms.saturating_sub(ready_since_ms).max(0)).unwrap_or(u64::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskClassification {
    Cause(ReadyWaitCause),
    NoCause,
    Suppressed,
}

fn capacity_saturated(input: &ReadyWaitInput) -> bool {
    input.free_slots == 0 || input.project_in_flight >= input.project_cap
}

fn classify_task(input: &ReadyWaitInput, task: &ReadyWaitTask) -> TaskClassification {
    if input.project_state == ReadyWaitProjectState::Paused && input.paused_by_schedule {
        return TaskClassification::Cause(ReadyWaitCause::WorkingHours);
    }
    if input.project_state != ReadyWaitProjectState::Active || input.deploy_draining {
        return TaskClassification::Suppressed;
    }
    if !input.schedule_open {
        return TaskClassification::Cause(ReadyWaitCause::WorkingHours);
    }
    if task.has_open_budget_wait {
        return TaskClassification::Cause(ReadyWaitCause::Budget);
    }
    if task.has_open_dependency {
        return TaskClassification::Cause(ReadyWaitCause::Dependencies);
    }
    if input.workers_active == 0 {
        return TaskClassification::Cause(ReadyWaitCause::WorkerUnavailable);
    }
    if capacity_saturated(input) {
        // Review only explains a wait when review work itself occupies at least one lane of a
        // saturated project capacity. Pending review that occupies no lane (or a globally full
        // worker pool while this project is below its cap) does not make the wait legitimate.
        if input.project_cap > 0
            && input.project_in_flight >= input.project_cap
            && input.review_occupied_lanes > 0
        {
            return TaskClassification::Cause(ReadyWaitCause::Review);
        }
        return TaskClassification::Cause(ReadyWaitCause::Capacity);
    }
    // Workers are available with a free global/project lane, so neither capacity nor review
    // explains the wait. Do not raise a false capacity alert; report an unexplained wait.
    TaskClassification::NoCause
}

fn threshold_label(threshold_ms: i64) -> String {
    let threshold_ms = threshold_ms.max(0);
    if threshold_ms >= 60_000 {
        format!("{} min", threshold_ms / 60_000)
    } else if threshold_ms >= 1_000 {
        format!("{} s", threshold_ms / 1_000)
    } else {
        format!("{threshold_ms} ms")
    }
}

fn strings_for(
    state: ReadyWaitState,
    cause: Option<ReadyWaitCause>,
    count: u32,
    input: &ReadyWaitInput,
) -> (String, String, String) {
    let label = threshold_label(input.threshold_ms);
    let n = count.max(1);
    match (state, cause) {
        (ReadyWaitState::Healthy, _) => (
            "Ready queue is healthy.".to_owned(),
            format!(
                "No Ready task has waited longer than the {label} threshold. Backlog work and legitimate waits are not counted."
            ),
            "No action needed.".to_owned(),
        ),
        (ReadyWaitState::Suppressed, _) if input.project_state == ReadyWaitProjectState::Stopped => (
            "The project loop has stopped.".to_owned(),
            "Queued tasks are being held. A worker cannot claim them while the loop is stopped or its deadline has passed.".to_owned(),
            "Check the stop reason and the intended scope before resuming the project.".to_owned(),
        ),
        (ReadyWaitState::Suppressed, _) => (
            "Ready work is paused or draining.".to_owned(),
            format!(
                "{n} Ready task(s) have waited over {label}, but the project loop is paused, draining or a deploy drain is active. No alert was raised."
            ),
            "Resume the project loop or finish the drain when new work should start.".to_owned(),
        ),
        (ReadyWaitState::Alert, Some(ReadyWaitCause::WorkerUnavailable)) => (
            format!(
                "{n} Ready task(s) waited over {label} with no active worker."
            ),
            "The supervisor found long-waiting Ready work, but no worker is eligible for this project (none registered, offline, revoked, stale heartbeat, or its bound agent token is revoked, expired or not allowlisted for this project). This check did not enqueue or modify any work.".to_owned(),
            "Start or reconnect a worker and verify its heartbeat, status and project allowlist.".to_owned(),
        ),
        (ReadyWaitState::Alert, Some(ReadyWaitCause::Capacity)) => (
            format!(
                "{n} Ready task(s) waited over {label} because capacity is saturated."
            ),
            format!(
                "Active workers are at capacity (active workers: {}, capacity slots: {}, in flight: {}, free slots: {}, project in flight: {}/{}) so long-waiting Ready work cannot be claimed. This check did not enqueue or modify any work.",
                input.workers_active,
                input.capacity_slots,
                input.in_flight,
                input.free_slots,
                input.project_in_flight,
                input.project_cap,
            ),
            "Wait for active runs to finish, add worker capacity, or grant a temporary project boost.".to_owned(),
        ),
        (ReadyWaitState::Waiting, Some(ReadyWaitCause::Dependencies)) => (
            format!("{n} Ready task(s) are waiting on open dependencies."),
            "Long-waiting Ready work has an open child or referenced dependency task. No alert was raised because dependency waiting is legitimate.".to_owned(),
            "Complete the prerequisite or update the dependency. A cancelled prerequisite still blocks a direct dependency.".to_owned(),
        ),
        (ReadyWaitState::Waiting, Some(ReadyWaitCause::WorkingHours)) => (
            format!("{n} Ready task(s) are waiting for project working hours."),
            "Long-waiting Ready work is outside the project working-hours window or the loop is paused by the schedule. No alert was raised because this wait is legitimate.".to_owned(),
            "Wait for the next working-hours window, set a manual override, or adjust the project schedule.".to_owned(),
        ),
        (ReadyWaitState::Waiting, Some(ReadyWaitCause::Review)) => (
            format!("{n} Ready task(s) are waiting while review occupies capacity."),
            format!(
                "Long-waiting Ready work is not being picked up while {review_lanes} review lane(s) occupy the project capacity limit ({project_lanes}/{project_cap} lanes used). No alert was raised because review is a legitimate gate.",
                review_lanes = input.review_occupied_lanes,
                project_lanes = input.project_in_flight,
                project_cap = input.project_cap,
            ),
            "Review pending runs/tasks or adjust the project review policy when human review is no longer needed.".to_owned(),
        ),
        (ReadyWaitState::Waiting, Some(ReadyWaitCause::Budget)) => (
            format!("{n} Ready task(s) are waiting on a budget limit."),
            "Long-waiting Ready work has an open budget wait. No alert was raised because budget waiting is a legitimate gate.".to_owned(),
            "Raise or reset the budget limit, wait for the UTC daily rollover, or grant a temporary boost.".to_owned(),
        ),
        (ReadyWaitState::Waiting, None) => (
            format!("{n} Ready task(s) are waiting."),
            format!(
                "Long-waiting Ready work has no blocking dependency, budget wait, closed schedule, worker outage, pending review gate or capacity saturation (active workers: {}, free slots: {}, project in flight: {}/{}), so no alert was raised. This check did not enqueue or modify any work.",
                input.workers_active,
                input.free_slots,
                input.project_in_flight,
                input.project_cap,
            ),
            "Inspect the project loop, planner plan and worker polling in the Hub.".to_owned(),
        ),
        (ReadyWaitState::Alert, None) => (
            format!("{n} Ready task(s) waited over {label}."),
            "Long-waiting Ready work has an actionable cause. This check did not enqueue or modify any work.".to_owned(),
            "Inspect worker health and capacity in the Hub.".to_owned(),
        ),
        _ => (
            format!("{n} Ready task(s) are waiting."),
            "Long-waiting Ready work is waiting for an explained or actionable cause.".to_owned(),
            "Inspect the Ready-queue explanation in the Hub.".to_owned(),
        ),
    }
}

/// Evaluates the deterministic Ready wait classification for one project at an explicit time.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn evaluate_ready_wait(input: &ReadyWaitInput) -> ReadyWaitEvaluation {
    let total_ready_count = u32::try_from(input.tasks.len()).unwrap_or(u32::MAX);
    let oldest_ready_at_ms = input.tasks.iter().map(|task| task.ready_since_ms).min();
    let oldest_wait_ms = oldest_ready_at_ms.map(|ready| wait_ms(input.now_unix_millis, ready));
    let threshold = input.threshold_ms.max(0);

    let mut long_tasks: Vec<(&ReadyWaitTask, TaskClassification)> = input
        .tasks
        .iter()
        .filter(|task| {
            wait_ms(input.now_unix_millis, task.ready_since_ms)
                >= u64::try_from(threshold).unwrap_or(u64::MAX)
        })
        .map(|task| (task, classify_task(input, task)))
        .collect();
    long_tasks.sort_by(|(left, left_class), (right, right_class)| {
        let rank = |class: TaskClassification| match class {
            TaskClassification::Cause(cause) => cause.rank(),
            TaskClassification::NoCause => u8::MAX - 1,
            TaskClassification::Suppressed => u8::MAX,
        };
        rank(*left_class)
            .cmp(&rank(*right_class))
            .then_with(|| left.ready_since_ms.cmp(&right.ready_since_ms))
            .then_with(|| left.task_id.cmp(&right.task_id))
    });
    if long_tasks.is_empty() {
        let (summary, explanation, recommendation) =
            strings_for(ReadyWaitState::Healthy, None, 0, input);
        return ReadyWaitEvaluation {
            state: ReadyWaitState::Healthy,
            cause: None,
            total_ready_count,
            long_waiting_count: 0,
            primary_task_count: 0,
            primary_oldest_ready_at_ms: None,
            primary_oldest_wait_ms: None,
            task_ids: Vec::new(),
            pickup_task_ids: Vec::new(),
            oldest_ready_at_ms,
            oldest_wait_ms,
            cause_counts: BTreeMap::new(),
            summary,
            explanation,
            recommendation,
        };
    }

    let long_waiting_count = u32::try_from(long_tasks.len()).unwrap_or(u32::MAX);
    let mut cause_counts: BTreeMap<ReadyWaitCause, u32> = BTreeMap::new();
    let mut has_unexplained = false;
    for (_, classification) in &long_tasks {
        match classification {
            TaskClassification::Cause(cause) => {
                let counter = cause_counts.entry(*cause).or_insert(0);
                *counter = counter.saturating_add(1);
            }
            TaskClassification::NoCause => has_unexplained = true,
            TaskClassification::Suppressed => {}
        }
    }
    let primary = cause_counts
        .keys()
        .copied()
        .min_by_key(|cause| cause.rank());
    let state = match primary {
        Some(cause) if cause.is_actionable() => ReadyWaitState::Alert,
        Some(_) => ReadyWaitState::Waiting,
        None if has_unexplained => ReadyWaitState::Waiting,
        None => ReadyWaitState::Suppressed,
    };
    let contributing: Vec<&ReadyWaitTask> = long_tasks
        .iter()
        .filter(|(_, classification)| match primary {
            Some(primary) => *classification == TaskClassification::Cause(primary),
            None if has_unexplained => *classification == TaskClassification::NoCause,
            None => true,
        })
        .map(|(task, _)| *task)
        .collect();
    let primary_task_count = u32::try_from(contributing.len()).unwrap_or(u32::MAX);
    let primary_oldest_ready_at_ms = contributing.iter().map(|task| task.ready_since_ms).min();
    let primary_oldest_wait_ms =
        primary_oldest_ready_at_ms.map(|ready| wait_ms(input.now_unix_millis, ready));
    let mut pickup_task_ids: Vec<Uuid> = contributing.iter().map(|task| task.task_id).collect();
    pickup_task_ids.sort_unstable();
    let mut task_ids = pickup_task_ids.clone();
    task_ids.truncate(50);
    let (summary, explanation, recommendation) =
        strings_for(state, primary, primary_task_count, input);
    ReadyWaitEvaluation {
        state,
        cause: primary,
        total_ready_count,
        long_waiting_count,
        primary_task_count,
        primary_oldest_ready_at_ms,
        primary_oldest_wait_ms,
        task_ids,
        pickup_task_ids,
        oldest_ready_at_ms,
        oldest_wait_ms,
        cause_counts,
        summary,
        explanation,
        recommendation,
    }
}
