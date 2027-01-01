//! Additive wire contracts for project metrics and Ops worker/queue health snapshots (P3-08).
//!
//! All metric DTOs are read-only response models. Time windows are UTC half-open intervals
//! `[from, to)` (inclusive lower bound, exclusive upper bound); bucket boundaries are aligned to
//! UTC hour or UTC day boundaries. Money is always integer `cost_micros` sourced from the P3-04
//! spend ledger; no floating-point money appears on the wire. Query objects are strict
//! (`deny_unknown_fields`) and validated through [`Validate`].
//!
//! `MetricsQuery` is the shared filter surface for `GET /api/v1/projects/{project_id}/metrics`
//! and `GET /api/v1/ops/metrics`. Responses are open enums/lists per `docs/CONTRACTS.md` §5.2;
//! unknown client-side fields are ignored on responses and rejected on requests.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::domain::FailureReason;
use crate::ids::{CommandId, ProjectId, TeamId, WorkerId};
use crate::ops::ProjectLoopState;
use crate::projects::ProjectStatus;
use crate::time::Timestamp;
use crate::validation::{Validate, ValidationIssue};
use crate::worker::WorkerViewStatus;

/// Maximum number of UTC buckets allowed in one metrics window query.
pub const MAX_METRICS_BUCKETS: u32 = 1_000;
/// Default number of hourly buckets when `from`/`to` are omitted.
pub const DEFAULT_HOURLY_BUCKETS: u32 = 24;
/// Default number of daily buckets when `from`/`to` are omitted.
pub const DEFAULT_DAILY_BUCKETS: u32 = 7;

/// Milliseconds in one UTC hour bucket.
pub const HOUR_BUCKET_MS: i64 = 3_600_000;
/// Milliseconds in one UTC day bucket.
pub const DAY_BUCKET_MS: i64 = 86_400_000;

/// Supported UTC aggregation bucket sizes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MetricsBucket {
    /// UTC calendar hour bucket `[HH:00:00.000, (HH+1):00:00.000)`.
    Hour,
    /// UTC calendar day bucket `[00:00:00.000, next 00:00:00.000)`.
    Day,
}

impl MetricsBucket {
    /// Every supported bucket in deterministic order.
    pub const ALL: [Self; 2] = [Self::Hour, Self::Day];

    /// Returns the stable lowercase wire/query name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
        }
    }

    /// Returns the bucket width in integer milliseconds.
    #[must_use]
    pub const fn step_ms(self) -> i64 {
        match self {
            Self::Hour => HOUR_BUCKET_MS,
            Self::Day => DAY_BUCKET_MS,
        }
    }

    /// Returns the default number of buckets used when the query omits the window bounds.
    #[must_use]
    pub const fn default_bucket_count(self) -> u32 {
        match self {
            Self::Hour => DEFAULT_HOURLY_BUCKETS,
            Self::Day => DEFAULT_DAILY_BUCKETS,
        }
    }
}

/// Resolved UTC half-open metrics window and bucket size, echoed in every metrics response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MetricsWindow {
    /// Inclusive lower bound (`from <= timestamp`).
    pub from: Timestamp,
    /// Exclusive upper bound (`timestamp < to`).
    pub to: Timestamp,
    /// UTC bucket size used for throughput and cost series.
    pub bucket: MetricsBucket,
}

/// Strict query parameters for metrics endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricsQuery {
    /// Inclusive window start (UTC RFC 3339 millisecond timestamp). Defaults to a bounded window
    /// ending at the current bucket boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Timestamp>,
    /// Exclusive window end (UTC RFC 3339 millisecond timestamp). Defaults to the end of the
    /// current UTC bucket (aligned bucket boundary).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Timestamp>,
    /// UTC bucket size (`hour` or `day`); defaults to `hour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket: Option<MetricsBucket>,
    /// Optional team scope filter for project metrics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<TeamId>,
}

impl Validate for MetricsQuery {
    fn validation_issues(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        if let (Some(from), Some(to)) = (self.from, self.to)
            && from >= to
        {
            issues.push(ValidationIssue::query(
                "/to",
                "invalid_range",
                "`to` must be greater than `from`.",
            ));
        }
        issues
    }
}

/// Run lifecycle status counts in the resolved window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunStatusCountsView {
    /// Runs in `starting`.
    pub starting: u64,
    /// Runs in `running`.
    pub running: u64,
    /// Runs in `waiting_for_approval`.
    pub waiting_for_approval: u64,
    /// Runs in `succeeded`.
    pub succeeded: u64,
    /// Runs in `failed`.
    pub failed: u64,
    /// Runs in `cancelled`.
    pub cancelled: u64,
    /// Sum of every run status bucket.
    pub total: u64,
}

impl RunStatusCountsView {
    /// True when `total` equals the sum of the status counters.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.starting
            .saturating_add(self.running)
            .saturating_add(self.waiting_for_approval)
            .saturating_add(self.succeeded)
            .saturating_add(self.failed)
            .saturating_add(self.cancelled)
            == self.total
    }
}

/// Verify outcome counts for runs in the resolved window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VerifyMetricsView {
    /// Runs with `verify_exit_code = 0` and no recorded verification timeout.
    pub passed: u64,
    /// Runs with a nonzero `verify_exit_code` or a verification timeout in the latest stored task receipt.
    pub failed: u64,
    /// Runs with neither a recorded verification exit code nor a verification timeout.
    pub not_run: u64,
    /// Sum of `passed`, `failed` and `not_run`.
    pub total: u64,
}

/// Run duration aggregates in integer milliseconds for started/finished runs in the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunDurationMetricsView {
    /// Runs with `started_at` recorded.
    pub started_runs: u64,
    /// Runs with `finished_at` recorded.
    pub finished_runs: u64,
    /// Runs with both valid `started_at`/`finished_at` timestamps and `finished_at >= started_at`.
    pub timed_runs: u64,
    /// Sum of durations over `timed_runs` (milliseconds, overflow-safe saturating sum).
    pub total_ms: u64,
    /// Integer average duration over `timed_runs` (0 when none).
    pub average_ms: u64,
    /// Maximum duration over `timed_runs` (0 when none).
    pub max_ms: u64,
}

/// Run counts, retries, verify outcomes, durations and merge/complete counts in one window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunMetricsView {
    /// Total run attempts whose `created_at` falls in `[from, to)`.
    pub total_runs: u64,
    /// Distinct tasks owning the in-window runs.
    pub tasks_with_runs: u64,
    /// Status breakdown of the in-window runs.
    pub by_status: RunStatusCountsView,
    /// Runs in an active non-terminal status (`starting`, `running`, `waiting_for_approval`).
    pub active_runs: u64,
    /// Run attempts with `attempt_number > 1` (honest retry count).
    pub retry_runs: u64,
    /// Highest `attempt_number` among the in-window runs (0 when empty).
    pub max_attempt_number: u32,
    /// Verify pass/fail/not-run counts.
    pub verify: VerifyMetricsView,
    /// Started/finished counts and duration aggregates.
    pub durations: RunDurationMetricsView,
    /// Terminal runs (`succeeded + failed + cancelled`).
    pub completed_runs: u64,
    /// Runs with a recorded `merge_commit`.
    pub merged_runs: u64,
}

/// Task lifecycle status counts from the current snapshot (not window-filtered).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskStatusCountsView {
    /// Tasks in `backlog`.
    pub backlog: u64,
    /// Tasks in `ready`.
    pub ready: u64,
    /// Tasks in `running`.
    pub running: u64,
    /// Tasks in `review`.
    pub review: u64,
    /// Tasks in `done`.
    pub done: u64,
    /// Tasks in `blocked`.
    pub blocked: u64,
    /// Tasks in `cancelled`.
    pub cancelled: u64,
    /// Sum of every task status bucket.
    pub total: u64,
}

impl TaskStatusCountsView {
    /// True when `total` equals the sum of the status counters.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.backlog
            .saturating_add(self.ready)
            .saturating_add(self.running)
            .saturating_add(self.review)
            .saturating_add(self.done)
            .saturating_add(self.blocked)
            .saturating_add(self.cancelled)
            == self.total
    }
}

/// Current task snapshot counters: status breakdown, attention and attempt counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskMetricsView {
    /// Total tasks in scope (project or global snapshot).
    pub total_tasks: u64,
    /// Task status breakdown.
    pub by_status: TaskStatusCountsView,
    /// Tasks in `blocked` (same value as `by_status.blocked`).
    pub blocked_tasks: u64,
    /// Tasks flagged by the Board attention rules, counted once before pagination.
    pub needs_attention_tasks: u64,
    /// Tasks with `same_signature_streak > 1` (repeated identical review/failure signature).
    pub repeated_failure_tasks: u64,
    /// Tasks with a recorded `last_feedback_signature`.
    pub tasks_with_feedback_signature: u64,
    /// Tasks with `attempts_used > 0`.
    pub tasks_with_agent_attempts: u64,
    /// Tasks with `infra_attempts > 0`.
    pub tasks_with_infra_attempts: u64,
    /// Sum of `tasks.attempts_used` (agent attempts spent).
    pub agent_attempts_total: u64,
    /// Sum of `tasks.infra_attempts` (infrastructure attempts spent).
    pub infra_attempts_total: u64,
}

/// One stored failure reason with its classified run count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailureReasonCountView {
    /// Typed stored failure reason.
    pub reason: FailureReason,
    /// Number of runs with this stored failure reason in the window.
    pub count: u64,
}

/// Failure classification split from stored `runs.failure_class` values in the window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FailureMetricsView {
    /// Runs with any recorded failure class.
    pub classified_failures: u64,
    /// Stored class `infrastructure`.
    pub infrastructure: u64,
    /// Stored class `task_attributable`.
    pub task_attributable: u64,
    /// Stored class `review_rejection`.
    pub review_rejection: u64,
    /// Stored class `configuration`.
    pub configuration: u64,
    /// Every non-infrastructure class (`task_attributable + review_rejection + configuration`).
    pub non_infrastructure: u64,
    /// Stored failure reasons and counts, sorted deterministically by reason.
    #[serde(default)]
    pub by_reason: Vec<FailureReasonCountView>,
}

/// Review decision counts joined to the project's runs in the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewMetricsView {
    /// Total review decisions in the window.
    pub total_decisions: u64,
    /// Decisions with verdict `approve`.
    pub approve: u64,
    /// Decisions with verdict `reject`.
    pub reject: u64,
    /// Decisions with verdict `request_changes`.
    pub request_changes: u64,
    /// Decisions with source `reviewer_agent`.
    pub reviewer_agent: u64,
    /// Decisions with source `human`.
    pub human: u64,
    /// Decisions with source `system`.
    pub system: u64,
    /// Decisions carrying a feedback signature.
    pub with_feedback_signature: u64,
    /// Distinct non-null feedback signatures.
    pub distinct_feedback_signatures: u64,
}

/// Design Studio activity and decision counts in the resolved window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DesignMetricsView {
    /// Design studies created in the window.
    pub studies_total: u64,
    /// Studies in `draft`.
    pub studies_draft: u64,
    /// Studies in `brief_ready`.
    pub studies_brief_ready: u64,
    /// Studies in `rendering`.
    pub studies_rendering: u64,
    /// Studies awaiting a human decision.
    pub studies_awaiting_decision: u64,
    /// Studies approved.
    pub studies_approved: u64,
    /// Studies rejected.
    pub studies_rejected: u64,
    /// Design variants created in the window.
    pub variants_total: u64,
    /// Variants with status `ready`.
    pub variants_ready: u64,
    /// Variants approved by a human.
    pub variants_approved: u64,
    /// Variants rejected by a human.
    pub variants_rejected: u64,
    /// Human design decisions in the window.
    pub decisions_total: u64,
    /// `approve_brief` decisions.
    pub approve_brief: u64,
    /// `approve_variant` decisions.
    pub approve_variant: u64,
    /// `reject_variant` decisions.
    pub reject_variant: u64,
    /// `request_revision` decisions.
    pub request_revision: u64,
    /// Render jobs created in the window.
    pub render_jobs_total: u64,
    /// Render jobs in `queued` or `running`.
    pub render_jobs_active: u64,
    /// Render jobs in `succeeded`.
    pub render_jobs_succeeded: u64,
    /// Render jobs in `failed`.
    pub render_jobs_failed: u64,
    /// Render jobs in `cancelled`.
    pub render_jobs_cancelled: u64,
}

/// One UTC throughput bucket with zero-initialized counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThroughputBucketView {
    /// Inclusive bucket start (UTC aligned).
    pub bucket_start: Timestamp,
    /// Exclusive bucket end (UTC aligned).
    pub bucket_end: Timestamp,
    /// Runs whose `started_at` falls in this bucket (and window).
    pub runs_started: u64,
    /// Runs whose `finished_at` falls in this bucket (and window).
    pub runs_finished: u64,
    /// Finished runs with status `succeeded`.
    pub runs_succeeded: u64,
    /// Finished runs with status `failed`.
    pub runs_failed: u64,
    /// Finished runs with status `cancelled`.
    pub runs_cancelled: u64,
}

/// One UTC ledger-cost bucket with zero-initialized counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CostBucketView {
    /// Inclusive bucket start (UTC aligned).
    pub bucket_start: Timestamp,
    /// Exclusive bucket end (UTC aligned).
    pub bucket_end: Timestamp,
    /// Spend ledger entries whose `occurred_at` falls in this bucket (and window).
    pub entries: u64,
    /// Sum of recorded `cost_micros` (unknown rows contribute zero and are counted separately).
    pub cost_micros: u64,
    /// Sum of recorded input tokens.
    pub tokens_in: u64,
    /// Sum of recorded output tokens.
    pub tokens_out: u64,
    /// `tokens_in + tokens_out` (overflow-safe saturating sum).
    pub total_tokens: u64,
    /// Entries with `cost_known = true`.
    pub known_cost_entries: u64,
    /// Entries with `cost_known = false` (missing/unknown provider cost).
    pub unknown_cost_entries: u64,
    /// Entries with `tokens_known = true`.
    pub known_token_entries: u64,
    /// Entries with `tokens_known = false` (missing/unknown token counts).
    pub unknown_token_entries: u64,
}

/// Canonical spend ledger totals and per-bucket series for the resolved window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CostMetricsView {
    /// Total ledger entries in the window.
    pub entries: u64,
    /// Total recorded cost in integer micro-units.
    pub cost_micros: u64,
    /// Total recorded input tokens.
    pub tokens_in: u64,
    /// Total recorded output tokens.
    pub tokens_out: u64,
    /// `tokens_in + tokens_out` (overflow-safe saturating sum).
    pub total_tokens: u64,
    /// Entries with `cost_known = true`.
    pub known_cost_entries: u64,
    /// Entries with `cost_known = false`.
    pub unknown_cost_entries: u64,
    /// Entries with `tokens_known = true`.
    pub known_token_entries: u64,
    /// Entries with `tokens_known = false`.
    pub unknown_token_entries: u64,
    /// Per-UTC-bucket series covering every bucket in the resolved window.
    #[serde(default)]
    pub by_bucket: Vec<CostBucketView>,
}

/// Project loop state and current work counters from the same snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectLoopSummaryView {
    /// Persisted loop state (`active`, `paused`, `draining`, `stopped`).
    pub state: ProjectLoopState,
    /// Optimistic concurrency revision of the loop row.
    pub revision: u64,
    /// Last loop update timestamp.
    pub updated_at: Timestamp,
    /// Tasks currently in `ready`.
    pub ready_tasks: u64,
    /// Tasks currently in `running`.
    pub running_tasks: u64,
    /// Tasks currently in `blocked`.
    pub blocked_tasks: u64,
    /// Tasks flagged by the Board attention rules, counted once before pagination.
    pub needs_attention_tasks: u64,
    /// `worker_commands` currently `queued`.
    pub queued_commands: u64,
    /// `worker_commands` currently `claimed` or `running`.
    pub active_commands: u64,
    /// Typed stop or pause reason, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<crate::ops::ProjectLoopStopReason>,
    /// Bounded human-readable stop/pause detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_detail: Option<String>,
    /// When the loop was stopped, if stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<Timestamp>,
    /// Optional wall-clock loop deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<Timestamp>,
}

/// Response for `GET /api/v1/projects/{project_id}/metrics`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectMetricsView {
    /// Owning project.
    pub project_id: ProjectId,
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time` for query-time SQL snapshots).
    pub as_of: Timestamp,
    /// Latest project event stream sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Resolved UTC window and bucket size used for windowed sections.
    pub window: MetricsWindow,
    /// Run counts, statuses, retries, verify outcomes, durations and merge/complete counts.
    pub runs: RunMetricsView,
    /// Per-UTC-bucket throughput series covering every bucket in the resolved window.
    pub throughput: Vec<ThroughputBucketView>,
    /// Current task snapshot counters (not window-filtered).
    pub tasks: TaskMetricsView,
    /// Failure classification split from stored run failure classes/reasons in the window.
    pub failures: FailureMetricsView,
    /// Review decision counts for the project in the window.
    pub reviews: ReviewMetricsView,
    /// Design Studio study, variant, render-job and human-decision counts in the window.
    pub design: DesignMetricsView,
    /// Canonical spend ledger totals and per-bucket series in the window.
    pub cost: CostMetricsView,
    /// Project loop summary from the same snapshot.
    pub loop_summary: ProjectLoopSummaryView,
}

/// Project metrics with the per-role breakdown returned by the HTTP endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ProjectMetricsResponse {
    /// Snapshot totals, independent of the role filter.
    #[serde(flatten)]
    pub snapshot: ProjectMetricsView,
    /// Per-role rows in role key order; empty when no role matches.
    pub role_metrics: Vec<RoleMetricsView>,
    /// Trimmed `role_key`, present only when requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String", default, length(min = 1, max = 64))]
    pub role_filter: Option<String>,
}

/// Per-role capacity, utilization, queue/run breakdown and hiring projection row.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RoleMetricsView {
    /// Role key (or `unassigned`).
    pub role_key: String,
    /// Capacity/utilization metrics.
    pub capacity: RoleCapacityMetricsView,
    /// Task queue status breakdown.
    pub queue: RoleQueueMetricsView,
    /// Windowed run status breakdown.
    pub runs: RoleRunMetricsView,
    /// Deterministic evidence-based hiring projection.
    pub hiring_projection: HiringProjectionView,
}

/// Per-role capacity and utilization snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RoleCapacityMetricsView {
    /// Enabled agents assigned to the role.
    pub active_agents: u64,
    /// Disabled agents assigned to the role.
    pub disabled_agents: u64,
    /// Active runs (`starting`, `running`, `waiting_for_approval`) for the role.
    pub active_runs: u64,
    /// Active runs divided by active agents (null when no active agents).
    #[schemars(schema_with = "nullable_utilization")]
    pub utilization_ratio: Option<f64>,
    /// Utilization percentage (null when no active agents).
    #[schemars(schema_with = "nullable_utilization")]
    pub utilization_percent: Option<f64>,
}

// Both keys are always serialized, including when there are no active agents.
fn nullable_utilization(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    generator.subschema_for::<Option<f64>>()
}

/// Per-role task queue breakdown.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RoleQueueMetricsView {
    /// Total non-deleted tasks.
    pub total: u64,
    /// Backlog tasks.
    pub backlog: u64,
    /// Ready tasks.
    pub ready: u64,
    /// Running tasks.
    pub running: u64,
    /// Review tasks.
    pub review: u64,
    /// Done tasks.
    pub done: u64,
    /// Blocked tasks.
    pub blocked: u64,
    /// Cancelled tasks.
    pub cancelled: u64,
    /// Ready tasks that still have attempts remaining.
    pub queue_depth: u64,
}

/// Per-role run breakdown in the resolved window.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RoleRunMetricsView {
    /// Runs created in the window.
    pub total: u64,
    /// Runs active in the window.
    pub active_in_window: u64,
    /// Succeeded runs in the window.
    pub succeeded: u64,
    /// Failed runs in the window.
    pub failed: u64,
    /// Cancelled runs in the window.
    pub cancelled: u64,
}

/// Deterministic hiring projection derived only from persisted counts.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HiringProjectionView {
    /// `hire` or `no_hire`.
    #[schemars(extend("enum" = ["hire", "no_hire"]))]
    pub recommendation: String,
    /// Human-readable deterministic rationale.
    pub rationale: String,
    /// Suggested extra agents for the role (0 when no hire is recommended).
    pub suggested_extra_agents: u32,
    /// Deterministic confidence label (`low`, `medium`, `high`).
    #[schemars(extend("enum" = ["low", "medium", "high"]))]
    pub confidence: String,
    /// Raw persisted counts backing the recommendation.
    pub evidence: HiringProjectionEvidence,
}

/// Raw persisted evidence for a hiring projection.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HiringProjectionEvidence {
    /// Ready tasks with attempts remaining.
    pub queue_depth: u64,
    /// Ready tasks for the role.
    pub ready_tasks: u64,
    /// Enabled agents assigned to the role.
    pub active_agents: u64,
    /// Active runs for the role.
    pub active_runs: u64,
    /// Succeeded runs in the window.
    pub runs_succeeded: u64,
    /// Failed runs in the window.
    pub runs_failed: u64,
}

/// Effective Ops worker health status (revoked and stale/offline take precedence).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WorkerHealthStatus {
    /// Fresh, non-revoked idle worker.
    Idle,
    /// Fresh, non-revoked busy worker.
    Busy,
    /// Fresh worker draining active leases.
    Draining,
    /// Fresh worker installing an update.
    Updating,
    /// Fresh worker reporting degraded health.
    Degraded,
    /// Stored offline or heartbeat older than the offline threshold.
    Offline,
    /// Worker registration was revoked.
    Revoked,
}

impl WorkerHealthStatus {
    /// Returns the stable `snake_case` wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Busy => "busy",
            Self::Draining => "draining",
            Self::Updating => "updating",
            Self::Degraded => "degraded",
            Self::Offline => "offline",
            Self::Revoked => "revoked",
        }
    }

    /// Maps the effective health status to the shared worker wire status.
    #[must_use]
    pub const fn worker_view_status(self) -> WorkerViewStatus {
        match self {
            Self::Idle | Self::Busy => WorkerViewStatus::Online,
            Self::Draining => WorkerViewStatus::Draining,
            Self::Updating => WorkerViewStatus::Updating,
            Self::Degraded => WorkerViewStatus::Degraded,
            Self::Offline => WorkerViewStatus::Offline,
            Self::Revoked => WorkerViewStatus::Revoked,
        }
    }
}

/// Safe per-worker health entry (no credentials, token hashes, capabilities or host paths).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerHealthView {
    /// Worker id.
    pub worker_id: WorkerId,
    /// Worker display name (redacted/bounded).
    pub name: String,
    /// Redacted/bounded local worker key when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_key: Option<String>,
    /// Worker build version.
    pub version: String,
    /// Worker build commit.
    pub build_commit: String,
    /// `OpenCode` version when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode_version: Option<String>,
    /// Platform label.
    pub platform: String,
    /// Architecture label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arch: Option<String>,
    /// Effective health status.
    pub status: WorkerHealthStatus,
    /// Shared worker wire status derived from `status`.
    pub wire_status: WorkerViewStatus,
    /// Stored stale-build flag reported by registration/heartbeat.
    pub stale_build: bool,
    /// Last recorded heartbeat timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_heartbeat_at: Option<Timestamp>,
    /// Age of the last heartbeat (or registration when never heartbeated) in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_heartbeat_age_ms: Option<u64>,
    /// Registration timestamp.
    pub registered_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
    /// Revocation timestamp when revoked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<Timestamp>,
    /// Effective reported capacity slots.
    pub capacity_slots: u64,
    /// Hardware-recommended capacity slots (falls back to `capacity_slots` when unreported).
    pub recommended_capacity_slots: u64,
    /// Effective reported heavy build/verify/render capacity slots.
    pub build_capacity_slots: u64,
    /// Desired server-side capacity override (applied on the worker's next heartbeat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity_override: Option<u32>,
    /// Desired server-side build-capacity override (applied on the worker's next heartbeat).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build_capacity_override: Option<u32>,
    /// Command slots used by this worker. Git checkouts run separately.
    pub used_slots: u64,
    /// Unexpired command and Git checkout leases owned by this worker.
    pub active_leases: u64,
}

/// Aggregate worker health counters derived from the same worker snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerHealthSummaryView {
    /// All registered worker rows.
    pub registered: u64,
    /// Fresh, non-revoked idle/busy workers (`online = idle + busy`).
    pub online: u64,
    /// Fresh idle workers.
    pub idle: u64,
    /// Fresh busy workers.
    pub busy: u64,
    /// Non-revoked offline or stale-heartbeat workers.
    pub offline: u64,
    /// Revoked workers.
    pub revoked: u64,
    /// Fresh degraded workers.
    pub degraded: u64,
    /// Fresh draining workers.
    pub draining: u64,
    /// Fresh updating workers.
    pub updating: u64,
    /// Non-revoked workers with the stored stale-build flag set.
    pub stale_build: u64,
    /// Sum of capacity slots across reachable (fresh, non-revoked) workers.
    pub total_capacity_slots: u64,
    /// Sum of command slots in use across all workers.
    pub used_slots: u64,
    /// Unexpired command and Git checkout leases across all workers.
    pub active_leases: u64,
}

impl WorkerHealthSummaryView {
    /// True when the dispatch status counters sum to `registered`.
    #[must_use]
    pub fn is_consistent(&self) -> bool {
        self.online
            .saturating_add(self.offline)
            .saturating_add(self.revoked)
            .saturating_add(self.degraded)
            .saturating_add(self.draining)
            .saturating_add(self.updating)
            == self.registered
    }
}

/// Response for `GET /api/v1/ops/workers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsWorkersView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Configured expected worker build commit, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_commit: Option<String>,
    /// Aggregate worker counters.
    pub summary: WorkerHealthSummaryView,
    /// Per-worker safe health entries ordered by worker id.
    pub workers: Vec<WorkerHealthView>,
}

/// Command status counts for the queue snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommandStatusCountsView {
    /// Commands waiting to be claimed.
    pub queued: u64,
    /// Commands in `claimed`.
    pub claimed: u64,
    /// Commands in `running`.
    pub running: u64,
    /// Commands in `completed`.
    pub completed: u64,
    /// Commands in `failed`.
    pub failed: u64,
    /// Commands in `cancelled`.
    pub cancelled: u64,
    /// Sum of every command status bucket.
    pub total: u64,
}

/// Project loop state counts across projects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LoopStateCountsView {
    /// Projects with loop `active`.
    pub active: u64,
    /// Projects with loop `paused`.
    pub paused: u64,
    /// Projects with loop `draining`.
    pub draining: u64,
    /// Projects with loop `stopped`.
    pub stopped: u64,
    /// Total project loops.
    pub total: u64,
}

/// Queue and lease health snapshot (global counts and age/stuck indicators).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueHealthView {
    /// Command status breakdown.
    pub commands: CommandStatusCountsView,
    /// Task status breakdown.
    pub tasks: TaskStatusCountsView,
    /// Active commands (`claimed`/`running`) whose lease expiry is after `as_of`.
    pub active_leases: u64,
    /// Active commands whose lease expiry is at or before `as_of` (expired, awaiting recovery).
    pub expired_leases: u64,
    /// Commands awaiting the recovery sweep (same condition as `expired_leases`).
    pub pending_recovery: u64,
    /// Age of the oldest queued command in milliseconds, when at least one command is queued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_queued_age_ms: Option<u64>,
    /// Creation timestamp of the oldest queued command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_queued_at: Option<Timestamp>,
    /// Id of the oldest queued command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oldest_queued_command_id: Option<CommandId>,
    /// Active runs (`starting`/`running`) without a valid unexpired active command lease.
    pub stuck_runs: u64,
    /// Project loop state counts.
    pub loops: LoopStateCountsView,
}

/// Per-project queue/loop summary used by Ops views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectQueueSummaryView {
    /// Project id.
    pub project_id: ProjectId,
    /// Project name (redacted/bounded).
    pub project_name: String,
    /// Project lifecycle status.
    pub project_status: ProjectStatus,
    /// Persisted loop state.
    pub loop_state: ProjectLoopState,
    /// Project loop concurrency revision.
    pub loop_revision: u64,
    /// Tasks currently ready.
    pub ready_tasks: u64,
    /// Tasks currently running.
    pub running_tasks: u64,
    /// Tasks currently blocked.
    pub blocked_tasks: u64,
    /// Tasks flagged by the Board attention rules, counted once before pagination.
    pub needs_attention_tasks: u64,
    /// Commands currently queued.
    pub queued_commands: u64,
    /// Commands currently claimed or running.
    pub active_commands: u64,
    /// Active runs (`starting`/`running`/`waiting_for_approval`).
    pub active_runs: u64,
    /// Typed loop stop or pause reason, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_stop_reason: Option<crate::ops::ProjectLoopStopReason>,
    /// Bounded human-readable loop stop/pause detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_stop_detail: Option<String>,
    /// When the loop was stopped, if stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_stopped_at: Option<Timestamp>,
    /// Optional wall-clock loop deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_deadline_at: Option<Timestamp>,
}

/// Response for `GET /api/v1/ops/queue`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsQueueView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Global queue/lease health counters.
    pub health: QueueHealthView,
    /// Per-project loop/queue summaries ordered by project id.
    pub projects: Vec<ProjectQueueSummaryView>,
}

/// Response for `GET /api/v1/ops/metrics` (global failure/throughput/cost + health summary).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpsMetricsView {
    /// Server time when the snapshot was generated.
    pub server_time: Timestamp,
    /// Snapshot clock (`as_of` timestamp; equals `server_time`).
    pub as_of: Timestamp,
    /// Latest global event sequence covered by this snapshot (0 when no events exist).
    pub as_of_seq: u64,
    /// Resolved UTC window and bucket size used for windowed sections.
    pub window: MetricsWindow,
    /// Global run counts, statuses, retries, verify outcomes, durations and merge/complete counts.
    pub runs: RunMetricsView,
    /// Global per-UTC-bucket throughput series.
    pub throughput: Vec<ThroughputBucketView>,
    /// Global current task snapshot counters.
    pub tasks: TaskMetricsView,
    /// Global failure classification split from stored run failure classes/reasons.
    pub failures: FailureMetricsView,
    /// Global review decision counts in the window.
    pub reviews: ReviewMetricsView,
    /// Global canonical spend ledger totals and per-bucket series.
    pub cost: CostMetricsView,
    /// Aggregate worker health counters.
    pub workers: WorkerHealthSummaryView,
    /// Global queue/lease health counters.
    pub queue: QueueHealthView,
    /// Per-project loop/queue summaries ordered by project id.
    pub projects: Vec<ProjectQueueSummaryView>,
}
