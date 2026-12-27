//! Persisted and service-level supervisor plan/drain models.

use time::OffsetDateTime;
use uuid::Uuid;

/// Durable queue-empty state of the supervisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SupervisorQueueState {
    /// No Ready tasks and no active commands/runs; the runner polls at the fallback interval.
    Stopped,
    /// Ready tasks or active commands exist; the supervisor ticks at the configured interval.
    Running,
}

impl SupervisorQueueState {
    /// Returns the persisted `snake_case` value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Running => "running",
        }
    }

    /// Parses a persisted value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "stopped" => Some(Self::Stopped),
            "running" => Some(Self::Running),
            _ => None,
        }
    }
}

/// Deterministic outcome recorded for one Ready task in a plan snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlanDecision {
    /// Task has (or was given) a queued `run_task` command in plan order.
    Scheduled,
    /// Budget gate returned `wait`; the task stays Ready without a queued command.
    BudgetWait,
    /// Budget gate returned `block`; the task is blocked for attention.
    BudgetBlocked,
    /// Task is eligible but no worker capacity/share is available this tick.
    NoCapacity,
    /// Owning project loop is paused.
    ProjectPaused,
    /// Owning project loop is draining.
    ProjectDraining,
    /// Owning project loop is stopped by a human or a safety gate.
    ProjectStopped,
    /// Deploy-wide drain is active; no new work is scheduled or claimed.
    DeployDraining,
}

impl PlanDecision {
    /// Returns the persisted `snake_case` value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::BudgetWait => "budget_wait",
            Self::BudgetBlocked => "budget_blocked",
            Self::NoCapacity => "no_capacity",
            Self::ProjectPaused => "project_paused",
            Self::ProjectDraining => "project_draining",
            Self::ProjectStopped => "project_stopped",
            Self::DeployDraining => "deploy_draining",
        }
    }

    /// Parses a persisted decision value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "scheduled" => Some(Self::Scheduled),
            "budget_wait" => Some(Self::BudgetWait),
            "budget_blocked" => Some(Self::BudgetBlocked),
            "no_capacity" => Some(Self::NoCapacity),
            "project_paused" => Some(Self::ProjectPaused),
            "project_draining" => Some(Self::ProjectDraining),
            "project_stopped" => Some(Self::ProjectStopped),
            "deploy_draining" => Some(Self::DeployDraining),
            _ => None,
        }
    }
}

/// One ordered plan entry persisted in the immutable plan snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanEntry {
    /// Zero-based position in the plan's deterministic task order.
    pub position: u32,
    /// Owning project.
    pub project_id: Uuid,
    /// Ready task considered.
    pub task_id: Uuid,
    /// Queued `run_task` command when the entry is scheduled.
    pub command_id: Option<Uuid>,
    /// Decision for this task.
    pub decision: PlanDecision,
    /// Bounded stable reason detail (e.g. `new_enqueue`, `existing_command`, `budget_wait:daily`).
    pub reason: String,
    /// Deterministic fair-share score (`project_slots - project_active` at tick start).
    pub score: i64,
    /// Task priority snapshot.
    pub priority: i32,
    /// Task kind snapshot (`snake_case`).
    pub task_kind: String,
    /// Project loop state snapshot (`active|paused|draining`).
    pub project_loop_state: String,
    /// Project fair-share slots at tick start.
    pub project_slots: u32,
    /// Project in-flight count at tick start.
    pub project_active: u32,
    /// Effective project capacity after active boosts and global cap.
    pub project_cap: u32,
    /// Boost slots granted to the project after global cap.
    pub boost_slots: u32,
    /// Active boost slot sum before global cap.
    pub boost_active_slots: u32,
    /// Number of active boosts contributing slots.
    pub boost_active_count: u32,
    /// Rotation offset before the tick.
    pub rotation_before: i32,
    /// Rotation offset after the tick.
    pub rotation_after: i32,
}

/// Immutable published plan snapshot loaded from PostgreSQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSnapshot {
    /// Plan UUID (server-generated `UUIDv7`).
    pub id: Uuid,
    /// Monotonic publication sequence (1-based).
    pub sequence: i64,
    /// Plan version (equal to sequence in v1).
    pub version: i64,
    /// Explicit decision time supplied to the tick.
    pub now: OffsetDateTime,
    /// Time the snapshot was published.
    pub published_at: OffsetDateTime,
    /// Rotation offset before computation.
    pub rotation_before: i32,
    /// Rotation offset after computation (persisted for the next tick).
    pub rotation_after: i32,
    /// Worker pool capacity at decision time.
    pub capacity: u32,
    /// Total active commands/runs at decision time.
    pub in_flight: u32,
    /// Queue-empty state after the tick.
    pub queue_state: SupervisorQueueState,
    /// True when the plan was computed while deploy-wide drain was active.
    pub deploy_draining: bool,
    /// Ordered entries.
    pub entries: Vec<PlanEntry>,
    /// SHA-256 fingerprint used for idempotent re-publication suppression.
    pub fingerprint: String,
}

impl PlanSnapshot {
    /// Number of entries scheduled with an active queued `run_task` command.
    #[must_use]
    pub fn scheduled_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.decision == PlanDecision::Scheduled)
            .count()
    }
}

/// Lightweight plan row summary (without entries).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSummary {
    /// Plan UUID.
    pub id: Uuid,
    /// Publication sequence.
    pub sequence: i64,
    /// Plan version.
    pub version: i64,
    /// Explicit decision time.
    pub now: OffsetDateTime,
    /// Publication timestamp.
    pub published_at: OffsetDateTime,
    /// Rotation before the tick.
    pub rotation_before: i32,
    /// Rotation after the tick.
    pub rotation_after: i32,
    /// Worker capacity.
    pub capacity: u32,
    /// Active command/run count.
    pub in_flight: u32,
    /// Queue state.
    pub queue_state: SupervisorQueueState,
    /// Deploy drain flag.
    pub deploy_draining: bool,
    /// Number of entries.
    pub entry_count: u32,
    /// Number of scheduled entries.
    pub scheduled_count: u32,
    /// Fingerprint.
    pub fingerprint: String,
}

/// Durable supervisor singleton snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisorStateSnapshot {
    /// Persisted rotation offset.
    pub rotation_offset: i32,
    /// Last published plan sequence (0 when none).
    pub plan_sequence: i64,
    /// Queue-empty state.
    pub queue_state: SupervisorQueueState,
    /// Deploy drain active flag.
    pub deploy_draining: bool,
    /// Deploy drain revision.
    pub deploy_drain_revision: u64,
    /// Last tick timestamp.
    pub last_tick_at: Option<OffsetDateTime>,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

/// Deploy-wide drain status/report computed at an explicit `now`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployDrainStatus {
    /// True while deploy-wide drain is active (new claims/enqueues stopped).
    pub active: bool,
    /// True once leases and in-flight automatic delivery transactions have drained.
    pub drained: bool,
    /// True when the bounded timeout elapsed before active leases drained.
    pub timed_out: bool,
    /// Deploy drain revision (increments on start/resume transitions).
    pub revision: u64,
    /// Drain start time, when active/last active.
    pub started_at: Option<OffsetDateTime>,
    /// Time the drain completed.
    pub drained_at: Option<OffsetDateTime>,
    /// Time the bounded timeout elapsed.
    pub timed_out_at: Option<OffsetDateTime>,
    /// Time the drain was resumed.
    pub resumed_at: Option<OffsetDateTime>,
    /// Configured timeout in milliseconds.
    pub timeout_ms: Option<u32>,
    /// Redacted/bounded reason.
    pub reason: Option<String>,
    /// Active leases preventing drain completion.
    pub active_leases: u64,
    /// Distinct projects with active leases.
    pub active_projects: u64,
    /// Number of active (eligible) workers currently reporting capacity.
    pub active_workers: u64,
}

/// Result of one deterministic supervisor tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickOutcome {
    /// True when this tick inserted a new immutable plan snapshot.
    pub published: bool,
    /// Published plan for this tick (new snapshot or latest unchanged snapshot).
    pub plan: Option<PlanSnapshot>,
    /// Newly enqueued `run_task` commands in this tick.
    pub enqueued_command_ids: Vec<Uuid>,
    /// Number of queued commands cancelled for budget waits in this tick.
    pub cancelled_commands: usize,
    /// Budget wait rows opened/cleared or task-cap blocks applied in this tick.
    pub budget_transitions: usize,
    /// Rotation offset after the tick.
    pub rotation_offset: i32,
    /// Queue-empty state after the tick.
    pub queue_state: SupervisorQueueState,
    /// Project drain transitions completed in this tick.
    pub drained_projects: Vec<Uuid>,
    /// Deploy drain status after tick evaluation.
    pub deploy_drain: DeployDrainStatus,
}

/// One project drain completion transition emitted by the supervisor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDrainCompletion {
    /// Project whose draining loop reached zero active leases.
    pub project_id: Uuid,
    /// Persisted loop revision at completion.
    pub revision: u64,
    /// Explicit completion time.
    pub drained_at: OffsetDateTime,
}
