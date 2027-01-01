//! Public records, command/loop enums and request/response models for the P2-01 queue service.
//!
//! Persisted task/run states use the `atrium-core` enums directly (`TaskStatus`, `TaskKind`,
//! `RunStatus`, `FailureClass`, `FailureReason`), so every transition and failure classification
//! flows through the shared core rules instead of duplicating string tables.

use std::fmt;

use atrium_contracts::validation::JsonSize;
use atrium_core::redaction::{RedactionConfig, bound_text};
use atrium_core::{AttemptBudget, FailureClass, FailureReason, RunStatus, TaskKind, TaskStatus};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::audit::AuditActor;
use crate::queue::error::QueueError;

/// Maximum byte size of a serialized redacted command/event payload (64 KiB).
pub const MAX_PAYLOAD_BYTES: usize = 65_536;
/// Maximum byte size of a stored command result object (256 KiB).
pub const MAX_RESULT_BYTES: usize = 262_144;
/// Maximum Unicode scalar length of stored redacted verify output.
pub const MAX_VERIFY_OUTPUT_CHARS: usize = 16_384;
/// Maximum number of events accepted in one worker event batch.
pub const MAX_EVENT_BATCH_SIZE: usize = 200;
/// Maximum number of events returned by one fetch/replay query.
pub const MAX_EVENT_FETCH_LIMIT: u32 = 1_000;
/// Default number of events returned by one fetch/replay query.
pub const DEFAULT_EVENT_FETCH_LIMIT: u32 = 200;

/// Maximum task title characters (aligned with `atrium-contracts::tasks`).
pub const MAX_TASK_TITLE_CHARS: usize = 200;
/// Maximum task description/acceptance/retry text characters.
pub const MAX_TASK_TEXT_CHARS: usize = 16_000;
/// Maximum free-form reason characters for cancel/attention reasons.
pub const MAX_REASON_CHARS: usize = 1_000;

/// Command kinds persisted in `worker_commands.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    /// Execute the task attempt (agent + verify + reviewer evidence).
    RunTask,
    /// Merge an approved run into the project default branch (`dev`, never `main`).
    MergeRun,
}

impl CommandKind {
    /// All supported command kinds.
    pub const ALL: &'static [Self] = &[Self::RunTask, Self::MergeRun];

    /// Returns the stable lowercase wire/DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RunTask => "run_task",
            Self::MergeRun => "merge_run",
        }
    }

    /// Parses a persisted/wire command kind.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "run_task" => Some(Self::RunTask),
            "merge_run" => Some(Self::MergeRun),
            _ => None,
        }
    }
}

impl fmt::Display for CommandKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Lifecycle statuses persisted in `worker_commands.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    /// Waiting to be claimed by a worker.
    Queued,
    /// Claimed by a worker (reserved for protocol transitions; the claim service stores `running`).
    Claimed,
    /// Leased and executing on a worker.
    Running,
    /// Finished successfully.
    Completed,
    /// Finished with failure (worker failure or infrastructure lease loss).
    Failed,
    /// Cancelled by a human/system action.
    Cancelled,
}

impl CommandStatus {
    /// Returns the stable lowercase DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Claimed => "claimed",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parses a persisted status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "claimed" => Some(Self::Claimed),
            "running" => Some(Self::Running),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// True while the command holds (or can hold) an active worker lease.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Claimed | Self::Running)
    }

    /// True when the command is terminal and no longer claimable.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// Terminal outcome submitted by a worker result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandCompletionStatus {
    /// Command succeeded.
    Succeeded,
    /// Command failed (task-attributable or infrastructure classification is carried in `error`).
    Failed,
    /// Command was cancelled.
    Cancelled,
}

impl CommandCompletionStatus {
    /// Returns the stable lowercase name stored in results.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Returns the corresponding command row status.
    #[must_use]
    pub const fn command_status(self) -> CommandStatus {
        match self {
            Self::Succeeded => CommandStatus::Completed,
            Self::Failed => CommandStatus::Failed,
            Self::Cancelled => CommandStatus::Cancelled,
        }
    }

    /// Parses a stored completion status string.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// Minimal project loop claim-gating state (`active`, `paused`, `draining`, `stopped`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectLoopState {
    /// Workers may claim queued commands for the project.
    Active,
    /// Claim eligibility is paused; existing leases are untouched.
    Paused,
    /// Claim eligibility is draining; existing leases finish.
    Draining,
    /// Claim eligibility is stopped; existing leases finish and a human/restart is required.
    Stopped,
}

impl ProjectLoopState {
    /// Returns the stable DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Draining => "draining",
            Self::Stopped => "stopped",
        }
    }

    /// Parses a persisted loop state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "paused" => Some(Self::Paused),
            "draining" => Some(Self::Draining),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }
}

/// Typed loop stop reason persisted alongside `project_loops.stop_reason`.
pub use atrium_contracts::ops::ProjectLoopStopReason;

/// Source of a recorded review decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecisionSource {
    /// Reviewer agent verdict stored as evidence/policy input.
    ReviewerAgent,
    /// Explicit human decision.
    Human,
    /// Server/system policy decision.
    System,
}

impl ReviewDecisionSource {
    /// Returns the stable DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReviewerAgent => "reviewer_agent",
            Self::Human => "human",
            Self::System => "system",
        }
    }

    /// Parses a persisted source value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "reviewer_agent" => Some(Self::ReviewerAgent),
            "human" => Some(Self::Human),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Verdict recorded on a review decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecisionVerdict {
    /// Approve the run.
    Approve,
    /// Reject the run and apply the feedback gate.
    Reject,
    /// Request changes with feedback; treated as rejection feedback.
    RequestChanges,
}

impl ReviewDecisionVerdict {
    /// Returns the stable DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::RequestChanges => "request_changes",
        }
    }

    /// Parses a persisted verdict value.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "approve" => Some(Self::Approve),
            "reject" => Some(Self::Reject),
            "request_changes" => Some(Self::RequestChanges),
            _ => None,
        }
    }
}

/// Worker presence/runtime statuses supported by the baseline `workers.status` check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerStatus {
    /// No active command.
    Idle,
    /// Executing at least one command.
    Busy,
    /// Draining active commands.
    Draining,
    /// Installing an update.
    Updating,
    /// Degraded but heartbeating.
    Degraded,
    /// Missed heartbeats past the lease TTL or never registered as online.
    Offline,
}

impl WorkerStatus {
    /// Returns the stable DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Busy => "busy",
            Self::Draining => "draining",
            Self::Updating => "updating",
            Self::Degraded => "degraded",
            Self::Offline => "offline",
        }
    }

    /// Parses a persisted worker status.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "idle" => Some(Self::Idle),
            "busy" => Some(Self::Busy),
            "draining" => Some(Self::Draining),
            "updating" => Some(Self::Updating),
            "degraded" => Some(Self::Degraded),
            "offline" => Some(Self::Offline),
            _ => None,
        }
    }
}

/// Actor recorded on queue-originated events and audit rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueueActor {
    /// Human account (session or PAT).
    User(Uuid),
    /// Agent identity (agent token/agent instance).
    Agent(Uuid),
    /// Registered worker.
    Worker(Uuid),
    /// Server/system automation.
    System,
}

impl QueueActor {
    /// Returns the `events.actor_type` value.
    #[must_use]
    pub const fn event_type(self) -> &'static str {
        match self {
            Self::User(_) => "user",
            Self::Agent(_) => "agent",
            Self::Worker(_) => "worker",
            Self::System => "system",
        }
    }

    /// Returns the `events.actor_id` string.
    #[must_use]
    pub fn event_id(self) -> String {
        match self {
            Self::User(id) | Self::Agent(id) | Self::Worker(id) => id.to_string(),
            Self::System => "system".to_owned(),
        }
    }

    /// Returns the owning account id for user actors.
    #[must_use]
    pub const fn account_id(self) -> Option<Uuid> {
        match self {
            Self::User(id) => Some(id),
            Self::Agent(_) | Self::Worker(_) | Self::System => None,
        }
    }

    /// Converts to the audit actor shape.
    #[must_use]
    pub fn audit_actor(self) -> AuditActor {
        match self {
            Self::User(id) => AuditActor::user(id),
            Self::Agent(id) => AuditActor::agent(id),
            Self::Worker(id) => AuditActor::worker(id),
            Self::System => AuditActor::system(),
        }
    }
}

/// Persisted task row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRecord {
    /// Task UUID.
    pub id: Uuid,
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Parent goal task UUID, if any.
    pub parent_id: Option<Uuid>,
    /// Owning team scope (defaults to project default team).
    pub team_id: Option<Uuid>,
    /// Worker capability tags required for this task.
    pub required_capabilities: Vec<String>,
    /// Direct task dependencies that must be `done` before this task can be claimed.
    pub depends_on_task_ids: Vec<Uuid>,
    /// Task title.
    pub title: String,
    /// Optional description (empty string when absent).
    pub description: String,
    /// Task kind from `atrium-core`.
    pub kind: TaskKind,
    /// Task status from `atrium-core`.
    pub status: TaskStatus,
    /// Priority (higher claims first).
    pub priority: i32,
    /// Optional role key.
    pub role_key: Option<String>,
    /// Acceptance criteria text.
    pub acceptance_criteria: Option<String>,
    /// Retry guidance text carried into the next prompt.
    pub retry_guidance: Option<String>,
    /// Normal agent attempts spent so far.
    pub attempts_used: u32,
    /// Maximum normal agent attempts.
    pub max_attempts: u32,
    /// Infrastructure failures spent so far.
    pub infra_attempts: u32,
    /// Maximum infrastructure failures before blocking.
    pub max_infra_attempts: u32,
    /// Latest review feedback signature.
    pub last_feedback_signature: Option<String>,
    /// Consecutive repeats of the current signature.
    pub same_signature_streak: u32,
    /// Why the task needs human attention.
    pub needs_attention_reason: Option<String>,
    /// Task branch name when prepared.
    pub branch_name: Option<String>,
    /// Autonomy session that introduced this task, when autonomy-origin.
    pub autonomy_session_id: Option<Uuid>,
    /// Autonomy proposal promoted into this task, when autonomy-origin.
    pub autonomy_proposal_id: Option<Uuid>,
    /// Immutable autonomy provenance scope (`autonomy:<scheduleId>`), when autonomy-origin.
    pub autonomy_scope: Option<String>,
    /// Monotonic queue epoch used for `run_task` idempotency keys.
    pub queue_epoch: i64,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creating account.
    pub created_by: Option<Uuid>,
    /// Account required to approve this task before queueing.
    pub pending_approver_id: Option<Uuid>,
    /// Implementation work must retain the approved Design evidence.
    pub design_handoff_id: Option<Uuid>,
    /// Last updating account.
    pub updated_by: Option<Uuid>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

impl TaskRecord {
    /// Builds the shared [`AttemptBudget`] view of this task's persisted attempt counters.
    #[must_use]
    pub const fn attempt_budget(&self) -> AttemptBudget {
        AttemptBudget {
            agent_attempts: self.attempts_used,
            max_attempts: self.max_attempts,
            infrastructure_attempts: self.infra_attempts,
            max_infrastructure_attempts: self.max_infra_attempts,
        }
    }
}

/// Persisted run row.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRecord {
    /// Run UUID.
    pub id: Uuid,
    /// Task UUID.
    pub task_id: Uuid,
    /// Sequential attempt number per task starting at 1.
    pub attempt_number: u32,
    /// Worker that claimed the run, if any.
    pub worker_id: Option<Uuid>,
    /// Permanent roster agent assigned to execute the run, when assigned.
    pub agent_id: Option<Uuid>,
    /// Temporary externalist agent assigned to execute the run, when assigned.
    pub temporary_agent_id: Option<Uuid>,
    /// The finished builder's capacity was released while review was suspended.
    pub agent_released_at: Option<OffsetDateTime>,
    /// Run status from `atrium-core`.
    pub status: RunStatus,
    /// Failure class from `atrium-core` when failed.
    pub failure_class: Option<FailureClass>,
    /// Failure reason from `atrium-core` when failed.
    pub failure_reason: Option<FailureReason>,
    /// Task branch.
    pub branch_name: Option<String>,
    /// Base branch.
    pub base_branch: Option<String>,
    /// Base commit SHA.
    pub base_commit: Option<String>,
    /// Head commit SHA.
    pub head_commit: Option<String>,
    /// Merge commit SHA.
    pub merge_commit: Option<String>,
    /// Start of a hold on this run's merge retry, cleared at verified claim.
    pub merge_evidence_held_at: Option<OffsetDateTime>,
    /// Verify command text.
    pub verify_command: Option<String>,
    /// Verify exit code.
    pub verify_exit_code: Option<i32>,
    /// Bounded redacted verify output.
    pub verify_output: Option<String>,
    /// Prompt/input tokens reported.
    pub tokens_in: Option<i64>,
    /// Completion/output tokens reported.
    pub tokens_out: Option<i64>,
    /// Reported cost in USD.
    pub cost_usd: Option<f64>,
    /// Escalation reason label when this run triggered or used an escalation.
    pub escalation_reason: Option<String>,
    /// Failure reason that triggered the escalation, when known.
    pub escalation_failure_reason: Option<FailureReason>,
    /// New hypothesis/signature that justified the escalation.
    pub escalation_hypothesis: Option<String>,
    /// Approved stronger model used or selected by escalation.
    pub escalation_model: Option<String>,
    /// Estimated cost of the escalated attempt in micro-units.
    pub escalation_estimated_cost_micros: Option<u64>,
    /// Run that triggered the escalation.
    pub escalation_trigger_run_id: Option<Uuid>,
    /// Agent model snapshotted when the run was claimed.
    pub agent_model: Option<String>,
    /// Source layer of the snapshotted agent model.
    pub agent_model_source: Option<String>,
    /// Effective team scope resolved for the task-role snapshot.
    pub agent_team_id: Option<Uuid>,
    /// Independent reviewer model snapshotted when the run was claimed.
    pub reviewer_model: Option<String>,
    /// Source layer of the snapshotted reviewer model.
    pub reviewer_model_source: Option<String>,
    /// Deterministic reviewer agent resolved for the snapshot.
    pub reviewer_agent_id: Option<Uuid>,
    /// Effective team scope resolved for the independent reviewer snapshot.
    pub reviewer_team_id: Option<Uuid>,
    /// When the run started.
    pub started_at: Option<OffsetDateTime>,
    /// When the run finished.
    pub finished_at: Option<OffsetDateTime>,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

impl RunRecord {
    /// Shared roles may have no team of their own. Require every recorded
    /// assignment and the current task team, including after a task move.
    pub(crate) fn in_team_scope(&self, task: &TaskRecord, teams: Option<&[Uuid]>) -> bool {
        self.task_id == task.id
            && teams.is_none_or(|ids| {
                task.team_id.is_some_and(|id| ids.contains(&id))
                    && [self.agent_team_id, self.reviewer_team_id]
                        .into_iter()
                        .flatten()
                        .all(|id| ids.contains(&id))
            })
    }
}

/// Persisted worker command/lease row (without the lease token hash).
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerCommandRecord {
    /// Command UUID.
    pub id: Uuid,
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Task UUID when task-anchored (`design.render` may be taskless).
    pub task_id: Option<Uuid>,
    /// Run UUID (set at claim for `run_task`, set at enqueue for `merge_run`).
    pub run_id: Option<Uuid>,
    /// Command kind.
    pub kind: CommandKind,
    /// Command status.
    pub status: CommandStatus,
    /// Unique idempotency key.
    pub idempotency_key: String,
    /// Redacted/bounded command payload.
    pub payload: Value,
    /// Redacted/bounded result object when terminal.
    pub result: Option<Value>,
    /// Priority (higher claims first).
    pub priority: i32,
    /// Worker that claimed/last owned the command.
    pub worker_id: Option<Uuid>,
    /// Active or last lease id.
    pub lease_id: Option<Uuid>,
    /// Lease expiry timestamp while active.
    pub lease_expires_at: Option<OffsetDateTime>,
    /// Number of claim attempts/deliveries.
    pub attempt: u32,
    /// When the command was first claimed.
    pub claimed_at: Option<OffsetDateTime>,
    /// When work started.
    pub started_at: Option<OffsetDateTime>,
    /// When the command reached a terminal status.
    pub finished_at: Option<OffsetDateTime>,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

/// Append-only event row.
#[derive(Debug, Clone, PartialEq)]
pub struct EventRecord {
    /// Monotonic identity sequence (SSE id / ordering cursor).
    pub seq: u64,
    /// Event `UUIDv7`.
    pub event_id: Uuid,
    /// Event type (`task.status_changed`, `run.log`, ...).
    pub event_type: String,
    /// Event payload schema version.
    pub schema_version: u32,
    /// Owning project.
    pub project_id: Option<Uuid>,
    /// Task id.
    pub task_id: Option<Uuid>,
    /// Run id.
    pub run_id: Option<Uuid>,
    /// Worker id.
    pub worker_id: Option<Uuid>,
    /// Worker command id for worker-originated events.
    pub command_id: Option<Uuid>,
    /// Worker-provided per-command sequence.
    pub worker_seq: Option<u64>,
    /// Stream identifier (`project:<id>`) when project-scoped.
    pub stream_id: Option<String>,
    /// Actor kind (`user`, `agent`, `worker`, `system`).
    pub actor_type: String,
    /// Actor id or stable label.
    pub actor_id: String,
    /// Resource kind when the event concerns one entity.
    pub resource_kind: Option<String>,
    /// Resource id when the event concerns one entity.
    pub resource_id: Option<String>,
    /// Resulting resource revision when applicable.
    pub resource_revision: Option<u64>,
    /// Redacted/bounded payload object.
    pub payload: Value,
    /// Idempotency/dedupe key.
    pub dedupe_key: Option<String>,
    /// Event occurrence timestamp.
    pub occurred_at: OffsetDateTime,
    /// Persistence timestamp.
    pub created_at: OffsetDateTime,
}

/// Persisted review decision row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewDecisionRecord {
    /// Decision UUID.
    pub id: Uuid,
    /// Run UUID.
    pub run_id: Uuid,
    /// Task UUID.
    pub task_id: Uuid,
    /// Decision source.
    pub source: ReviewDecisionSource,
    /// Human account id when source is `human`.
    pub actor_account_id: Option<Uuid>,
    /// Decision verdict.
    pub verdict: ReviewDecisionVerdict,
    /// Feedback text.
    pub feedback: Option<String>,
    /// Canonical feedback signature.
    pub feedback_signature: Option<String>,
    /// Structured findings array.
    pub findings: Value,
    /// Policy snapshot object.
    pub policy_snapshot: Value,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
}

/// Persisted project loop gating row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectLoopRecord {
    /// Owning project UUID.
    pub project_id: Uuid,
    /// When present, only this task may run or merge.
    pub only_task_id: Option<Uuid>,
    /// When present, only this design job may start.
    pub only_generation_job_id: Option<Uuid>,
    /// Job attempt count before the selected claim. A retry needs fresh approval.
    pub generation_attempts_used: Option<i32>,
    /// Claim-gating state.
    pub state: ProjectLoopState,
    /// Machine-readable reason when the loop was automatically paused by configuration/auth.
    pub pause_reason: Option<String>,
    /// Bounded human-readable explanation/next step for an automatic pause.
    pub pause_detail: Option<String>,
    /// Consecutive global configuration/auth failures observed in the project.
    pub consecutive_configuration_failures: u32,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Account that last changed the state.
    pub updated_by: Option<Uuid>,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
    /// Typed stop or pause reason, when present.
    pub stop_reason: Option<ProjectLoopStopReason>,
    /// Bounded human-readable stop or pause detail.
    pub stop_detail: Option<String>,
    /// When the loop was stopped.
    pub stopped_at: Option<OffsetDateTime>,
    /// Account that stopped the loop, when human-initiated.
    pub stopped_by: Option<Uuid>,
    /// Wall-clock deadline for the active loop.
    pub deadline_at: Option<OffsetDateTime>,
    /// Start of the current loop run (scopes repeated-failure streak after resume).
    pub started_at: Option<OffsetDateTime>,
}

/// Persisted worker registration row.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerRecord {
    /// Worker UUID.
    pub id: Uuid,
    /// Stable local worker key.
    pub worker_key: String,
    /// Display name.
    pub name: String,
    /// Worker build version.
    pub version: String,
    /// Build commit.
    pub build_commit: String,
    /// `OpenCode` version.
    pub opencode_version: Option<String>,
    /// Platform label.
    pub platform: String,
    /// Architecture label.
    pub arch: Option<String>,
    /// Advertised protocol version.
    pub protocol_version: i32,
    /// Advertised capabilities object.
    pub capabilities: Value,
    /// Advertised toolchains array.
    pub toolchains: Value,
    /// Capacity slots.
    pub capacity_slots: i32,
    /// Worker status.
    pub status: WorkerStatus,
    /// Last heartbeat timestamp.
    pub last_heartbeat_at: Option<OffsetDateTime>,
    /// Registration timestamp.
    pub registered_at: OffsetDateTime,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
    /// Revocation timestamp.
    pub revoked_at: Option<OffsetDateTime>,
}

/// Request to move a task to Ready and enqueue a `run_task` command.
#[derive(Debug, Clone)]
pub struct QueueTaskRequest {
    /// Task UUID.
    pub task_id: Uuid,
    /// Optional expected current task revision.
    pub expected_revision: Option<u64>,
    /// Optional command payload object (redacted/bounded before persistence).
    pub payload: Option<Value>,
    /// Optional command priority override (defaults to the task priority).
    pub priority: Option<i32>,
    /// Actor initiating the action.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Result of queueing a task.
#[derive(Debug, Clone)]
pub struct QueueTaskOutcome {
    /// Task after the transition (or unchanged when already Ready).
    pub task: TaskRecord,
    /// Active or freshly-created `run_task` command.
    pub command: WorkerCommandRecord,
    /// True when an existing active command was returned without new events/state.
    pub replayed: bool,
}

/// Request to enqueue a `run_task` command for a task that is already `Ready`.
#[derive(Debug, Clone)]
pub struct EnqueueRunTaskRequest {
    /// Task UUID (must be `Ready`).
    pub task_id: Uuid,
    /// Optional explicit idempotency key; defaults to `run_task:{task_id}:{queue_epoch}`.
    pub idempotency_key: Option<String>,
    /// Command payload object.
    pub payload: Value,
    /// Optional command priority override (defaults to the task priority).
    pub priority: Option<i32>,
    /// Actor initiating the action.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Request to enqueue a `merge_run` command for a run.
#[derive(Debug, Clone)]
pub struct EnqueueMergeRunRequest {
    /// Run UUID.
    pub run_id: Uuid,
    /// Optional explicit idempotency key; defaults to `merge_run:{run_id}`.
    pub idempotency_key: Option<String>,
    /// Command payload object.
    pub payload: Value,
    /// Optional command priority override (defaults to the task priority).
    pub priority: Option<i32>,
    /// Actor initiating the action.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Result of enqueueing a command.
#[derive(Debug, Clone)]
pub struct EnqueueOutcome {
    /// Active/fresh command row.
    pub command: WorkerCommandRecord,
    /// True when an existing command was returned idempotently.
    pub replayed: bool,
}

/// Request to cancel a task and its active commands/runs.
#[derive(Debug, Clone)]
pub struct CancelTaskRequest {
    /// Task UUID.
    pub task_id: Uuid,
    /// Optional expected current task revision.
    pub expected_revision: Option<u64>,
    /// Optional cancellation reason (redacted/bounded).
    pub reason: Option<String>,
    /// Actor initiating the cancellation.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Result of cancelling a task.
#[derive(Debug, Clone)]
pub struct TaskCancelOutcome {
    /// Cancelled task row.
    pub task: TaskRecord,
    /// Run and merge commands cancelled by this request (empty on replay).
    pub cancelled_commands: Vec<WorkerCommandRecord>,
    /// All cancelled commands, including specialized Design commands.
    pub cancelled_command_count: usize,
    /// True when the task was already cancelled and no new state/events were written.
    pub replayed: bool,
}

/// Request to cancel one worker command idempotently.
#[derive(Debug, Clone)]
pub struct CancelCommandRequest {
    /// Command UUID.
    pub command_id: Uuid,
    /// Optional bounded cancellation reason.
    pub reason: Option<String>,
    /// Actor initiating the cancellation.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Result of cancelling a command.
#[derive(Debug, Clone)]
pub struct CommandCancelOutcome {
    /// Cancelled command row.
    pub command: WorkerCommandRecord,
    /// True when the command was already cancelled.
    pub replayed: bool,
}

/// Worker context for a transactional claim.
#[derive(Debug, Clone)]
pub struct ClaimContext {
    /// Registered worker id.
    pub worker_id: Uuid,
    /// Projects allowed by the agent token/worker allowlist.
    pub allowed_project_ids: Vec<Uuid>,
    /// Command kinds supported by the worker.
    pub supported_kinds: Vec<CommandKind>,
    /// Free capacity slots currently reported by the worker.
    pub available_slots: u32,
    /// Explicit server timestamp for lease expiry calculations.
    pub now: OffsetDateTime,
}

/// Result of claiming one command.
#[derive(Clone)]
pub struct ClaimedCommand {
    /// Claimed command row with lease id/expiry and worker id populated.
    pub command: WorkerCommandRecord,
    /// Lease UUID.
    pub lease_id: Uuid,
    /// Opaque single-use lease token (returned once, never persisted or logged in plaintext).
    pub lease_token: String,
    /// Lease expiry timestamp.
    pub lease_expires_at: OffsetDateTime,
    /// Delivery attempt number starting at 1.
    pub attempt: u32,
    /// Newly created run row for `run_task` commands.
    pub run: Option<RunRecord>,
    /// Validated Design reference lines at claim, independent of owner edits to the task.
    pub design_references: Option<String>,
}

impl fmt::Debug for ClaimedCommand {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClaimedCommand")
            .field("command", &self.command)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .field("lease_expires_at", &self.lease_expires_at)
            .field("attempt", &self.attempt)
            .field("run", &self.run)
            .field(
                "design_references",
                &self.design_references.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// Request to renew a lease.
#[derive(Clone)]
pub struct RenewLeaseRequest {
    /// Command UUID.
    pub command_id: Uuid,
    /// Owner worker UUID.
    pub worker_id: Uuid,
    /// Lease UUID.
    pub lease_id: Uuid,
    /// Lease token credential.
    pub lease_token: String,
    /// Optional extension in milliseconds (defaults to configured lease TTL).
    pub extend_ms: Option<u64>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

impl fmt::Debug for RenewLeaseRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RenewLeaseRequest")
            .field("command_id", &self.command_id)
            .field("worker_id", &self.worker_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .field("extend_ms", &self.extend_ms)
            .field("now", &self.now)
            .finish()
    }
}

/// Successful lease renewal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRenewal {
    /// Command UUID.
    pub command_id: Uuid,
    /// Lease UUID.
    pub lease_id: Uuid,
    /// New lease expiry timestamp.
    pub expires_at: OffsetDateTime,
}

/// Request to voluntarily release a lease (treated as an infrastructure lease loss).
#[derive(Clone)]
pub struct ReleaseLeaseRequest {
    /// Command UUID.
    pub command_id: Uuid,
    /// Owner worker UUID.
    pub worker_id: Uuid,
    /// Lease UUID.
    pub lease_id: Uuid,
    /// Lease token credential.
    pub lease_token: String,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

impl fmt::Debug for ReleaseLeaseRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReleaseLeaseRequest")
            .field("command_id", &self.command_id)
            .field("worker_id", &self.worker_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .field("now", &self.now)
            .finish()
    }
}

/// One command recovered by a lease loss/release/expiry sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredCommand {
    /// Expired/lost command UUID.
    pub command_id: Uuid,
    /// Command kind.
    pub kind: CommandKind,
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Task UUID.
    pub task_id: Uuid,
    /// Run UUID associated with the command, if any.
    pub run_id: Option<Uuid>,
    /// Worker that lost the lease.
    pub previous_worker_id: Option<Uuid>,
    /// Lost lease UUID.
    pub lease_id: Option<Uuid>,
    /// Failure reason applied to the run (infrastructure).
    pub failure_reason: FailureReason,
    /// Task status after recovery.
    pub task_status: Option<TaskStatus>,
    /// Run status after recovery (`Failed` for lost `run_task` runs).
    pub run_status: Option<RunStatus>,
    /// Replacement queued command id when a fresh attempt was enqueued.
    pub new_command_id: Option<Uuid>,
}

/// Report returned by `recover_expired` / `release_lease`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    /// Expired/lost commands processed by this sweep.
    pub recovered_commands: Vec<RecoveredCommand>,
    /// Stale workers marked offline by this sweep.
    pub workers_marked_offline: Vec<Uuid>,
}

/// Outcome of targeted stuck-run recovery (P7-03 Ops action reusing P2-01 rules).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecoveryOutcome {
    /// Recovered run id.
    pub run_id: Uuid,
    /// Owning task id.
    pub task_id: Uuid,
    /// Owning project id.
    pub project_id: Uuid,
    /// Run status before recovery.
    pub previous_run_status: RunStatus,
    /// Run status after recovery.
    pub run_status: RunStatus,
    /// Infrastructure failure reason recorded on the run.
    pub failure_reason: FailureReason,
    /// Task status after recovery.
    pub task_status: TaskStatus,
    /// Normal agent attempts used after recovery.
    pub attempts_used: u32,
    /// Infrastructure failures spent after recovery.
    pub infra_attempts: u32,
    /// Replacement/queued `run_task` command id when the task returned to Ready.
    pub new_command_id: Option<Uuid>,
    /// True when an expired command lease was reconciled through P2-01 expiry rules.
    pub lease_was_expired: bool,
    /// Previous lease owner worker id when known.
    pub previous_worker_id: Option<Uuid>,
}

/// Outcome of worker revocation through the worker-domain transaction helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerRevocationOutcome {
    /// Revoked worker id.
    pub worker_id: Uuid,
    /// Revocation timestamp (existing value on replay).
    pub revoked_at: OffsetDateTime,
    /// True when the worker was already revoked before this call.
    pub previously_revoked: bool,
    /// Bound agent tokens revoked by this call (ids only, never secrets).
    pub revoked_agent_token_ids: Vec<Uuid>,
    /// Number of active claimed/running leases still held by the worker.
    pub active_leases: u64,
}

/// One worker-supplied run event in an ingestion batch.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkerEventInput {
    /// Strictly increasing per-command sequence starting at 1.
    pub worker_seq: u64,
    /// Event type (`run.started`, `run.log`, ...).
    pub event_type: String,
    /// Event occurrence timestamp.
    pub occurred_at: OffsetDateTime,
    /// Event payload object (redacted/bounded before insert).
    pub payload: Value,
}

/// Request to append a batch of worker events.
#[derive(Clone)]
pub struct AppendWorkerEventsRequest {
    /// Command UUID.
    pub command_id: Uuid,
    /// Owner worker UUID.
    pub worker_id: Uuid,
    /// Lease UUID.
    pub lease_id: Uuid,
    /// Lease token credential.
    pub lease_token: String,
    /// Ordered event batch.
    pub events: Vec<WorkerEventInput>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

impl fmt::Debug for AppendWorkerEventsRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppendWorkerEventsRequest")
            .field("command_id", &self.command_id)
            .field("worker_id", &self.worker_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .field("events", &self.events)
            .field("now", &self.now)
            .finish()
    }
}

/// Acknowledgement returned after event ingestion/dedupe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventBatchAck {
    /// Highest stored `worker_seq` for the command after this batch.
    pub accepted_up_to: u64,
    /// Number of newly appended events (0 for a fully deduplicated replay).
    pub appended: u64,
}

/// Request to complete a command with an idempotent worker result.
#[derive(Clone)]
pub struct CompleteCommandRequest {
    /// Command UUID.
    pub command_id: Uuid,
    /// Owner worker UUID.
    pub worker_id: Uuid,
    /// Lease UUID.
    pub lease_id: Uuid,
    /// Lease token credential.
    pub lease_token: String,
    /// Optional idempotency key supplied by the worker.
    pub idempotency_key: Option<String>,
    /// Terminal completion status.
    pub status: CommandCompletionStatus,
    /// Kind-specific result object.
    pub result: Option<Value>,
    /// Error object when failed/cancelled.
    pub error: Option<Value>,
    /// Usage object.
    pub usage: Option<Value>,
    /// Artifact descriptors.
    pub artifacts: Vec<Value>,
    /// Worker-reported start timestamp.
    pub started_at: Option<OffsetDateTime>,
    /// Worker-reported finish timestamp.
    pub finished_at: Option<OffsetDateTime>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

impl fmt::Debug for CompleteCommandRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CompleteCommandRequest")
            .field("command_id", &self.command_id)
            .field("worker_id", &self.worker_id)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .field("idempotency_key", &self.idempotency_key)
            .field("status", &self.status)
            .field("result", &self.result.as_ref().map(|_| "<redacted>"))
            .field("error", &self.error.as_ref().map(|_| "<redacted>"))
            .field("usage", &self.usage.as_ref().map(|_| "<redacted>"))
            .field("artifacts", &self.artifacts.len())
            .field("started_at", &self.started_at)
            .field("finished_at", &self.finished_at)
            .field("now", &self.now)
            .finish()
    }
}

/// Stored/returned completion outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct CompletionOutcome {
    /// Command UUID.
    pub command_id: Uuid,
    /// Terminal command status.
    pub status: CommandCompletionStatus,
    /// Server time when the result was first recorded.
    pub recorded_at: OffsetDateTime,
    /// Associated run UUID, if any.
    pub run_id: Option<Uuid>,
    /// True when an identical duplicate submission was replayed without new effects.
    pub replayed: bool,
    /// Redacted/bounded stored result object.
    pub stored_result: Value,
}

/// Context passed to a transactional completion hook (implemented by P2-06 run/review services).
#[derive(Debug, Clone)]
pub struct CompletionContext {
    /// Queue limits used to evaluate follow-up work in the same transaction.
    pub queue_config: super::QueueConfig,
    /// Command UUID.
    pub command_id: Uuid,
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Task UUID.
    pub task_id: Uuid,
    /// Run UUID, if any.
    pub run_id: Option<Uuid>,
    /// Command kind.
    pub kind: CommandKind,
    /// Terminal completion status.
    pub status: CommandCompletionStatus,
    /// Delivery attempt number.
    pub attempt: u32,
    /// Worker that completed the command.
    pub worker_id: Option<Uuid>,
    /// Command idempotency key.
    pub idempotency_key: String,
    /// Redacted/bounded stored result object.
    pub stored_result: Value,
    /// Server timestamp when the result was recorded.
    pub recorded_at: OffsetDateTime,
}

/// Error returned by a completion hook; rolls back the command result and all hook changes.
pub type CompletionHookFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), QueueError>> + Send + 'a>>;

/// Pluggable transactional hook invoked once when a command result is first stored.
///
/// The hook runs inside the same PostgreSQL transaction as the command result update, so run/task
/// transitions, events, audit rows and any follow-up command enqueue either commit together or
/// roll back together. It is never called for an identical duplicate submission.
pub trait CommandCompletionHook: Send + Sync {
    /// Applies domain completion side effects inside the result transaction.
    fn on_completed<'a>(
        &'a self,
        context: &'a CompletionContext,
        tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> CompletionHookFuture<'a>;
}

/// No-op completion hook useful until P2-06 installs the run/review hook and in transport tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopCompletionHook;

impl CommandCompletionHook for NoopCompletionHook {
    fn on_completed<'a>(
        &'a self,
        _context: &'a CompletionContext,
        _tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async { Ok(()) })
    }
}

/// Request for a worker heartbeat status update.
#[derive(Debug, Clone)]
pub struct WorkerHeartbeatUpdate {
    /// Worker UUID.
    pub worker_id: Uuid,
    /// Runtime status (`idle`, `busy`, `draining`, `updating`, `degraded`).
    pub status: WorkerStatus,
    /// Worker version to persist.
    pub version: String,
    /// Build commit to persist.
    pub build_commit: String,
    /// Optional refreshed capabilities object.
    pub capabilities: Option<Value>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

/// Request to set project loop claim-gating state.
#[derive(Debug, Clone)]
pub struct SetProjectLoopStateRequest {
    /// Project UUID.
    pub project_id: Uuid,
    /// New loop state.
    pub state: ProjectLoopState,
    /// Optional expected current loop revision.
    pub expected_revision: Option<u64>,
    /// Account that changed the loop state, if human-initiated.
    pub actor_account_id: Option<Uuid>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

/// Optional stop/deadline metadata attached to a project loop transition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectLoopTransitionOptions {
    /// Preserve the existing restriction unless an operator explicitly changes it.
    pub selection: LoopSelection,
    /// Typed stop reason (defaults to `stopped_by_human` when targeting `stopped`).
    pub stop_reason: Option<ProjectLoopStopReason>,
    /// Bounded human-readable stop detail.
    pub stop_detail: Option<String>,
    /// Explicit new deadline when transitioning to `active`.
    pub deadline_at: Option<OffsetDateTime>,
}

/// Explicitly distinguish an ordinary resume from lifting the task restriction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LoopSelection {
    /// Preserve even across automated resume, pause, stop and drain.
    #[default]
    Preserve,
    /// Restrict the loop to a single task.
    Only(Uuid),
    /// Allow a single claim on a queued generation at its observed attempt count.
    Generation(Uuid, i32),
    /// Resume normal project scheduling.
    All,
}

/// Input for creating a task through the queue/task persistence helper.
#[derive(Debug, Clone)]
pub struct CreateTaskInput {
    /// Owning project UUID.
    pub project_id: Uuid,
    /// Optional parent goal task in the same project.
    pub parent_id: Option<Uuid>,
    /// Optional team scope in the same project (default team when omitted).
    pub team_id: Option<Uuid>,
    /// Worker capability tags required for this task.
    pub required_capabilities: Vec<String>,
    /// Task title.
    pub title: String,
    /// Optional description.
    pub description: Option<String>,
    /// Task kind (defaults to `Implementation`).
    pub kind: TaskKind,
    /// Priority (higher claims first).
    pub priority: i32,
    /// Optional role key.
    pub role_key: Option<String>,
    /// Optional acceptance criteria text.
    pub acceptance_criteria: Option<String>,
    /// Optional retry guidance text.
    pub retry_guidance: Option<String>,
    /// Creating actor.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Input for updating mutable task fields.
#[derive(Debug, Clone)]
pub struct UpdateTaskInput {
    /// Task UUID.
    pub task_id: Uuid,
    /// Optional expected revision guard.
    pub expected_revision: Option<u64>,
    /// New title.
    pub title: Option<String>,
    /// New description; `Some(None)` clears it.
    pub description: Option<Option<String>>,
    /// New priority.
    pub priority: Option<i32>,
    /// New parent goal; `Some(None)` clears it.
    pub parent_id: Option<Option<Uuid>>,
    /// New team scope.
    pub team_id: Option<Uuid>,
    /// Replacement capability requirements.
    pub required_capabilities: Option<Vec<String>>,
    /// New role key; `Some(None)` clears it.
    pub role_key: Option<Option<String>>,
    /// New acceptance criteria; `Some(None)` clears it.
    pub acceptance_criteria: Option<Option<String>>,
    /// New retry guidance; `Some(None)` clears it.
    pub retry_guidance: Option<Option<String>>,
    /// Acting account/actor.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Filter for task list queries (minimal P2-07 support).
#[derive(Debug, Clone, Default)]
pub struct TaskListFilter {
    /// Required project UUID for isolation.
    pub project_id: Uuid,
    /// Optional status filter.
    pub status: Option<TaskStatus>,
    /// Optional kind filter.
    pub kind: Option<TaskKind>,
    /// Optional parent id filter.
    pub parent_id: Option<Uuid>,
    /// Optional team scope filter.
    pub team_id: Option<Uuid>,
    /// Maximum rows (1..=200, default 50).
    pub limit: Option<u32>,
}

/// Input for a guarded task transition.
#[derive(Debug, Clone)]
pub struct TaskTransitionInput {
    /// Task UUID.
    pub task_id: Uuid,
    /// Optional expected current status (optimistic status guard).
    pub expected_status: Option<TaskStatus>,
    /// Optional expected current revision.
    pub expected_revision: Option<u64>,
    /// Target status.
    pub to: TaskStatus,
    /// Optional block/status reason.
    pub reason: Option<String>,
    /// Optional attempt-budget counters to persist atomically with the transition.
    pub attempt_budget: Option<AttemptBudget>,
    /// Actor performing the transition.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Input for updating task review-gate state (signature streak, attention reason, branch/guidance).
#[derive(Debug, Clone)]
pub struct TaskReviewStateInput {
    /// Task UUID.
    pub task_id: Uuid,
    /// Optional expected revision guard.
    pub expected_revision: Option<u64>,
    /// Latest review feedback signature; `Some(None)` clears it.
    pub last_feedback_signature: Option<Option<String>>,
    /// Consecutive repeats of the current feedback signature.
    pub same_signature_streak: Option<u32>,
    /// Human-attention reason; `Some(None)` clears it.
    pub needs_attention_reason: Option<Option<String>>,
    /// Task branch name; `Some(None)` clears it.
    pub branch_name: Option<Option<String>>,
    /// Retry guidance carried into the next prompt; `Some(None)` clears it.
    pub retry_guidance: Option<Option<String>>,
    /// Actor performing the update.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Input for a guarded run transition.
#[derive(Debug, Clone)]
pub struct RunTransitionInput {
    /// Run UUID.
    pub run_id: Uuid,
    /// Optional expected current status.
    pub expected_status: Option<RunStatus>,
    /// Optional expected current revision.
    pub expected_revision: Option<u64>,
    /// Target status.
    pub to: RunStatus,
    /// Failure reason when transitioning to `Failed` (classified via core).
    pub failure_reason: Option<FailureReason>,
    /// Optional failure feedback used for lock-marker reclassification.
    pub failure_feedback: Option<String>,
    /// Failure diagnostic for classification. Only legacy `VerifyFailed` transitions
    /// without any recorded verification can use this as a fallback for output.
    pub failure_message: Option<String>,
    /// Actor performing the transition.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Input for updating mutable run evidence/usage fields.
#[derive(Debug, Clone)]
pub struct UpdateRunInput {
    /// Run UUID.
    pub run_id: Uuid,
    /// Optional expected revision guard.
    pub expected_revision: Option<u64>,
    /// Task branch name.
    pub branch_name: Option<Option<String>>,
    /// Base branch.
    pub base_branch: Option<Option<String>>,
    /// Base commit SHA.
    pub base_commit: Option<Option<String>>,
    /// Head commit SHA.
    pub head_commit: Option<Option<String>>,
    /// Merge commit SHA.
    pub merge_commit: Option<Option<String>>,
    /// Verify command.
    pub verify_command: Option<Option<String>>,
    /// Verify exit code.
    pub verify_exit_code: Option<Option<i32>>,
    /// Verify output (redacted/bounded before storage).
    pub verify_output: Option<Option<String>>,
    /// Input tokens.
    pub tokens_in: Option<i64>,
    /// Output tokens.
    pub tokens_out: Option<i64>,
    /// Cost in USD.
    pub cost_usd: Option<f64>,
    /// Start timestamp.
    pub started_at: Option<OffsetDateTime>,
    /// Finish timestamp.
    pub finished_at: Option<OffsetDateTime>,
    /// Actor performing the update.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Input for inserting a review decision row.
#[derive(Debug, Clone)]
pub struct InsertReviewDecisionInput {
    /// Run UUID.
    pub run_id: Uuid,
    /// Task UUID (must match the run's task).
    pub task_id: Uuid,
    /// Decision source.
    pub source: ReviewDecisionSource,
    /// Human account id when source is human.
    pub actor_account_id: Option<Uuid>,
    /// Verdict.
    pub verdict: ReviewDecisionVerdict,
    /// Feedback text (redacted/bounded before storage).
    pub feedback: Option<String>,
    /// Canonical feedback signature.
    pub feedback_signature: Option<String>,
    /// Structured findings array.
    pub findings: Value,
    /// Policy snapshot object.
    pub policy_snapshot: Value,
    /// Actor recorded on the review.decision event.
    pub actor: QueueActor,
    /// Explicit service timestamp.
    pub now: OffsetDateTime,
}

/// Filter for append-only event fetch/replay queries.
#[derive(Debug, Clone, Default)]
pub struct EventQuery {
    /// Filter by project.
    pub project_id: Option<Uuid>,
    /// Filter by task.
    pub task_id: Option<Uuid>,
    /// Filter by run.
    pub run_id: Option<Uuid>,
    /// Filter by worker.
    pub worker_id: Option<Uuid>,
    /// Filter by exact event type.
    pub event_type: Option<String>,
    /// Return only events with `seq > after_seq` (Last-Event-ID replay).
    pub after_seq: Option<u64>,
    /// Maximum rows (1..=1000, default 200).
    pub limit: Option<u32>,
}

/// Parses a persisted task kind value.
#[must_use]
pub fn parse_task_kind(value: &str) -> Option<TaskKind> {
    match value {
        "implementation" => Some(TaskKind::Implementation),
        "design_study" => Some(TaskKind::DesignStudy),
        "audit" => Some(TaskKind::Audit),
        "visual_task" => Some(TaskKind::VisualTask),
        _ => None,
    }
}

/// Parses a persisted task status value.
#[must_use]
pub fn parse_task_status(value: &str) -> Option<TaskStatus> {
    match value {
        "backlog" => Some(TaskStatus::Backlog),
        "ready" => Some(TaskStatus::Ready),
        "running" => Some(TaskStatus::Running),
        "review" => Some(TaskStatus::Review),
        "done" => Some(TaskStatus::Done),
        "blocked" => Some(TaskStatus::Blocked),
        "cancelled" => Some(TaskStatus::Cancelled),
        _ => None,
    }
}

/// Parses a persisted run status value.
#[must_use]
pub fn parse_run_status(value: &str) -> Option<RunStatus> {
    match value {
        "starting" => Some(RunStatus::Starting),
        "running" => Some(RunStatus::Running),
        "waiting_for_approval" => Some(RunStatus::WaitingForApproval),
        "succeeded" => Some(RunStatus::Succeeded),
        "failed" => Some(RunStatus::Failed),
        "cancelled" => Some(RunStatus::Cancelled),
        _ => None,
    }
}

/// Parses a persisted failure class value.
#[must_use]
pub fn parse_failure_class(value: &str) -> Option<FailureClass> {
    match value {
        "infrastructure" => Some(FailureClass::Infrastructure),
        "task_attributable" => Some(FailureClass::TaskAttributable),
        "review_rejection" => Some(FailureClass::ReviewRejection),
        "configuration" => Some(FailureClass::Configuration),
        _ => None,
    }
}

/// Parses a persisted failure reason value.
#[must_use]
pub fn parse_failure_reason(value: &str) -> Option<FailureReason> {
    match value {
        "worker_offline" => Some(FailureReason::WorkerOffline),
        "opencode_offline" => Some(FailureReason::OpencodeOffline),
        "worktree_failed" => Some(FailureReason::WorktreeFailed),
        "timeout" => Some(FailureReason::Timeout),
        "lease_expired" => Some(FailureReason::LeaseExpired),
        "lease_lost" => Some(FailureReason::LeaseLost),
        "sandbox_unavailable" => Some(FailureReason::SandboxUnavailable),
        "renderer_environment_failed" => Some(FailureReason::RendererEnvironmentFailed),
        "artifact_io_failed" => Some(FailureReason::ArtifactIoFailed),
        "infrastructure" => Some(FailureReason::Infrastructure),
        "verify_failed" => Some(FailureReason::VerifyFailed),
        "verification_unavailable" => Some(FailureReason::VerificationUnavailable),
        "verify_dirty_tree" => Some(FailureReason::VerifyDirtyTree),
        "empty_diff" => Some(FailureReason::EmptyDiff),
        "opencode_failed" => Some(FailureReason::OpencodeFailed),
        "unexpected" => Some(FailureReason::Unexpected),
        "review_rejected" => Some(FailureReason::ReviewRejected),
        "configuration_failed" => Some(FailureReason::ConfigurationFailed),
        "reviewer_config_failed" => Some(FailureReason::ReviewerConfigFailed),
        "budget_exhausted" => Some(FailureReason::BudgetExhausted),
        "audit_report_invalid" => Some(FailureReason::AuditReportInvalid),
        _ => None,
    }
}

/// Redacts and validates a JSON object payload against `max_bytes`.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] when `value` is not an object and
/// [`QueueError::PayloadTooLarge`] when the redacted serialized object exceeds `max_bytes`.
pub(crate) fn normalize_object_payload(
    value: &Value,
    max_bytes: usize,
) -> Result<Value, QueueError> {
    if !value.is_object() {
        return Err(QueueError::Validation("Payload must be a JSON object."));
    }
    let redacted = RedactionConfig::default().redact_json_value(value);
    check_json_size(&redacted, max_bytes)?;
    Ok(redacted)
}

/// Redacts an arbitrary JSON value and checks its serialized byte size.
///
/// # Errors
///
/// Returns [`QueueError::PayloadTooLarge`] when the redacted value exceeds `max_bytes`.
pub(crate) fn normalize_json_value(value: &Value, max_bytes: usize) -> Result<Value, QueueError> {
    let redacted = RedactionConfig::default().redact_json_value(value);
    check_json_size(&redacted, max_bytes)?;
    Ok(redacted)
}

fn check_json_size(value: &Value, max_bytes: usize) -> Result<(), QueueError> {
    let size = JsonSize::measure(value).map_err(|_| QueueError::Internal("json"))?;
    if size.required() > max_bytes {
        return Err(QueueError::PayloadTooLarge { max_bytes });
    }
    Ok(())
}

/// Validates that an event type is lowercase dotted identifier text accepted by the schema.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] for empty, overlong or malformed event types.
pub(crate) fn validate_event_type(value: &str) -> Result<(), QueueError> {
    if value.is_empty()
        || value.len() > 128
        || !value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_')
        })
        || !value.as_bytes()[0].is_ascii_alphanumeric()
    {
        return Err(QueueError::Validation(
            "Event type must be lowercase dotted identifier text.",
        ));
    }
    Ok(())
}

/// Redacts and bounds optional verify output to the persisted cap.
#[must_use]
pub(crate) fn normalize_verify_output(output: Option<&str>) -> Option<String> {
    output.map(|text| {
        let redacted = RedactionConfig::default()
            .with_max_chars(MAX_VERIFY_OUTPUT_CHARS)
            .redact_text(text);
        bound_text(&redacted, MAX_VERIFY_OUTPUT_CHARS)
    })
}

/// Validates a required text field and bounds it to `max_chars`.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] when the trimmed value is empty or too long.
pub(crate) fn validate_required_text(
    value: &str,
    max_chars: usize,
    message: &'static str,
) -> Result<(), QueueError> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > max_chars {
        return Err(QueueError::Validation(message));
    }
    Ok(())
}

/// Validates an optional text field against `max_chars`.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] when a provided value exceeds `max_chars`.
pub(crate) fn validate_optional_text(
    value: Option<&str>,
    max_chars: usize,
    message: &'static str,
) -> Result<(), QueueError> {
    if value.is_some_and(|text| text.chars().count() > max_chars) {
        return Err(QueueError::Validation(message));
    }
    Ok(())
}

/// Validates priority bounds aligned with the contracts API.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] outside `-1_000_000..=1_000_000`.
pub(crate) fn validate_priority(priority: i32) -> Result<(), QueueError> {
    if !(-1_000_000..=1_000_000).contains(&priority) {
        return Err(QueueError::Validation(
            "Priority must be between -1000000 and 1000000.",
        ));
    }
    Ok(())
}

/// Redacts and bounds a free-form reason string.
#[must_use]
pub(crate) fn normalize_reason(reason: Option<&str>) -> Option<String> {
    reason.map(|text| {
        let redacted = RedactionConfig::default()
            .with_max_chars(MAX_REASON_CHARS)
            .redact_text(text.trim());
        bound_text(&redacted, MAX_REASON_CHARS)
    })
}

/// Converts an `OffsetDateTime` into integer Unix milliseconds for stored result comparisons.
#[must_use]
pub(crate) fn unix_millis(time: OffsetDateTime) -> i64 {
    time.unix_timestamp()
        .saturating_mul(1_000)
        .saturating_add(i64::from(time.millisecond()))
}
