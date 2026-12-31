//! Project loop, audit read model and health endpoint DTOs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{ActorRef, CursorPage, Metadata};
use crate::design::DesignGenerationJobId;
use crate::ids::{AccountId, AuditEventId, ProjectId, RequestId};
use crate::time::Timestamp;
use crate::validation::{
    Validate, ValidationIssue, push_bounds, push_optional_text, push_required_text,
};

/// Maximum characters accepted in a persisted/requested loop stop detail.
pub const MAX_LOOP_STOP_DETAIL_CHARS: usize = 4_000;

/// Persisted project loop state (claim eligibility and stopped lifecycle).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectLoopState {
    /// Workers may claim queued commands for the project.
    Active,
    /// Claim eligibility is paused; active runs are untouched.
    Paused,
    /// Claim eligibility is draining; active runs finish.
    Draining,
    /// Claim eligibility is stopped, usually by a human or a deterministic safety gate.
    Stopped,
}

impl ProjectLoopState {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Draining => "draining",
            Self::Stopped => "stopped",
        }
    }

    /// Parses a persisted/wire state name.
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

/// Typed reason why a project loop stopped or paused.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectLoopStopReason {
    /// Explicit human stop (the default for `POST /loop/stop`).
    StoppedByHuman,
    /// The queue had no claimable work (legacy/parity reason).
    QueueEmpty,
    /// A project or daily budget limit was exceeded.
    BudgetExhausted,
    /// The persisted loop deadline elapsed.
    Deadline,
    /// The last terminal runs were task-attributable failures.
    RepeatedFailure,
    /// No task reached done inside the no-progress window.
    NoProgress,
    /// Human pause reason.
    PausedByHuman,
    /// Working-hours schedule pause.
    PausedBySchedule,
    /// Deploy drain pause.
    PausedForDeploy,
    /// `OpenCode` was unavailable.
    OpencodeUnavailable,
    /// Agent attempts were exhausted.
    MaxAttempts,
    /// Unexpected supervisor error.
    UnexpectedError,
}

impl ProjectLoopStopReason {
    /// All reason values in declaration order.
    pub const ALL: [Self; 12] = [
        Self::StoppedByHuman,
        Self::QueueEmpty,
        Self::BudgetExhausted,
        Self::Deadline,
        Self::RepeatedFailure,
        Self::NoProgress,
        Self::PausedByHuman,
        Self::PausedBySchedule,
        Self::PausedForDeploy,
        Self::OpencodeUnavailable,
        Self::MaxAttempts,
        Self::UnexpectedError,
    ];

    /// Returns the stable `snake_case` wire/DB name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StoppedByHuman => "stopped_by_human",
            Self::QueueEmpty => "queue_empty",
            Self::BudgetExhausted => "budget_exhausted",
            Self::Deadline => "deadline",
            Self::RepeatedFailure => "repeated_failure",
            Self::NoProgress => "no_progress",
            Self::PausedByHuman => "paused_by_human",
            Self::PausedBySchedule => "paused_by_schedule",
            Self::PausedForDeploy => "paused_for_deploy",
            Self::OpencodeUnavailable => "opencode_unavailable",
            Self::MaxAttempts => "max_attempts",
            Self::UnexpectedError => "unexpected_error",
        }
    }

    /// Parses a persisted/wire reason name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|reason| reason.as_str() == value)
    }
}

/// Task/queue counts for a project loop snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoopCounts {
    /// Tasks with an active queued command.
    pub queued: u64,
    /// Tasks in `ready`.
    pub ready: u64,
    /// Tasks/runs currently running.
    pub running: u64,
    /// Tasks in `blocked` (needs attention).
    pub blocked: u64,
}

/// Project loop status read model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectLoopView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Persistent task restriction, when visible to this credential.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_task_id: Option<TaskId>,
    /// Persistent preview restriction, visible only with Design read permission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_generation_job_id: Option<DesignGenerationJobId>,
    /// Persisted loop state.
    pub state: ProjectLoopState,
    /// Queue/task counts from the same snapshot query.
    pub counts: LoopCounts,
    /// Machine-readable reason for an automatic configuration/auth pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_reason: Option<String>,
    /// Bounded human-readable explanation/next step for an automatic pause.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_detail: Option<String>,
    /// Account that last changed the state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<AccountId>,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Typed stop or pause reason, when the loop is stopped/paused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<ProjectLoopStopReason>,
    /// Bounded human-readable stop/pause detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_detail: Option<String>,
    /// When the loop was stopped (cleared on resume/start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<Timestamp>,
    /// Account that stopped the loop, when human-initiated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_by: Option<AccountId>,
    /// Optional wall-clock deadline for the active loop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<Timestamp>,
}

/// One pending preview at the study revision the operator reviewed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationSelection {
    /// The current queued job, never a project, task or study wildcard.
    pub job_id: DesignGenerationJobId,
    /// Required revision of the associated study.
    pub study_revision: u64,
}

/// `POST /api/v1/projects/{project_id}/loop/pause|resume|drain|start` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopActionRequest {
    /// Limit a paused or stopped loop to one ready implementation and its merge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_task_id: Option<TaskId>,
    /// A versioned, interactive resume for a single preview. Null cannot remove a restriction.
    #[serde(
        default,
        deserialize_with = "present_generation",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "GenerationSelection")]
    pub only_generation: Option<GenerationSelection>,
    /// On a versioned single-task resume, verify this exact commit without a builder.
    /// Omit the field for normal dispatch. An explicit null is rejected.
    #[serde(
        default,
        deserialize_with = "present_verification",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "crate::tasks::VerifyExistingRequest")]
    pub verify_existing: Option<crate::tasks::VerifyExistingRequest>,
    /// Explicitly resume all work. Requires an interactive manager, the current
    /// revision and a new deadline within one hour, including after a task selection.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resume_all_tasks: bool,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Optional deadline applied by resume/start (`deadline` accepted as an alias).
    #[serde(default, alias = "deadline", skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<Timestamp>,
}

fn present_generation<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<GenerationSelection>, D::Error> {
    GenerationSelection::deserialize(deserializer).map(Some)
}

fn present_verification<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<crate::tasks::VerifyExistingRequest>, D::Error> {
    crate::tasks::VerifyExistingRequest::deserialize(deserializer).map(Some)
}

/// `POST /api/v1/projects/{project_id}/loop/stop` request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoopStopRequest {
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<u64>,
    /// Typed stop reason (defaults to `stopped_by_human`).
    #[serde(
        default,
        alias = "stop_reason",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<ProjectLoopStopReason>,
    /// Bounded human-readable detail (redacted before persistence).
    #[serde(
        default,
        alias = "stop_detail",
        skip_serializing_if = "Option::is_none"
    )]
    pub detail: Option<String>,
}

impl Validate for LoopStopRequest {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_optional_text(
            &mut issues,
            "/detail",
            self.detail.as_deref(),
            MAX_LOOP_STOP_DETAIL_CHARS,
        );
        if let Some(detail) = self.detail.as_deref()
            && detail.chars().any(char::is_control)
        {
            issues.push(ValidationIssue::body(
                "/detail",
                "invalid_format",
                "Must not contain control characters.",
            ));
        }
        issues
    }
}

/// Outcome of an audited security/administrative action.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AuditOutcome {
    /// Action succeeded.
    Success,
    /// Action was denied or failed.
    Failure,
}

/// Audit target descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditTarget {
    /// Target kind (`account`, `invite`, `project`, `token`, `worker`, ...).
    pub kind: String,
    /// Target id or stable key.
    pub id: String,
}

/// Redacted audit event read model returned to owner/admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditEventView {
    /// Audit event id.
    pub id: AuditEventId,
    /// Monotonic ordering sequence.
    pub seq: u64,
    /// Actor descriptor.
    pub actor: ActorRef,
    /// Account id when the actor is a user/token owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<AccountId>,
    /// Token id when the actor authenticated with a token (never the secret).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_token_id: Option<String>,
    /// Project id when project-scoped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Action catalog key (`auth.login.failed`, `token.created`, ...).
    pub action: String,
    /// Target entity descriptor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<AuditTarget>,
    /// Outcome.
    pub outcome: AuditOutcome,
    /// Redacted metadata object; never contains raw tokens, passwords or secrets.
    #[serde(default)]
    pub metadata: Metadata,
    /// Coarse client IP hash when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip_hash: Option<String>,
    /// Coarse user-agent hash when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_agent_hash: Option<String>,
    /// Correlation id matching logs/error envelopes.
    pub request_id: RequestId,
    /// Creation timestamp.
    pub created_at: Timestamp,
}

/// Audit event list query (owner/admin only).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditEventListQuery {
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque pagination cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Optional project filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Optional exact action filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// `created_at >= created_after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<Timestamp>,
    /// `created_at < created_before`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<Timestamp>,
}

impl Validate for AuditEventListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/action", self.action.as_deref(), 200);
        issues
    }
}

/// Cursor page of audit events.
pub type AuditEventPage = CursorPage<AuditEventView>;

/// Liveness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LivenessStatus {
    /// Process serves HTTP.
    Ok,
}

/// Readiness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessStatus {
    /// All required dependencies are ready.
    Ready,
    /// One or more required dependencies are unavailable.
    NotReady,
}

/// Individual component readiness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComponentStatus {
    /// Component healthy.
    Ok,
    /// Component unavailable or misconfigured.
    Failing,
}

/// Readiness check details (no credentials or internal paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HealthChecks {
    /// Postgres connectivity.
    pub database: ComponentStatus,
    /// Migrations current.
    pub migrations: ComponentStatus,
    /// Artifact root writable/configured.
    pub artifact_store: ComponentStatus,
}

/// `GET /health/live` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HealthLiveResponse {
    /// Always `ok` when the process serves HTTP.
    pub status: LivenessStatus,
    /// Server version.
    pub version: String,
    /// Build commit if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_commit: Option<String>,
    /// Server time.
    pub server_time: Timestamp,
}

/// `GET /health/ready` 200 response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HealthReadyResponse {
    /// Readiness status.
    pub status: ReadinessStatus,
    /// Individual checks.
    pub checks: HealthChecks,
    /// Server time.
    pub server_time: Timestamp,
}

/// Readiness probe timeout query used by callers/tests.
pub const READINESS_NO_LEAK_NOTE: &str =
    "Readiness errors never include DATABASE_URL credentials, SQL or filesystem paths.";

// ---------------------------------------------------------------------------
// P7-01 observability read models: logs, snapshots, storage, alerts, versions
// ---------------------------------------------------------------------------

use crate::domain::{FailureClass, FailureReason, RunStatus};
use crate::ids::{LeaseId, RunId, TaskId, WorkerId};
use crate::metrics::{QueueHealthView, WorkerHealthSummaryView};
use crate::projects::ProjectStatus;
use crate::updates::WorkerStaleBuildView;
use crate::worker::{ToolchainInfo, WorkerCapabilities, WorkerDesiredState};

/// Default `GET /api/v1/ops/logs` page size.
pub const OPS_LOG_DEFAULT_LIMIT: u32 = 50;
/// Maximum `GET /api/v1/ops/logs` page size.
pub const OPS_LOG_MAX_LIMIT: u32 = 200;
/// Maximum characters retained in one log message.
pub const OPS_LOG_MAX_MESSAGE_CHARS: usize = 2048;
/// Maximum characters retained in one bounded extra log field value.
pub const OPS_LOG_MAX_FIELD_CHARS: usize = 512;
/// Maximum number of extra structured fields retained on one log entry.
pub const OPS_LOG_MAX_FIELDS: usize = 16;

/// Structured log severity levels supported by the Ops logs API.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsLogLevel {
    /// Trace-level event.
    Trace,
    /// Debug-level event.
    Debug,
    /// Informational event.
    Info,
    /// Warning event.
    Warn,
    /// Error-level event.
    Error,
}

impl OpsLogLevel {
    /// Every supported level in ascending severity order.
    pub const ALL: [Self; 5] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warn,
        Self::Error,
    ];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }

    /// Parses a `snake_case` wire level name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "trace" => Some(Self::Trace),
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "warn" => Some(Self::Warn),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

/// One redacted structured log entry stored in the bounded in-process ring buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsLogEntry {
    /// Monotonic process-local sequence assigned by the ring store (newest-first ordering key).
    pub seq: u64,
    /// Event timestamp.
    pub timestamp: Timestamp,
    /// Severity level.
    pub level: OpsLogLevel,
    /// Tracing target/module (redacted and bounded).
    pub target: String,
    /// Redacted and bounded log message.
    pub message: String,
    /// Request correlation id when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// Project id when the event is project-scoped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Redacted actor id/label when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    /// Redacted worker id/label when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    /// Redacted action name when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Redacted status value when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Operation latency in milliseconds when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    /// Remaining bounded, redacted structured fields.
    #[serde(default, skip_serializing_if = "Metadata::is_empty")]
    pub fields: Metadata,
}

impl Validate for OpsLogEntry {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        push_bounds(&mut issues, "/seq", self.seq, 1, u64::MAX);
        push_required_text(&mut issues, "/target", &self.target, 200);
        push_required_text(
            &mut issues,
            "/message",
            &self.message,
            OPS_LOG_MAX_MESSAGE_CHARS,
        );
        push_optional_text(&mut issues, "/request_id", self.request_id.as_deref(), 128);
        push_optional_text(&mut issues, "/actor_id", self.actor_id.as_deref(), 200);
        push_optional_text(&mut issues, "/worker_id", self.worker_id.as_deref(), 200);
        push_optional_text(&mut issues, "/action", self.action.as_deref(), 128);
        push_optional_text(&mut issues, "/status", self.status.as_deref(), 128);
        if self.fields.len() > OPS_LOG_MAX_FIELDS {
            issues.push(ValidationIssue::body(
                "/fields",
                "too_many_fields",
                format!("Must contain at most {OPS_LOG_MAX_FIELDS} fields."),
            ));
        }
        issues
    }
}

/// Retention/capacity metadata for the single-process in-process log ring buffer.
///
/// The ring is intentionally in-memory only: entries are lost on restart and are not shared
/// across multiple server instances. No unbounded database log table is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsLogRetentionView {
    /// Maximum retained entries.
    pub capacity_entries: u64,
    /// Maximum retained serialized bytes across entries.
    pub max_bytes: u64,
    /// Maximum age retained in milliseconds.
    pub retention_ms: u64,
    /// Entries currently stored.
    pub stored_entries: u64,
    /// Serialized bytes currently stored.
    pub stored_bytes: u64,
    /// Entries dropped so far because of capacity, byte or retention limits.
    pub dropped_entries: u64,
    /// Oldest retained entry timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_timestamp: Option<Timestamp>,
    /// Newest retained entry timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newest_timestamp: Option<Timestamp>,
    /// Always false for the in-process ring (entries do not survive restart).
    pub persistent: bool,
    /// Always true for the in-process ring (no multi-instance aggregation).
    pub single_process: bool,
}

/// Strict query parameters for `GET /api/v1/ops/logs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsLogListQuery {
    /// Exact severity level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<OpsLogLevel>,
    /// Target/module filter: exact match or dotted module prefix (`target::...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Exact request correlation id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// Exact project id filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Exact worker id/label filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    /// Exact actor id/label filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<String>,
    /// Case-insensitive bounded text query over message/target/action/status/ids.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    /// Only entries with `timestamp >= since`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Timestamp>,
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for OpsLogListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(
                &mut issues,
                "/limit",
                u64::from(limit),
                1,
                u64::from(OPS_LOG_MAX_LIMIT),
            );
        }
        push_optional_text(&mut issues, "/target", self.target.as_deref(), 200);
        push_optional_text(&mut issues, "/request_id", self.request_id.as_deref(), 128);
        push_optional_text(&mut issues, "/worker_id", self.worker_id.as_deref(), 128);
        push_optional_text(&mut issues, "/actor_id", self.actor_id.as_deref(), 128);
        push_optional_text(&mut issues, "/q", self.q.as_deref(), 200);
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Bounded page of redacted log entries plus ring retention metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsLogsView {
    /// Server time when the query was served.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Entries in newest-first sequence order.
    pub items: Vec<OpsLogEntry>,
    /// Opaque cursor for the next older page; present only when `has_more` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when older matching entries exist beyond this page.
    pub has_more: bool,
    /// Retention and capacity metadata for the in-process ring.
    pub retention: OpsLogRetentionView,
}

/// Safe configuration subset exposed to Ops admins (never credentials, DB URLs or host paths).
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsConfigSummaryView {
    /// True when the deterministic supervisor loop is enabled.
    pub supervisor_enabled: bool,
    /// Supervisor tick interval in milliseconds.
    pub supervisor_tick_interval_ms: u64,
    /// Supervisor idle fallback poll interval in milliseconds.
    pub supervisor_wake_fallback_ms: u64,
    /// Bounded deploy-wide drain timeout in milliseconds.
    pub deploy_drain_timeout_ms: u32,
    /// Optional base per-project supervisor capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supervisor_base_project_slots: Option<u32>,
    /// Worker heartbeat offline/stale threshold in milliseconds.
    pub worker_offline_after_ms: u64,
    /// Whether cookies carry `Secure` in this deployment.
    pub cookie_secure: bool,
    /// Explicit local-development insecure-cookie override flag.
    pub dev_insecure_cookies: bool,
    /// Whether `ATRIUM_PUBLIC_URL` is configured (the URL itself is not exposed).
    pub public_url_configured: bool,
    /// Configured `tracing` filter string.
    pub log_filter: String,
    /// In-process log ring capacity in entries.
    pub log_ring_capacity_entries: u64,
    /// In-process log ring maximum serialized bytes.
    pub log_ring_max_bytes: u64,
    /// In-process log ring retention in milliseconds.
    pub log_ring_retention_ms: u64,
    /// Default per-project artifact byte quota (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_project_quota_bytes: Option<u64>,
    /// Default per-project artifact count quota (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_project_quota_count: Option<u64>,
    /// Total artifact store byte quota (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_total_quota_bytes: Option<u64>,
    /// Total artifact store artifact count quota (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_total_quota_count: Option<u64>,
}

/// Runtime/build metadata for the server process at an explicit snapshot time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRuntimeView {
    /// Service binary name (`atrium-server`).
    pub service: String,
    /// Server crate/build version.
    pub version: String,
    /// Build commit injected at compile time when available; omitted honestly when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_commit: Option<String>,
    /// Configured expected worker build commit for stale-build reporting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_worker_commit: Option<String>,
    /// Highest applied database migration version when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migration_version: Option<u64>,
    /// Process start timestamp (wall clock recorded at startup).
    pub started_at: Timestamp,
    /// Uptime in milliseconds from `started_at` to the snapshot time (saturating at zero).
    pub uptime_ms: u64,
    /// Safe configuration subset.
    pub config: OpsConfigSummaryView,
}

/// Response for `GET /api/v1/ops/version`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsVersionView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Runtime/build metadata.
    pub runtime: OpsRuntimeView,
}

/// Authenticated readiness details for Ops (health endpoints stay minimal/public).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsReadinessView {
    /// Aggregate readiness status.
    pub status: ReadinessStatus,
    /// Individual component checks.
    pub checks: HealthChecks,
    /// Measured database round-trip latency in milliseconds when reachable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub db_latency_ms: Option<u64>,
    /// Highest applied migration version when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migration_version: Option<u64>,
    /// True when the artifact root passed its writable probe.
    pub artifact_root_writable: bool,
}

/// Effective quota limits (configured default overridden per project when set).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsQuotaView {
    /// Maximum non-purged bytes (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// Maximum non-purged artifact count (`None` = unlimited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_count: Option<u64>,
}

/// Artifact retention configuration summary (no filesystem paths).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRetentionConfigView {
    /// Soft-delete grace period before purge, in seconds.
    pub soft_delete_grace_seconds: u64,
    /// Purged tombstone retention, in seconds.
    pub tombstone_retention_seconds: u64,
    /// Default upload retention window, in seconds, when configured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_retention_seconds: Option<u64>,
    /// Maximum age for orphan temp upload cleanup, in seconds.
    pub orphan_temp_max_age_seconds: u64,
}

/// Safe artifact storage totals/quota summary (no paths, storage keys or secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsStorageSummaryView {
    /// True when the artifact root passed the writable probe.
    pub artifact_root_writable: bool,
    /// Total artifact metadata rows (including soft-deleted and purged tombstones).
    pub total_artifacts: u64,
    /// Active metadata rows (not soft-deleted, not purged).
    pub active_artifacts: u64,
    /// Soft-deleted metadata rows awaiting purge.
    pub soft_deleted_artifacts: u64,
    /// Purged metadata tombstones retained for audit.
    pub purged_artifacts: u64,
    /// Logical metadata bytes of non-purged artifacts.
    pub total_metadata_bytes: u64,
    /// Effective total store quota.
    pub total_quota: OpsQuotaView,
}

/// Backup/restore verification status derived from P4-01 `verify_backup` (safe counts only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsBackupVerificationView {
    /// Snapshot time at which verification ran.
    pub verified_at: Timestamp,
    /// True when every referenced blob verified with matching hash/size and no unsafe path.
    pub healthy: bool,
    /// Total metadata rows (including soft-deleted and purged tombstones).
    pub total_artifacts: u64,
    /// Active metadata rows.
    pub active_artifacts: u64,
    /// Soft-deleted metadata rows.
    pub soft_deleted_artifacts: u64,
    /// Purged metadata tombstones.
    pub purged_artifacts: u64,
    /// Logical metadata bytes of non-purged artifacts.
    pub total_metadata_bytes: u64,
    /// Distinct referenced blob keys.
    pub referenced_blobs: u64,
    /// Referenced blobs verified with matching size and SHA-256.
    pub verified_blobs: u64,
    /// Referenced blobs missing from disk.
    pub missing_blobs: u64,
    /// Referenced blobs with a hash mismatch.
    pub hash_mismatches: u64,
    /// Referenced blobs with a size mismatch.
    pub size_mismatches: u64,
    /// Referenced blob paths that were unsafe (symlink/escape).
    pub unsafe_blobs: u64,
    /// Regular blob files discovered under the canonical root.
    pub stored_blobs: u64,
    /// Total bytes of regular blob files under the canonical root.
    pub stored_bytes: u64,
    /// Stored blob files not referenced by metadata.
    pub orphan_blobs: u64,
    /// Total bytes of orphan blob files.
    pub orphan_bytes: u64,
    /// Temporary upload files present at verification time.
    pub temp_files: u64,
}

/// Per-project artifact storage usage and effective quota (top projects, bounded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsProjectStorageView {
    /// Project id.
    pub project_id: ProjectId,
    /// Project name (redacted and bounded).
    pub project_name: String,
    /// Non-purged artifact count.
    pub artifact_count: u64,
    /// Non-purged logical bytes.
    pub total_bytes: u64,
    /// Effective quota.
    pub quota: OpsQuotaView,
    /// Byte quota usage in integer basis points (10000 = 100%) when a byte limit exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_usage_bps: Option<u64>,
    /// Count quota usage in integer basis points when a count limit exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_usage_bps: Option<u64>,
    /// True when the project currently exceeds its byte or count quota.
    pub over_quota: bool,
}

/// Strict query parameters for `GET /api/v1/ops/storage`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsStorageQuery {
    /// Maximum top projects returned (default 20, max 100).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

impl Validate for OpsStorageQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 100);
        }
        issues
    }
}

/// Response for `GET /api/v1/ops/storage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsStorageView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Storage totals/quota summary.
    pub summary: OpsStorageSummaryView,
    /// Retention configuration summary.
    pub retention: OpsRetentionConfigView,
    /// Last recorded `artifact.cleanup` audit timestamp when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_cleanup_at: Option<Timestamp>,
    /// Top projects ordered by non-purged bytes descending, then project id.
    #[serde(default)]
    pub projects: Vec<OpsProjectStorageView>,
    /// Backup/restore verification status from the P4-01 verifier.
    pub backup_verification: OpsBackupVerificationView,
}

/// Recent-failure window used by the runs snapshot and failed-rate alert (24 hours).
pub const OPS_RECENT_FAILED_WINDOW_MS: u64 = 86_400_000;
/// Documented stuck-run predicate shared with P2-01 recovery and P3-08 queue health.
pub const OPS_STUCK_RUN_CRITERIA: &str = "A run in `starting` or `running` status with no `worker_commands` row for the run in `claimed`/`running` status whose `lease_expires_at` is after the snapshot time.";

/// Run category filter for `GET /api/v1/ops/runs`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsRunCategory {
    /// Runs in `starting` or `running`.
    Active,
    /// Active runs without a valid unexpired command lease.
    Stuck,
    /// Runs in `waiting_for_approval`.
    AwaitingReview,
    /// Failed runs finished/updated within the recent-failure window.
    RecentFailed,
}

impl OpsRunCategory {
    /// Every supported category.
    pub const ALL: [Self; 4] = [
        Self::Active,
        Self::Stuck,
        Self::AwaitingReview,
        Self::RecentFailed,
    ];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Stuck => "stuck",
            Self::AwaitingReview => "awaiting_review",
            Self::RecentFailed => "recent_failed",
        }
    }

    /// Parses a `snake_case` category name.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "stuck" => Some(Self::Stuck),
            "awaiting_review" => Some(Self::AwaitingReview),
            "recent_failed" => Some(Self::RecentFailed),
            _ => None,
        }
    }
}

/// Strict query parameters for `GET /api/v1/ops/runs`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpsRunListQuery {
    /// Optional run category filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<OpsRunCategory>,
    /// Optional owning project filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// Page size (default 50, max 200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// Opaque cursor returned by a previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

impl Validate for OpsRunListQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let Some(limit) = self.limit {
            push_bounds(&mut issues, "/limit", u64::from(limit), 1, 200);
        }
        push_optional_text(&mut issues, "/cursor", self.cursor.as_deref(), 512);
        issues
    }
}

/// Run counts for Ops overview and runs snapshot (same snapshot transaction).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRunSummaryView {
    /// Active runs (`starting` or `running`).
    pub active: u64,
    /// Active runs without a valid unexpired command lease (stuck criteria).
    pub stuck: u64,
    /// Runs waiting for approval.
    pub awaiting_review: u64,
    /// Failed runs finished/updated within `recent_failed_window_ms`.
    pub recent_failed: u64,
    /// Recent-failure recency window used for `recent_failed`, in milliseconds.
    pub recent_failed_window_ms: u64,
    /// Claimed/running commands whose lease expiry is at or before the snapshot time.
    pub expired_leases: u64,
}

/// Bounded safe run summary row for Ops monitoring (no prompts, bodies or secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRunView {
    /// Run id.
    pub run_id: RunId,
    /// Owning task id.
    pub task_id: TaskId,
    /// Task title (redacted and bounded).
    pub task_title: String,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Project name (redacted and bounded).
    pub project_name: String,
    /// Run status.
    pub status: RunStatus,
    /// Failure classification when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_class: Option<FailureClass>,
    /// Failure reason when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<FailureReason>,
    /// Sequential attempt number.
    pub attempt_number: u32,
    /// Worker id when assigned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<WorkerId>,
    /// Worker display name (redacted and bounded) when assigned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_name: Option<String>,
    /// Worker last heartbeat timestamp when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_last_heartbeat_at: Option<Timestamp>,
    /// Age of the worker last heartbeat in milliseconds at the snapshot time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_heartbeat_age_ms: Option<u64>,
    /// Active command lease id when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_id: Option<LeaseId>,
    /// Active lease claim timestamp when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_claimed_at: Option<Timestamp>,
    /// Active lease expiry timestamp when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_expires_at: Option<Timestamp>,
    /// Age since the lease was claimed, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_age_ms: Option<u64>,
    /// True when the active lease expiry is at or before the snapshot time.
    pub lease_expired: bool,
    /// True when the run meets the documented stuck-run criteria.
    pub stuck: bool,
    /// True when the run is in `waiting_for_approval`.
    pub awaiting_review: bool,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Start timestamp when started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Timestamp>,
    /// Finish timestamp when finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    /// Latest run event timestamp when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_event_at: Option<Timestamp>,
    /// Latest run event type when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_event_type: Option<String>,
    /// Redacted bounded summary extracted from safe latest-event fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_event_summary: Option<String>,
}

/// Response for `GET /api/v1/ops/runs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsRunsView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Run summary counts for the selected project scope and snapshot time.
    pub summary: OpsRunSummaryView,
    /// Documented stuck-run criteria for operators/UI.
    pub stuck_criteria: String,
    /// Runs ordered newest-first by `(created_at, id)`.
    #[serde(default)]
    pub items: Vec<OpsRunView>,
    /// Opaque cursor for the next older page; present only when `has_more` is true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more runs exist beyond this page.
    pub has_more: bool,
}

/// Safe project reference for worker allowlists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsProjectAllowlistView {
    /// Project id.
    pub project_id: ProjectId,
    /// Project name (redacted and bounded).
    pub name: String,
    /// Project lifecycle status.
    pub status: ProjectStatus,
}

/// Detailed safe worker view for `GET /api/v1/ops/workers/{worker_id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsWorkerDetailView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Configured expected worker build commit, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_commit: Option<String>,
    /// Shared worker health row fields.
    #[serde(flatten)]
    pub health: crate::metrics::WorkerHealthView,
    /// Advertised worker protocol major version.
    pub protocol_version: u32,
    /// Desired state that the server heartbeat path would report at `as_of`.
    pub desired_state: WorkerDesiredState,
    /// Active update job, including jobs outside the recent updates list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_update_job_id: Option<String>,
    /// Snapshot of recovery prerequisites. The write requires separate authorization and rechecks.
    #[serde(default)]
    pub update_recovery_available: bool,
    /// Redacted advertised worker capabilities when stored/parseable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<WorkerCapabilities>,
    /// Advertised toolchains (redacted and bounded).
    #[serde(default)]
    pub toolchains: Vec<ToolchainInfo>,
    /// Advertised capacity labels (redacted and bounded).
    #[serde(default)]
    pub capacity_labels: Vec<String>,
    /// Effective capability/team tags used for task/role routing.
    #[serde(default)]
    pub capability_tags: Vec<String>,
    /// Project allowlist from the bound agent token, sorted by project id.
    #[serde(default)]
    pub project_allowlist: Vec<OpsProjectAllowlistView>,
    /// Persisted P3-09 stale-build/stale-renderer evaluation when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_status: Option<WorkerStaleBuildView>,
}

/// Alert evaluation state/severity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAlertState {
    /// Measured value is below warning threshold.
    Normal,
    /// Measured value meets/exceeds the warning threshold.
    Warning,
    /// Measured value meets/exceeds the critical threshold.
    Critical,
}

impl OpsAlertState {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Warning => "warning",
            Self::Critical => "critical",
        }
    }

    /// Parses a `snake_case` alert state.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "normal" => Some(Self::Normal),
            "warning" => Some(Self::Warning),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

/// Deterministic alert kinds evaluated by P7-01 (observability only; no automation gates).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAlertKind {
    /// Non-revoked offline/stale-heartbeat worker count.
    WorkersOffline,
    /// Non-revoked workers reporting stale build.
    WorkersStaleBuild,
    /// Queued command count.
    QueueBacklog,
    /// Age of the oldest queued command in milliseconds.
    QueueOldestAge,
    /// Runs matching the documented stuck-run criteria.
    StuckRuns,
    /// Failed run rate over a bounded recent window in basis points.
    FailedRate,
    /// Database/readiness probe failure (boolean 0/1).
    DatabaseNotReady,
    /// Artifact root writable probe failure (boolean 0/1).
    ArtifactRootUnwritable,
    /// Highest project artifact quota usage in basis points.
    ArtifactQuotaUsage,
}

impl OpsAlertKind {
    /// Every alert kind in deterministic evaluation order.
    pub const ALL: [Self; 9] = [
        Self::WorkersOffline,
        Self::WorkersStaleBuild,
        Self::QueueBacklog,
        Self::QueueOldestAge,
        Self::StuckRuns,
        Self::FailedRate,
        Self::DatabaseNotReady,
        Self::ArtifactRootUnwritable,
        Self::ArtifactQuotaUsage,
    ];

    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkersOffline => "workers_offline",
            Self::WorkersStaleBuild => "workers_stale_build",
            Self::QueueBacklog => "queue_backlog",
            Self::QueueOldestAge => "queue_oldest_age",
            Self::StuckRuns => "stuck_runs",
            Self::FailedRate => "failed_rate",
            Self::DatabaseNotReady => "database_not_ready",
            Self::ArtifactRootUnwritable => "artifact_root_unwritable",
            Self::ArtifactQuotaUsage => "artifact_quota_usage",
        }
    }

    /// Parses a `snake_case` alert kind.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

/// Unit for an alert's measured and threshold values.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum OpsAlertUnit {
    /// Count of items/workers/commands/runs.
    Count,
    /// Duration in milliseconds.
    Milliseconds,
    /// Ratio in integer basis points (`10000` = 100%).
    BasisPoints,
    /// Boolean encoded as `0` (false/healthy) or `1` (true/failing).
    Boolean,
}

/// One deterministic alert finding with stable state transition timestamps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAlertView {
    /// Alert kind.
    pub kind: OpsAlertKind,
    /// Evaluated state.
    pub state: OpsAlertState,
    /// Measured value in `unit`.
    pub measured_value: u64,
    /// Unit for measured/threshold values.
    pub unit: OpsAlertUnit,
    /// Warning threshold when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning_threshold: Option<u64>,
    /// Critical threshold when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub critical_threshold: Option<u64>,
    /// Fixed safe English description of the alert.
    pub description: String,
    /// When the current state started.
    pub since: Timestamp,
    /// When the state last changed (same as `since` initially; unchanged while state is stable).
    pub last_changed: Timestamp,
    /// Explicit evaluation timestamp for this response.
    pub evaluated_at: Timestamp,
}

/// Aggregate alert state counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAlertSummaryView {
    /// Number of normal alerts.
    pub normal: u64,
    /// Number of warning alerts.
    pub warning: u64,
    /// Number of critical alerts.
    pub critical: u64,
    /// Total evaluated alerts.
    pub total: u64,
    /// Highest evaluated state (`normal` when all normal).
    pub highest: OpsAlertState,
}

impl OpsAlertSummaryView {
    /// True when `total` equals the sum of state counters.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.normal
            .saturating_add(self.warning)
            .saturating_add(self.critical)
            == self.total
    }
}

/// Response for `GET /api/v1/ops/alerts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsAlertsView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Evaluated alerts in deterministic kind order.
    pub items: Vec<OpsAlertView>,
    /// Aggregate state counts.
    pub summary: OpsAlertSummaryView,
}

/// Active temporary externalist boost/agent summary for the Ops office overview.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsTemporaryBoostSummaryView {
    /// Active unexpired temporary externalist boosts across projects.
    pub active_boosts: u64,
    /// Active temporary externalist agents belonging to active boosts.
    pub active_agents: u64,
}

/// Response for `GET /api/v1/ops/overview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsOverviewView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Runtime/build/version information.
    pub runtime: OpsRuntimeView,
    /// Authenticated readiness details.
    pub readiness: OpsReadinessView,
    /// Worker health summary from P3-08 read models.
    pub workers: WorkerHealthSummaryView,
    /// Global queue/lease health from P3-08 read models.
    pub queue: QueueHealthView,
    /// Current run summary at the snapshot time.
    pub runs: OpsRunSummaryView,
    /// Storage totals/quota summary.
    pub storage: OpsStorageSummaryView,
    /// Alert state summary from the deterministic evaluator.
    pub alerts: OpsAlertSummaryView,
    /// Active temporary externalist boost/agent indicator.
    pub temporary_boosts: OpsTemporaryBoostSummaryView,
}

#[cfg(test)]
mod observability_contract_tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn ops_observability_queries_are_strict_and_validated() {
        assert!(
            serde_json::from_str::<OpsLogListQuery>(r#"{"level":"info","extra":true}"#).is_err()
        );
        assert!(
            serde_json::from_str::<OpsRunListQuery>(r#"{"category":"active","extra":1}"#).is_err()
        );
        assert!(serde_json::from_str::<OpsStorageQuery>(r#"{"limit":10,"extra":1}"#).is_err());

        let valid_logs = OpsLogListQuery {
            level: Some(OpsLogLevel::Warn),
            target: Some("atrium_server::auth".to_owned()),
            request_id: Some("req-1".to_owned()),
            project_id: None,
            worker_id: None,
            actor_id: None,
            q: Some("login".to_owned()),
            since: Some(Timestamp::parse("2026-12-15T12:00:00.000Z").expect("ts")),
            limit: Some(OPS_LOG_DEFAULT_LIMIT),
            cursor: None,
        };
        assert!(valid_logs.validate().is_ok());
        assert!(valid_logs.clone().cursor.is_none());

        let invalid_logs = OpsLogListQuery {
            limit: Some(0),
            q: Some("q".repeat(201)),
            ..OpsLogListQuery::default()
        };
        let issues = invalid_logs.validate().expect_err("invalid");
        assert!(issues.iter().any(|issue| issue.path == "/limit"));
        assert!(issues.iter().any(|issue| issue.path == "/q"));

        assert!(
            OpsRunListQuery {
                limit: Some(200),
                ..OpsRunListQuery::default()
            }
            .validate()
            .is_ok()
        );
        assert!(
            OpsRunListQuery {
                limit: Some(201),
                ..OpsRunListQuery::default()
            }
            .validate()
            .is_err()
        );
        let storage_issues = OpsStorageQuery { limit: Some(101) }
            .validate()
            .expect_err("too many");
        assert_eq!(storage_issues[0].path, "/limit");
        assert!(OpsStorageQuery { limit: Some(100) }.validate().is_ok());
    }

    #[test]
    fn ops_observability_dto_fixtures_roundtrip_and_generate_schema() {
        let logs_json = serde_json::json!({
            "server_time": "2026-12-15T12:35:00.000Z",
            "as_of": "2026-12-15T12:35:00.000Z",
            "items": [{
                "seq": 1,
                "timestamp": "2026-12-15T12:34:59.000Z",
                "level": "info",
                "target": "atrium_server::http",
                "message": "http request completed",
                "request_id": "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e01",
                "project_id": null,
                "actor_id": null,
                "worker_id": null,
                "action": "http.request",
                "status": "200",
                "latency_ms": 7,
                "fields": {"method": "GET"}
            }],
            "next_cursor": "cursor-1",
            "has_more": true,
            "retention": {
                "capacity_entries": 2000,
                "max_bytes": 1_048_576,
                "retention_ms": 3_600_000,
                "stored_entries": 1,
                "stored_bytes": 256,
                "dropped_entries": 0,
                "persistent": false,
                "single_process": true
            }
        });
        let logs: OpsLogsView = serde_json::from_value(logs_json.clone()).expect("logs fixture");
        let logs_roundtrip: OpsLogsView =
            serde_json::from_value(serde_json::to_value(&logs).expect("serialize"))
                .expect("deserialize");
        assert_eq!(logs, logs_roundtrip);
        assert!(logs.items[0].validate().is_ok());
        assert_eq!(
            logs.items[0].fields.get("method").and_then(Value::as_str),
            Some("GET")
        );

        let alerts_json = serde_json::json!({
            "server_time": "2026-12-15T12:35:00.000Z",
            "as_of": "2026-12-15T12:35:00.000Z",
            "items": [{
                "kind": "queue_oldest_age",
                "state": "warning",
                "measured_value": 900_000,
                "unit": "milliseconds",
                "warning_threshold": 300_000,
                "critical_threshold": 1_800_000,
                "description": "Age of the oldest queued worker command in milliseconds.",
                "since": "2026-12-15T12:35:00.000Z",
                "last_changed": "2026-12-15T12:35:00.000Z",
                "evaluated_at": "2026-12-15T12:35:00.000Z"
            }],
            "summary": {
                "normal": 8,
                "warning": 1,
                "critical": 0,
                "total": 9,
                "highest": "warning"
            }
        });
        let alerts: OpsAlertsView = serde_json::from_value(alerts_json).expect("alerts fixture");
        assert!(alerts.summary.is_consistent());
        let alerts_roundtrip: OpsAlertsView =
            serde_json::from_value(serde_json::to_value(&alerts).expect("serialize"))
                .expect("deserialize");
        assert_eq!(alerts, alerts_roundtrip);
        assert_eq!(alerts.items[0].kind, OpsAlertKind::QueueOldestAge);
        assert_eq!(alerts.items[0].state, OpsAlertState::Warning);

        let _ = serde_json::to_value(schemars::schema_for!(OpsLogEntry)).expect("log schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsLogsView)).expect("logs schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsLogListQuery))
            .expect("logs query schema");
        let _ =
            serde_json::to_value(schemars::schema_for!(OpsVersionView)).expect("version schema");
        let _ =
            serde_json::to_value(schemars::schema_for!(OpsOverviewView)).expect("overview schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsRunsView)).expect("runs schema");
        let _ =
            serde_json::to_value(schemars::schema_for!(OpsStorageView)).expect("storage schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsAlertsView)).expect("alerts schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsWorkerDetailView))
            .expect("worker detail schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsRunListQuery))
            .expect("runs query schema");
        let _ = serde_json::to_value(schemars::schema_for!(OpsStorageQuery))
            .expect("storage query schema");
        let _ =
            serde_json::to_value(schemars::schema_for!(OpsAlertKind)).expect("alert kind schema");
        let _ = OpsRunCategory::ALL;
        let _ = OpsLogLevel::ALL;
        let _ = OpsAlertUnit::Count;
    }
}
