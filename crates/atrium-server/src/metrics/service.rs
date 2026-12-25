//! Read-only PostgreSQL metrics and Ops snapshot service (P3-08).
//!
//! Every public loader opens one repeatable-read, read-only transaction so all counters and
//! series in a response describe the same database snapshot. Callers that need authorization in
//! the same snapshot (the HTTP handlers) call the `*_in_tx` variants after setting the transaction
//! mode and authorizing the principal. `now` is always passed explicitly by the caller; no wall
//! clock is read here.
//!
//! Window semantics:
//! - run counters/statuses/failures/verify/durations/retries count runs whose `created_at` is in
//!   `[from, to)`;
//! - throughput buckets count run starts (`started_at`) and finishes (`finished_at`) in
//!   `[from, to)`, including runs created before the window;
//! - review decision counts use `review_decisions.created_at` in `[from, to)`;
//! - costs/tokens use P3-04 `spend_ledger.occurred_at` in `[from, to)` (integer `cost_micros`,
//!   missing-cost rows counted separately, never float `runs.cost_usd`);
//! - task, task-attempt, loop, worker and queue counters are current snapshot values at `now`.
//!
#![allow(
    clippy::cast_precision_loss,
    clippy::doc_markdown,
    clippy::items_after_statements
)]
//! No query scans the raw `events` table: only the latest stream sequence (`MAX(seq)`) is read
//! using its index. No writes, events or audit rows are produced by these loaders.

use std::collections::BTreeMap;

use atrium_contracts::ids::{CommandId, ProjectId, WorkerId};
use atrium_contracts::metrics::{
    CommandStatusCountsView, CostMetricsView, DesignMetricsView, FailureMetricsView,
    LoopStateCountsView, MetricsBucket, MetricsQuery, OpsMetricsView, OpsQueueView, OpsWorkersView,
    ProjectLoopSummaryView, ProjectMetricsView, ProjectQueueSummaryView, QueueHealthView,
    ReviewMetricsView, RunDurationMetricsView, RunMetricsView, RunStatusCountsView,
    TaskMetricsView, TaskStatusCountsView, ThroughputBucketView, VerifyMetricsView,
    WorkerHealthSummaryView, WorkerHealthView,
};
use atrium_contracts::ops::ProjectLoopState as WireProjectLoopState;
use atrium_contracts::projects::ProjectStatus;
use atrium_contracts::time::Timestamp;
use atrium_core::hiring::{HiringEvidence, evaluate_hiring};
use atrium_core::redaction::{RedactionConfig, bound_text};
use atrium_core::{RunStatus, TaskStatus};
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::api::http::{
    database_error, datetime_from_timestamp, query_validation_failed, timestamp_from_datetime,
};
use crate::error::{ApiError, ApiResult};
use crate::metrics::pure::{
    BucketBounds, CostBucketRow, ResolvedMetricsWindow, ThroughputFinishedRow,
    ThroughputStartedRow, WorkerHealthFact, add_u64, average_u64, clock_millis,
    effective_worker_status, finalize_cost_metrics, finalize_throughput_buckets,
    resolve_metrics_window, summarize_failures, summarize_worker_health,
};
use crate::queue::{
    CommandStatus, DEFAULT_WORKER_OFFLINE_AFTER, ProjectLoopState as QueueLoopState,
    ProjectLoopStopReason, WorkerStatus, parse_failure_class, parse_failure_reason,
    parse_run_status, parse_task_status,
};

/// Per-role capacity, utilization, queue/run breakdown and hiring projection row.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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

impl RoleMetricsView {
    fn new(role_key: &str) -> Self {
        Self {
            role_key: role_key.to_owned(),
            capacity: RoleCapacityMetricsView {
                active_agents: 0,
                disabled_agents: 0,
                active_runs: 0,
                utilization_ratio: None,
                utilization_percent: None,
            },
            queue: RoleQueueMetricsView {
                total: 0,
                backlog: 0,
                ready: 0,
                running: 0,
                review: 0,
                done: 0,
                blocked: 0,
                cancelled: 0,
                queue_depth: 0,
            },
            runs: RoleRunMetricsView {
                total: 0,
                active_in_window: 0,
                succeeded: 0,
                failed: 0,
                cancelled: 0,
            },
            hiring_projection: HiringProjectionView {
                recommendation: "no_hire".to_owned(),
                rationale: String::new(),
                suggested_extra_agents: 0,
                confidence: "low".to_owned(),
                evidence: HiringProjectionEvidence {
                    queue_depth: 0,
                    ready_tasks: 0,
                    active_agents: 0,
                    active_runs: 0,
                    runs_succeeded: 0,
                    runs_failed: 0,
                },
            },
        }
    }

    fn finalize_derived(&mut self) {
        let ratio = if self.capacity.active_agents > 0 {
            Some(
                (self.capacity.active_runs as f64 / self.capacity.active_agents as f64 * 10_000.0)
                    .round()
                    / 10_000.0,
            )
        } else {
            None
        };
        self.capacity.utilization_ratio = ratio;
        self.capacity.utilization_percent = ratio.map(|value| (value * 10_000.0).round() / 100.0);
        let recommendation = evaluate_hiring(&HiringEvidence {
            active_agents: u32::try_from(self.capacity.active_agents).unwrap_or(u32::MAX),
            active_runs: u32::try_from(self.capacity.active_runs).unwrap_or(u32::MAX),
            queue_depth: u32::try_from(self.queue.queue_depth).unwrap_or(u32::MAX),
            runs_succeeded: u32::try_from(self.runs.succeeded).unwrap_or(u32::MAX),
            runs_failed: u32::try_from(self.runs.failed).unwrap_or(u32::MAX),
            utilization_percent: self.capacity.utilization_percent,
        });
        self.hiring_projection = HiringProjectionView {
            recommendation: if self.role_key == "orchestrator" {
                "no_hire"
            } else {
                recommendation.kind.as_str()
            }
            .to_owned(),
            rationale: if self.role_key == "orchestrator" {
                "The system-managed Orchestrator is a singleton and cannot be hired."
            } else {
                recommendation.rationale
            }
            .to_owned(),
            suggested_extra_agents: if self.role_key == "orchestrator" {
                0
            } else {
                recommendation.suggested_extra_agents
            },
            confidence: recommendation.confidence.as_str().to_owned(),
            evidence: HiringProjectionEvidence {
                queue_depth: self.queue.queue_depth,
                ready_tasks: self.queue.ready,
                active_agents: self.capacity.active_agents,
                active_runs: self.capacity.active_runs,
                runs_succeeded: self.runs.succeeded,
                runs_failed: self.runs.failed,
            },
        };
    }
}

/// Per-role capacity and utilization snapshot.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RoleCapacityMetricsView {
    /// Enabled agents assigned to the role.
    pub active_agents: u64,
    /// Disabled agents assigned to the role.
    pub disabled_agents: u64,
    /// Active runs (starting/running/waiting_for_approval) for the role.
    pub active_runs: u64,
    /// Active runs divided by active agents (null when no active agents).
    pub utilization_ratio: Option<f64>,
    /// Utilization percentage (null when no active agents).
    pub utilization_percent: Option<f64>,
}

/// Per-role task queue breakdown.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HiringProjectionView {
    /// `hire` or `no_hire`.
    pub recommendation: String,
    /// Human-readable deterministic rationale.
    pub rationale: String,
    /// Suggested extra agents for the role (0 when no hire is recommended).
    pub suggested_extra_agents: u32,
    /// Deterministic confidence label (`low`, `medium`, `high`).
    pub confidence: String,
    /// Raw persisted counts backing the recommendation.
    pub evidence: HiringProjectionEvidence,
}

/// Raw persisted evidence for a hiring projection.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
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

const RUN_AGGREGATE_SQL: &str = "SELECT \
    COUNT(*)::bigint AS total_runs, \
    COUNT(DISTINCT r.task_id)::bigint AS tasks_with_runs, \
    COALESCE(MAX(r.attempt_number), 0)::bigint AS max_attempt_number, \
    COUNT(*) FILTER (WHERE r.attempt_number > 1)::bigint AS retry_runs, \
    COUNT(*) FILTER (WHERE r.started_at IS NOT NULL)::bigint AS started_runs, \
    COUNT(*) FILTER (WHERE r.finished_at IS NOT NULL)::bigint AS finished_runs, \
    COUNT(*) FILTER ( \
        WHERE r.started_at IS NOT NULL AND r.finished_at IS NOT NULL \
          AND r.finished_at >= r.started_at \
    )::bigint AS timed_runs, \
    LEAST(COALESCE(SUM(ROUND(EXTRACT(EPOCH FROM (r.finished_at - r.started_at)) * 1000)) \
        FILTER (WHERE r.started_at IS NOT NULL AND r.finished_at IS NOT NULL \
            AND r.finished_at >= r.started_at), 0), 9223372036854775807)::bigint AS total_duration_ms, \
    LEAST(COALESCE(MAX(ROUND(EXTRACT(EPOCH FROM (r.finished_at - r.started_at)) * 1000)) \
        FILTER (WHERE r.started_at IS NOT NULL AND r.finished_at IS NOT NULL \
            AND r.finished_at >= r.started_at), 0), 9223372036854775807)::bigint AS max_duration_ms, \
    COUNT(*) FILTER (WHERE r.verify_exit_code = 0)::bigint AS verify_passed, \
    COUNT(*) FILTER (WHERE r.verify_exit_code IS NOT NULL AND r.verify_exit_code <> 0)::bigint \
        AS verify_failed, \
    COUNT(*) FILTER (WHERE r.verify_exit_code IS NULL)::bigint AS verify_not_run, \
    COUNT(*) FILTER (WHERE r.merge_commit IS NOT NULL)::bigint AS merged_runs \
 FROM runs r JOIN tasks t ON t.id = r.task_id \
 WHERE ($1::uuid IS NULL OR t.project_id = $1) \
   AND r.created_at >= $2 AND r.created_at < $3 \
   AND ($4::uuid IS NULL OR t.team_id = $4) \
   AND ($5::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5)";

const RUN_STATUS_SQL: &str = "SELECT r.status, COUNT(*)::bigint AS count \
 FROM runs r JOIN tasks t ON t.id = r.task_id \
 WHERE ($1::uuid IS NULL OR t.project_id = $1) \
   AND r.created_at >= $2 AND r.created_at < $3 \
   AND ($4::uuid IS NULL OR t.team_id = $4) \
   AND ($5::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5) \
 GROUP BY r.status";

const RUN_FAILURE_SQL: &str = "SELECT r.failure_class, r.failure_reason, COUNT(*)::bigint AS count \
 FROM runs r JOIN tasks t ON t.id = r.task_id \
 WHERE ($1::uuid IS NULL OR t.project_id = $1) \
   AND r.created_at >= $2 AND r.created_at < $3 \
   AND ($4::uuid IS NULL OR t.team_id = $4) \
   AND ($5::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5) \
   AND r.failure_class IS NOT NULL \
 GROUP BY r.failure_class, r.failure_reason";

const TASK_AGGREGATE_SQL: &str = "SELECT \
    COUNT(*)::bigint AS total_tasks, \
    COUNT(*) FILTER (WHERE status = 'blocked' OR \
        (needs_attention_reason IS NOT NULL AND btrim(needs_attention_reason) <> ''))::bigint \
        AS needs_attention_tasks, \
    COUNT(*) FILTER (WHERE same_signature_streak > 1)::bigint AS repeated_failure_tasks, \
    COUNT(*) FILTER (WHERE last_feedback_signature IS NOT NULL)::bigint \
        AS tasks_with_feedback_signature, \
    COUNT(*) FILTER (WHERE attempts_used > 0)::bigint AS tasks_with_agent_attempts, \
    COUNT(*) FILTER (WHERE infra_attempts > 0)::bigint AS tasks_with_infra_attempts, \
    LEAST(COALESCE(SUM(attempts_used::bigint), 0), 9223372036854775807)::bigint \
        AS agent_attempts_total, \
    LEAST(COALESCE(SUM(infra_attempts::bigint), 0), 9223372036854775807)::bigint \
        AS infra_attempts_total \
 FROM tasks WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR project_id = $1)    AND ($2::uuid IS NULL OR team_id = $2)";

const TASK_STATUS_SQL: &str = "SELECT status, COUNT(*)::bigint AS count FROM tasks \
 WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR project_id = $1)    AND ($2::uuid IS NULL OR team_id = $2) GROUP BY status";

const REVIEW_SQL: &str = "SELECT \
    COUNT(*)::bigint AS total_decisions, \
    COUNT(*) FILTER (WHERE d.verdict = 'approve')::bigint AS approve, \
    COUNT(*) FILTER (WHERE d.verdict = 'reject')::bigint AS reject, \
    COUNT(*) FILTER (WHERE d.verdict = 'request_changes')::bigint AS request_changes, \
    COUNT(*) FILTER (WHERE d.source = 'reviewer_agent')::bigint AS reviewer_agent, \
    COUNT(*) FILTER (WHERE d.source = 'human')::bigint AS human, \
    COUNT(*) FILTER (WHERE d.source = 'system')::bigint AS system, \
    COUNT(*) FILTER (WHERE d.feedback_signature IS NOT NULL)::bigint \
        AS with_feedback_signature, \
    COUNT(DISTINCT d.feedback_signature) FILTER (WHERE d.feedback_signature IS NOT NULL)::bigint \
        AS distinct_feedback_signatures \
 FROM review_decisions d JOIN tasks t ON t.id = d.task_id \
 WHERE ($1::uuid IS NULL OR t.project_id = $1) \
   AND d.created_at >= $2 AND d.created_at < $3 \
   AND ($4::uuid IS NULL OR t.team_id = $4) \
   AND ($5::uuid[] IS NULL OR EXISTS (SELECT 1 FROM runs r WHERE r.id=d.run_id AND r.task_id=t.id \
        AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5))";

const WORKER_ROWS_SQL: &str = "SELECT id, worker_key, name, version, build_commit, \
    opencode_version, platform, arch, capacity_slots, capacity_override, build_capacity_slots, \
    build_capacity_override, recommended_capacity_slots, status, last_heartbeat_at, \
    registered_at, updated_at, revoked_at, stale_build \
 FROM workers ORDER BY id ASC";

/// PostgreSQL-backed metrics and Ops read-model service.
#[derive(Debug, Clone)]
pub struct MetricsService {
    pool: PgPool,
    team_grants: Option<Vec<Uuid>>,
    expected_commit: Option<String>,
    worker_offline_after: Duration,
}

// The dashboard selects one current team. A narrowed credential must also
// cover every historical assignment on a run, possibly across several teams.
#[derive(Clone, Copy, Default)]
struct TeamFilter<'a> {
    selected: Option<Uuid>,
    grants: Option<&'a [Uuid]>,
}

impl MetricsService {
    /// Creates a read-only metrics service over the shared pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            team_grants: None,
            expected_commit: None,
            worker_offline_after: DEFAULT_WORKER_OFFLINE_AFTER,
        }
    }

    pub(super) fn with_team_grants(mut self, grants: Option<Vec<Uuid>>) -> Self {
        self.team_grants = grants;
        self
    }

    fn team_filter(&self, query: &MetricsQuery) -> ApiResult<TeamFilter<'_>> {
        let selected = query.team_id.map(atrium_contracts::ids::TeamId::as_uuid);
        let grants = self.team_grants.as_deref();
        if grants.is_some_and(|ids| !selected.is_some_and(|id| ids.contains(&id))) {
            return Err(ApiError::not_found());
        }
        Ok(TeamFilter { selected, grants })
    }

    /// Sets the configured expected worker build commit echoed in Ops worker snapshots.
    #[must_use]
    pub fn with_expected_commit(mut self, expected_commit: Option<&str>) -> Self {
        self.expected_commit = expected_commit
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        self
    }

    /// Overrides the stale-heartbeat offline threshold (defaults to the queue recovery threshold).
    #[must_use]
    pub const fn with_worker_offline_after(mut self, offline_after: Duration) -> Self {
        self.worker_offline_after = offline_after;
        self
    }

    /// Returns the underlying PostgreSQL pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the configured expected worker build commit, when set.
    #[must_use]
    pub fn expected_commit(&self) -> Option<&str> {
        self.expected_commit.as_deref()
    }

    /// Loads project metrics in its own repeatable-read, read-only snapshot transaction.
    ///
    /// The HTTP handler authorizes the actor inside the same snapshot and calls
    /// [`Self::load_project_metrics_in_tx`]; this wrapper is the public service entry point for
    /// non-HTTP consumers and repository tests.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for validation, database or corrupt-row failures.
    pub async fn load_project_metrics(
        &self,
        project_id: Uuid,
        query: &MetricsQuery,
        now: OffsetDateTime,
    ) -> ApiResult<ProjectMetricsView> {
        let mut tx = self.begin_snapshot_tx().await?;
        let view = self
            .load_project_metrics_in_tx(&mut tx, project_id, query, now)
            .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(view)
    }

    /// Loads project metrics inside an existing repeatable-read, read-only transaction.
    ///
    /// The query is validated here; the caller is responsible for having authorized access to
    /// `project_id` in the same snapshot.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for validation, database or corrupt-row failures.
    #[allow(clippy::too_many_lines)]
    pub async fn load_project_metrics_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        project_id: Uuid,
        query: &MetricsQuery,
        now: OffsetDateTime,
    ) -> ApiResult<ProjectMetricsView> {
        let now_ms = clock_millis(now);
        let server_time = timestamp_from_millis(now_ms)?;
        let resolved = resolve_window(query, now_ms)?;
        let from_dt = datetime_from_timestamp(resolved.window.from)?;
        let to_dt = datetime_from_timestamp(resolved.window.to)?;
        let bucket = resolved.window.bucket;
        let exists: Option<i32> =
            sqlx::query_scalar("SELECT 1 FROM projects WHERE id = $1 AND deleted_at IS NULL")
                .bind(project_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
        if exists.is_none() {
            return Err(ApiError::not_found());
        }
        let team = self.team_filter(query)?;
        let team_id = team.selected;
        let as_of_seq =
            crate::api::team_scope::latest_project_seq_in_tx(tx.as_mut(), project_id, team.grants)
                .await?;
        let runs =
            load_run_metrics_in_tx(tx.as_mut(), Some(project_id), team, from_dt, to_dt).await?;
        let throughput = load_throughput_in_tx(
            tx.as_mut(),
            Some(project_id),
            team,
            from_dt,
            to_dt,
            bucket,
            &resolved.buckets,
        )
        .await?;
        let tasks = load_task_metrics_in_tx(tx.as_mut(), Some(project_id), team_id).await?;
        let failures =
            load_failures_in_tx(tx.as_mut(), Some(project_id), team, from_dt, to_dt).await?;
        let reviews =
            load_reviews_in_tx(tx.as_mut(), Some(project_id), team, from_dt, to_dt).await?;
        let design =
            load_design_metrics_in_tx(tx.as_mut(), project_id, team_id, from_dt, to_dt).await?;
        let cost = load_cost_in_tx(
            tx.as_mut(),
            Some(project_id),
            team,
            from_dt,
            to_dt,
            bucket,
            &resolved.buckets,
        )
        .await?;
        let loop_summary =
            load_project_loop_summary_in_tx(tx.as_mut(), project_id, team, &tasks, server_time)
                .await?;
        Ok(ProjectMetricsView {
            project_id: ProjectId::from_uuid(project_id),
            server_time,
            as_of: server_time,
            as_of_seq,
            window: resolved.window,
            runs,
            throughput,
            tasks,
            failures,
            reviews,
            design,
            cost,
            loop_summary,
        })
    }

    /// Loads project metrics plus the additive role metrics in one snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/database errors.
    pub async fn load_project_metrics_full(
        &self,
        project_id: Uuid,
        query: &MetricsQuery,
        role_key: Option<&str>,
        now: OffsetDateTime,
    ) -> ApiResult<serde_json::Value> {
        let mut tx = self.begin_snapshot_tx().await?;
        let view = self
            .load_project_metrics_in_tx(&mut tx, project_id, query, now)
            .await?;
        let role_metrics = self
            .load_project_role_metrics_in_tx(&mut tx, project_id, query, role_key, now)
            .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        let mut value = serde_json::to_value(&view).map_err(|_| ApiError::internal_error())?;
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "role_metrics".to_owned(),
                serde_json::to_value(&role_metrics).map_err(|_| ApiError::internal_error())?,
            );
            if let Some(role_key) = role_key {
                object.insert(
                    "role_filter".to_owned(),
                    serde_json::Value::String(role_key.to_owned()),
                );
            }
        }
        Ok(value)
    }

    /// Loads the additive per-role capacity/utilization, queue/run breakdown and deterministic
    /// evidence-based hiring projection inside an existing snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns validation/database errors.
    #[allow(clippy::too_many_lines)]
    pub async fn load_project_role_metrics_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        project_id: Uuid,
        query: &MetricsQuery,
        role_filter: Option<&str>,
        now: OffsetDateTime,
    ) -> ApiResult<Vec<RoleMetricsView>> {
        let now_ms = clock_millis(now);
        let resolved = resolve_window(query, now_ms)?;
        let from_dt = datetime_from_timestamp(resolved.window.from)?;
        let to_dt = datetime_from_timestamp(resolved.window.to)?;
        let team = self.team_filter(query)?;
        let team_id = team.selected;
        let mut rows: BTreeMap<String, RoleMetricsView> = BTreeMap::new();
        fn role_entry<'a>(
            rows: &'a mut BTreeMap<String, RoleMetricsView>,
            role_key: &str,
        ) -> &'a mut RoleMetricsView {
            rows.entry(role_key.to_owned())
                .or_insert_with(|| RoleMetricsView::new(role_key))
        }
        let agent_rows = sqlx::query(
            "SELECT COALESCE(a.role_key, r.key, 'unassigned') AS role_key, \
                    COUNT(*) FILTER (WHERE a.status = 'active')::bigint AS active_agents, \
                    COUNT(*) FILTER (WHERE a.status = 'disabled')::bigint AS disabled_agents \
             FROM agent_instances a LEFT JOIN roles r ON r.id = a.role_id \
             WHERE a.project_id = $1 AND ($2::uuid IS NULL OR a.team_id = $2) GROUP BY 1",
        )
        .bind(project_id)
        .bind(team_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        for row in &agent_rows {
            let role_key: String = row
                .try_get("role_key")
                .map_err(|error| database_error(&error))?;
            let target = role_entry(&mut rows, &role_key);
            target.capacity.active_agents = row_u64(row, "active_agents")?;
            target.capacity.disabled_agents = row_u64(row, "disabled_agents")?;
        }
        // P9-11 temporary externalist agents count as extra active capacity for their role while
        // their boost is active and unexpired (TaskSet boosts end through the reaper).
        let temporary_agent_rows = sqlx::query(
            "SELECT ta.role_key, COUNT(*)::bigint AS active_agents \
             FROM temporary_agent_boost_agents ta \
             JOIN temporary_agent_boosts b ON b.id = ta.boost_id \
             WHERE ta.project_id = $1 AND ta.status = 'active' AND b.status = 'active' \
               AND (b.mode = 'taskset' OR (b.expires_at IS NOT NULL AND b.expires_at > $2)) \
               AND ($3::uuid IS NULL OR b.team_id = $3) \
             GROUP BY 1",
        )
        .bind(project_id)
        .bind(now)
        .bind(team_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        for row in &temporary_agent_rows {
            let role_key: String = row
                .try_get("role_key")
                .map_err(|error| database_error(&error))?;
            let target = role_entry(&mut rows, &role_key);
            target.capacity.active_agents = target
                .capacity
                .active_agents
                .saturating_add(row_u64(row, "active_agents")?);
        }
        let task_rows = sqlx::query(
            "SELECT COALESCE(role_key, 'unassigned') AS role_key, \
                COUNT(*)::bigint AS total, \
                COUNT(*) FILTER (WHERE status = 'backlog')::bigint AS backlog, \
                COUNT(*) FILTER (WHERE status = 'ready')::bigint AS ready, \
                COUNT(*) FILTER (WHERE status = 'running')::bigint AS running, \
                COUNT(*) FILTER (WHERE status = 'review')::bigint AS review, \
                COUNT(*) FILTER (WHERE status = 'done')::bigint AS done, \
                COUNT(*) FILTER (WHERE status = 'blocked')::bigint AS blocked, \
                COUNT(*) FILTER (WHERE status = 'cancelled')::bigint AS cancelled, \
                COUNT(*) FILTER (WHERE status = 'ready' AND attempts_used < max_attempts)::bigint \
                    AS queue_depth \
             FROM tasks WHERE project_id = $1 AND deleted_at IS NULL \
               AND ($2::uuid IS NULL OR team_id = $2) GROUP BY 1",
        )
        .bind(project_id)
        .bind(team_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        for row in &task_rows {
            let role_key: String = row
                .try_get("role_key")
                .map_err(|error| database_error(&error))?;
            let target = role_entry(&mut rows, &role_key);
            target.queue.total = row_u64(row, "total")?;
            target.queue.backlog = row_u64(row, "backlog")?;
            target.queue.ready = row_u64(row, "ready")?;
            target.queue.running = row_u64(row, "running")?;
            target.queue.review = row_u64(row, "review")?;
            target.queue.done = row_u64(row, "done")?;
            target.queue.blocked = row_u64(row, "blocked")?;
            target.queue.cancelled = row_u64(row, "cancelled")?;
            target.queue.queue_depth = row_u64(row, "queue_depth")?;
        }
        let run_rows = sqlx::query(
            "SELECT COALESCE(t.role_key, 'unassigned') AS role_key, \
                COUNT(*)::bigint AS total, \
                COUNT(*) FILTER (WHERE r.status IN ('starting','running','waiting_for_approval'))::bigint \
                    AS active, \
                COUNT(*) FILTER (WHERE r.status = 'succeeded')::bigint AS succeeded, \
                COUNT(*) FILTER (WHERE r.status = 'failed')::bigint AS failed, \
                COUNT(*) FILTER (WHERE r.status = 'cancelled')::bigint AS cancelled \
             FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE t.project_id = $1 AND r.created_at >= $2 AND r.created_at < $3 \
               AND ($4::uuid IS NULL OR t.team_id = $4) \
               AND ($5::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5) \
             GROUP BY 1",
        )
        .bind(project_id)
        .bind(from_dt)
        .bind(to_dt)
        .bind(team_id)
        .bind(team.grants)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        for row in &run_rows {
            let role_key: String = row
                .try_get("role_key")
                .map_err(|error| database_error(&error))?;
            let target = role_entry(&mut rows, &role_key);
            target.runs.total = row_u64(row, "total")?;
            target.runs.active_in_window = row_u64(row, "active")?;
            target.runs.succeeded = row_u64(row, "succeeded")?;
            target.runs.failed = row_u64(row, "failed")?;
            target.runs.cancelled = row_u64(row, "cancelled")?;
        }
        let active_rows = sqlx::query(
            "SELECT COALESCE(t.role_key, 'unassigned') AS role_key, COUNT(*)::bigint AS active \
             FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE t.project_id = $1 AND r.status IN ('starting','running','waiting_for_approval') \
               AND ($2::uuid IS NULL OR t.team_id = $2) \
               AND ($3::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $3) \
             GROUP BY 1",
        )
        .bind(project_id)
        .bind(team_id)
        .bind(team.grants)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        for row in &active_rows {
            let role_key: String = row
                .try_get("role_key")
                .map_err(|error| database_error(&error))?;
            let active = row_u64(row, "active")?;
            let target = role_entry(&mut rows, &role_key);
            target.capacity.active_runs = active;
        }
        let mut out = Vec::new();
        for (role_key, mut view) in rows {
            if let Some(filter) = role_filter
                && role_key != filter
            {
                continue;
            }
            view.finalize_derived();
            out.push(view);
        }
        Ok(out)
    }

    /// Loads global Ops metrics in its own repeatable-read, read-only snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for validation, database or corrupt-row failures.
    pub async fn load_ops_metrics(
        &self,
        query: &MetricsQuery,
        now: OffsetDateTime,
    ) -> ApiResult<OpsMetricsView> {
        let mut tx = self.begin_snapshot_tx().await?;
        let view = self.load_ops_metrics_in_tx(&mut tx, query, now).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(view)
    }

    /// Loads global Ops metrics inside an existing snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for validation, database or corrupt-row failures.
    #[allow(clippy::too_many_lines)]
    pub async fn load_ops_metrics_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        query: &MetricsQuery,
        now: OffsetDateTime,
    ) -> ApiResult<OpsMetricsView> {
        let now_ms = clock_millis(now);
        let server_time = timestamp_from_millis(now_ms)?;
        let resolved = resolve_window(query, now_ms)?;
        let from_dt = datetime_from_timestamp(resolved.window.from)?;
        let to_dt = datetime_from_timestamp(resolved.window.to)?;
        let bucket = resolved.window.bucket;
        let as_of_seq = global_seq_in_tx(tx.as_mut()).await?;
        let runs = load_run_metrics_in_tx(tx.as_mut(), None, TeamFilter::default(), from_dt, to_dt)
            .await?;
        let throughput = load_throughput_in_tx(
            tx.as_mut(),
            None,
            TeamFilter::default(),
            from_dt,
            to_dt,
            bucket,
            &resolved.buckets,
        )
        .await?;
        let tasks = load_task_metrics_in_tx(tx.as_mut(), None, None).await?;
        let failures =
            load_failures_in_tx(tx.as_mut(), None, TeamFilter::default(), from_dt, to_dt).await?;
        let reviews =
            load_reviews_in_tx(tx.as_mut(), None, TeamFilter::default(), from_dt, to_dt).await?;
        let cost = load_cost_in_tx(
            tx.as_mut(),
            None,
            TeamFilter::default(),
            from_dt,
            to_dt,
            bucket,
            &resolved.buckets,
        )
        .await?;
        let (_, workers, _) = self.load_workers_in_tx(tx.as_mut(), now_ms).await?;
        let queue = load_queue_health_in_tx(tx.as_mut(), now_ms, now, &tasks.by_status).await?;
        let projects = load_project_summaries_in_tx(tx.as_mut()).await?;
        Ok(OpsMetricsView {
            server_time,
            as_of: server_time,
            as_of_seq,
            window: resolved.window,
            runs,
            throughput,
            tasks,
            failures,
            reviews,
            cost,
            workers,
            queue,
            projects,
        })
    }

    /// Loads the global worker health snapshot in its own snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for database or corrupt-row failures.
    pub async fn load_ops_workers(&self, now: OffsetDateTime) -> ApiResult<OpsWorkersView> {
        let mut tx = self.begin_snapshot_tx().await?;
        let view = self.load_ops_workers_in_tx(&mut tx, now).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(view)
    }

    /// Loads the global worker health snapshot inside an existing snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for database or corrupt-row failures.
    pub async fn load_ops_workers_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: OffsetDateTime,
    ) -> ApiResult<OpsWorkersView> {
        let now_ms = clock_millis(now);
        let server_time = timestamp_from_millis(now_ms)?;
        let as_of_seq = global_seq_in_tx(tx.as_mut()).await?;
        let (expected_commit, summary, workers) =
            self.load_workers_in_tx(tx.as_mut(), now_ms).await?;
        Ok(OpsWorkersView {
            server_time,
            as_of: server_time,
            as_of_seq,
            expected_commit,
            summary,
            workers,
        })
    }

    /// Loads the global queue health snapshot in its own snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for database or corrupt-row failures.
    pub async fn load_ops_queue(&self, now: OffsetDateTime) -> ApiResult<OpsQueueView> {
        let mut tx = self.begin_snapshot_tx().await?;
        let view = self.load_ops_queue_in_tx(&mut tx, now).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(view)
    }

    /// Loads the global queue health snapshot inside an existing snapshot transaction.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope for database or corrupt-row failures.
    pub async fn load_ops_queue_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: OffsetDateTime,
    ) -> ApiResult<OpsQueueView> {
        let now_ms = clock_millis(now);
        let server_time = timestamp_from_millis(now_ms)?;
        let as_of_seq = global_seq_in_tx(tx.as_mut()).await?;
        let tasks = load_task_metrics_in_tx(tx.as_mut(), None, None).await?;
        let health = load_queue_health_in_tx(tx.as_mut(), now_ms, now, &tasks.by_status).await?;
        let projects = load_project_summaries_in_tx(tx.as_mut()).await?;
        Ok(OpsQueueView {
            server_time,
            as_of: server_time,
            as_of_seq,
            health,
            projects,
        })
    }

    async fn begin_snapshot_tx(&self) -> ApiResult<Transaction<'_, Postgres>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        set_repeatable_read_read_only(&mut tx).await?;
        Ok(tx)
    }

    #[allow(clippy::too_many_lines)]
    async fn load_workers_in_tx(
        &self,
        conn: &mut PgConnection,
        now_ms: i64,
    ) -> ApiResult<(
        Option<String>,
        WorkerHealthSummaryView,
        Vec<WorkerHealthView>,
    )> {
        let rows = sqlx::query(WORKER_ROWS_SQL)
            .fetch_all(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?;
        let lease_rows = sqlx::query(
            "SELECT worker_id, COUNT(*)::bigint AS active_leases \
             FROM worker_commands \
             WHERE status IN ('claimed', 'running') \
               AND command_lease_deadline(lease_expires_at, lease_renewed_at, $2) > $1 \
               AND worker_id IS NOT NULL \
             GROUP BY worker_id",
        )
        .bind(datetime_from_unix_millis(now_ms)?)
        .bind(crate::queue::DEFAULT_LEASE_TTL)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
        let mut active_by_worker: BTreeMap<Uuid, u64> = BTreeMap::new();
        for row in &lease_rows {
            let worker_id: Uuid = row
                .try_get("worker_id")
                .map_err(|error| database_error(&error))?;
            active_by_worker.insert(worker_id, row_u64(row, "active_leases")?);
        }
        let offline_after_ms = i64::try_from(self.worker_offline_after.whole_milliseconds())
            .unwrap_or(i64::MAX)
            .max(0);
        let mut views = Vec::with_capacity(rows.len());
        let mut summary_inputs = Vec::with_capacity(rows.len());
        for row in &rows {
            let id: Uuid = row.try_get("id").map_err(|error| database_error(&error))?;
            let status_raw: String = row
                .try_get("status")
                .map_err(|error| database_error(&error))?;
            let stored_status =
                WorkerStatus::parse(&status_raw).ok_or_else(ApiError::internal_error)?;
            let last_heartbeat_at: Option<OffsetDateTime> = row
                .try_get("last_heartbeat_at")
                .map_err(|error| database_error(&error))?;
            let registered_at: OffsetDateTime = row
                .try_get("registered_at")
                .map_err(|error| database_error(&error))?;
            let updated_at: OffsetDateTime = row
                .try_get("updated_at")
                .map_err(|error| database_error(&error))?;
            let revoked_at: Option<OffsetDateTime> = row
                .try_get("revoked_at")
                .map_err(|error| database_error(&error))?;
            let stale_build: bool = row
                .try_get("stale_build")
                .map_err(|error| database_error(&error))?;
            let capacity_raw: i32 = row
                .try_get("capacity_slots")
                .map_err(|error| database_error(&error))?;
            let capacity_slots = u64::try_from(capacity_raw).unwrap_or(0);
            let capacity_override_raw: Option<i32> = row
                .try_get("capacity_override")
                .map_err(|error| database_error(&error))?;
            let capacity_override =
                capacity_override_raw.and_then(|value| u32::try_from(value).ok());
            let build_capacity_raw: i32 = row
                .try_get("build_capacity_slots")
                .map_err(|error| database_error(&error))?;
            let build_capacity_slots = u64::try_from(build_capacity_raw).unwrap_or(0);
            let build_capacity_override_raw: Option<i32> =
                row.try_get("build_capacity_override")
                    .map_err(|error| database_error(&error))?;
            let build_capacity_override =
                build_capacity_override_raw.and_then(|value| u32::try_from(value).ok());
            let recommended_capacity_raw: Option<i32> = row
                .try_get("recommended_capacity_slots")
                .map_err(|error| database_error(&error))?;
            let recommended_capacity_slots = recommended_capacity_raw
                .and_then(|value| u32::try_from(value).ok())
                .map_or(capacity_slots, u64::from);
            let active_leases = active_by_worker.get(&id).copied().unwrap_or(0);
            let fact = WorkerHealthFact {
                status: stored_status,
                revoked: revoked_at.is_some(),
                last_heartbeat_at_ms: last_heartbeat_at.map(clock_millis),
                registered_at_ms: clock_millis(registered_at),
                stale_build,
                capacity_slots,
                active_leases,
            };
            let effective = effective_worker_status(&fact, now_ms, offline_after_ms);
            let reference_ms = fact.last_heartbeat_at_ms.unwrap_or(fact.registered_at_ms);
            let heartbeat_age_ms = age_ms(now_ms, reference_ms);
            let worker_key: String = row
                .try_get("worker_key")
                .map_err(|error| database_error(&error))?;
            let name: String = row
                .try_get("name")
                .map_err(|error| database_error(&error))?;
            let version: String = row
                .try_get("version")
                .map_err(|error| database_error(&error))?;
            let build_commit: String = row
                .try_get("build_commit")
                .map_err(|error| database_error(&error))?;
            let opencode_version: Option<String> = row
                .try_get("opencode_version")
                .map_err(|error| database_error(&error))?;
            let platform: String = row
                .try_get("platform")
                .map_err(|error| database_error(&error))?;
            let arch: Option<String> = row
                .try_get("arch")
                .map_err(|error| database_error(&error))?;
            let view = WorkerHealthView {
                worker_id: WorkerId::from_uuid(id),
                name: redact_bounded(&name, 200),
                worker_key: Some(redact_bounded(&worker_key, 200)),
                version: redact_bounded(&version, 100),
                build_commit: redact_bounded(&build_commit, 128),
                opencode_version: opencode_version
                    .as_deref()
                    .map(|value| redact_bounded(value, 100)),
                platform: redact_bounded(&platform, 100),
                arch: arch.as_deref().map(|value| redact_bounded(value, 100)),
                status: effective,
                wire_status: effective.worker_view_status(),
                stale_build,
                last_heartbeat_at: last_heartbeat_at.map(timestamp_from_datetime).transpose()?,
                last_heartbeat_age_ms: Some(heartbeat_age_ms),
                registered_at: timestamp_from_datetime(registered_at)?,
                updated_at: timestamp_from_datetime(updated_at)?,
                revoked_at: revoked_at.map(timestamp_from_datetime).transpose()?,
                capacity_slots,
                recommended_capacity_slots,
                build_capacity_slots,
                capacity_override,
                build_capacity_override,
                used_slots: active_leases,
                active_leases,
            };
            summary_inputs.push((effective, fact));
            views.push(view);
        }
        let summary = summarize_worker_health(&summary_inputs);
        Ok((self.expected_commit.clone(), summary, views))
    }
}

/// Sets the current transaction to repeatable-read and read-only before its first query.
///
/// # Errors
///
/// Returns a generic internal error envelope when PostgreSQL rejects the transaction mode.
pub async fn set_repeatable_read_read_only(tx: &mut Transaction<'_, Postgres>) -> ApiResult<()> {
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(tx.as_mut())
        .await
        .map(|_| ())
        .map_err(|error| database_error(&error))
}

fn resolve_window(query: &MetricsQuery, now_ms: i64) -> ApiResult<ResolvedMetricsWindow> {
    use atrium_contracts::validation::Validate;
    query.validate().map_err(query_validation_failed)?;
    resolve_metrics_window(now_ms, query).map_err(query_validation_failed)
}

fn timestamp_from_millis(ms: i64) -> ApiResult<Timestamp> {
    Timestamp::from_unix_millis(ms).map_err(|_| ApiError::internal_error())
}

fn datetime_from_unix_millis(ms: i64) -> ApiResult<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .map_err(|_| ApiError::internal_error())
}

fn datetime_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

fn age_ms(now_ms: i64, then_ms: i64) -> u64 {
    if then_ms >= now_ms {
        0
    } else {
        u64::try_from(i128::from(now_ms) - i128::from(then_ms)).unwrap_or(u64::MAX)
    }
}

fn redact_bounded(input: &str, max_chars: usize) -> String {
    let redacted = RedactionConfig::default()
        .with_max_chars(max_chars)
        .redact_text(input);
    bound_text(&redacted, max_chars)
}

fn row_u64(row: &PgRow, column: &str) -> ApiResult<u64> {
    let value: i64 = row
        .try_get(column)
        .map_err(|error| database_error(&error))?;
    u64::try_from(value).map_err(|_| ApiError::internal_error())
}

fn row_u32(row: &PgRow, column: &str) -> ApiResult<u32> {
    let value: i64 = row
        .try_get(column)
        .map_err(|error| database_error(&error))?;
    u32::try_from(value).map_err(|_| ApiError::internal_error())
}

async fn global_seq_in_tx(conn: &mut PgConnection) -> ApiResult<u64> {
    let seq: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0)::bigint FROM events")
        .fetch_one(conn)
        .await
        .map_err(|error| database_error(&error))?;
    u64::try_from(seq).map_err(|_| ApiError::internal_error())
}

#[allow(clippy::too_many_lines)]
async fn load_run_metrics_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    team: TeamFilter<'_>,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> ApiResult<RunMetricsView> {
    let row = sqlx::query(RUN_AGGREGATE_SQL)
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_one(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let total_runs = row_u64(&row, "total_runs")?;
    let tasks_with_runs = row_u64(&row, "tasks_with_runs")?;
    let max_attempt_number = row_u32(&row, "max_attempt_number")?;
    let retry_runs = row_u64(&row, "retry_runs")?;
    let started_runs = row_u64(&row, "started_runs")?;
    let finished_runs = row_u64(&row, "finished_runs")?;
    let timed_runs = row_u64(&row, "timed_runs")?;
    let total_ms = row_u64(&row, "total_duration_ms")?;
    let max_ms = row_u64(&row, "max_duration_ms")?;
    let verify_passed = row_u64(&row, "verify_passed")?;
    let verify_failed = row_u64(&row, "verify_failed")?;
    let verify_not_run = row_u64(&row, "verify_not_run")?;
    let merged_runs = row_u64(&row, "merged_runs")?;
    let mut by_status = RunStatusCountsView::default();
    let status_rows = sqlx::query(RUN_STATUS_SQL)
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    for status_row in &status_rows {
        let raw: String = status_row
            .try_get("status")
            .map_err(|error| database_error(&error))?;
        let status = parse_run_status(&raw).ok_or_else(ApiError::internal_error)?;
        let count = row_u64(status_row, "count")?;
        match status {
            RunStatus::Starting => by_status.starting = add_u64(by_status.starting, count),
            RunStatus::Running => by_status.running = add_u64(by_status.running, count),
            RunStatus::WaitingForApproval => {
                by_status.waiting_for_approval = add_u64(by_status.waiting_for_approval, count);
            }
            RunStatus::Succeeded => by_status.succeeded = add_u64(by_status.succeeded, count),
            RunStatus::Failed => by_status.failed = add_u64(by_status.failed, count),
            RunStatus::Cancelled => by_status.cancelled = add_u64(by_status.cancelled, count),
        }
    }
    by_status.total = total_runs;
    let active_runs = add_u64(
        add_u64(by_status.starting, by_status.running),
        by_status.waiting_for_approval,
    );
    let completed_runs = add_u64(
        add_u64(by_status.succeeded, by_status.failed),
        by_status.cancelled,
    );
    Ok(RunMetricsView {
        total_runs,
        tasks_with_runs,
        by_status,
        active_runs,
        retry_runs,
        max_attempt_number,
        verify: VerifyMetricsView {
            passed: verify_passed,
            failed: verify_failed,
            not_run: verify_not_run,
            total: add_u64(add_u64(verify_passed, verify_failed), verify_not_run),
        },
        durations: RunDurationMetricsView {
            started_runs,
            finished_runs,
            timed_runs,
            total_ms,
            average_ms: average_u64(total_ms, timed_runs),
            max_ms,
        },
        completed_runs,
        merged_runs,
    })
}

async fn load_throughput_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    team: TeamFilter<'_>,
    from: OffsetDateTime,
    to: OffsetDateTime,
    bucket: MetricsBucket,
    bounds: &[BucketBounds],
) -> ApiResult<Vec<ThroughputBucketView>> {
    let unit = bucket.as_str();
    let started_sql = format!(
        "SELECT date_trunc('{unit}', r.started_at, 'UTC') AS bucket_start, \
                COUNT(*)::bigint AS count \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE ($1::uuid IS NULL OR t.project_id = $1) \
           AND r.started_at >= $2 AND r.started_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4) \
           AND ($5::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5) \
         GROUP BY 1 ORDER BY 1"
    );
    let started_rows = sqlx::query(sqlx::AssertSqlSafe(started_sql))
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let mut started = Vec::with_capacity(started_rows.len());
    for row in &started_rows {
        let bucket_start: OffsetDateTime = row
            .try_get("bucket_start")
            .map_err(|error| database_error(&error))?;
        started.push(ThroughputStartedRow {
            bucket_start: timestamp_from_datetime(bucket_start)?,
            count: row_u64(row, "count")?,
        });
    }
    let finished_sql = format!(
        "SELECT date_trunc('{unit}', r.finished_at, 'UTC') AS bucket_start, \
                r.status, COUNT(*)::bigint AS count \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE ($1::uuid IS NULL OR t.project_id = $1) \
           AND r.finished_at >= $2 AND r.finished_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4) \
           AND ($5::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5) \
         GROUP BY 1, 2 ORDER BY 1, 2"
    );
    let finished_rows = sqlx::query(sqlx::AssertSqlSafe(finished_sql))
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let mut finished = Vec::with_capacity(finished_rows.len());
    for row in &finished_rows {
        let bucket_start: OffsetDateTime = row
            .try_get("bucket_start")
            .map_err(|error| database_error(&error))?;
        let status_raw: String = row
            .try_get("status")
            .map_err(|error| database_error(&error))?;
        let status = parse_run_status(&status_raw).ok_or_else(ApiError::internal_error)?;
        finished.push(ThroughputFinishedRow {
            bucket_start: timestamp_from_datetime(bucket_start)?,
            status,
            count: row_u64(row, "count")?,
        });
    }
    Ok(finalize_throughput_buckets(bounds, &started, &finished))
}

#[allow(clippy::too_many_lines)]
async fn load_task_metrics_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    team_id: Option<Uuid>,
) -> ApiResult<TaskMetricsView> {
    let row = sqlx::query(TASK_AGGREGATE_SQL)
        .bind(project_id)
        .bind(team_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let total_tasks = row_u64(&row, "total_tasks")?;
    let needs_attention_tasks = row_u64(&row, "needs_attention_tasks")?;
    let repeated_failure_tasks = row_u64(&row, "repeated_failure_tasks")?;
    let tasks_with_feedback_signature = row_u64(&row, "tasks_with_feedback_signature")?;
    let tasks_with_agent_attempts = row_u64(&row, "tasks_with_agent_attempts")?;
    let tasks_with_infra_attempts = row_u64(&row, "tasks_with_infra_attempts")?;
    let agent_attempts_total = row_u64(&row, "agent_attempts_total")?;
    let infra_attempts_total = row_u64(&row, "infra_attempts_total")?;
    let mut by_status = TaskStatusCountsView::default();
    let status_rows = sqlx::query(TASK_STATUS_SQL)
        .bind(project_id)
        .bind(team_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    for status_row in &status_rows {
        let raw: String = status_row
            .try_get("status")
            .map_err(|error| database_error(&error))?;
        let status = parse_task_status(&raw).ok_or_else(ApiError::internal_error)?;
        let count = row_u64(status_row, "count")?;
        match status {
            TaskStatus::Backlog => by_status.backlog = add_u64(by_status.backlog, count),
            TaskStatus::Ready => by_status.ready = add_u64(by_status.ready, count),
            TaskStatus::Running => by_status.running = add_u64(by_status.running, count),
            TaskStatus::Review => by_status.review = add_u64(by_status.review, count),
            TaskStatus::Done => by_status.done = add_u64(by_status.done, count),
            TaskStatus::Blocked => by_status.blocked = add_u64(by_status.blocked, count),
            TaskStatus::Cancelled => by_status.cancelled = add_u64(by_status.cancelled, count),
        }
    }
    by_status.total = total_tasks;
    Ok(TaskMetricsView {
        total_tasks,
        by_status,
        blocked_tasks: by_status.blocked,
        needs_attention_tasks,
        repeated_failure_tasks,
        tasks_with_feedback_signature,
        tasks_with_agent_attempts,
        tasks_with_infra_attempts,
        agent_attempts_total,
        infra_attempts_total,
    })
}

async fn load_failures_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    team: TeamFilter<'_>,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> ApiResult<FailureMetricsView> {
    let rows = sqlx::query(RUN_FAILURE_SQL)
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let mut classes = Vec::new();
    let mut reasons = Vec::new();
    for row in &rows {
        let class_raw: Option<String> = row
            .try_get("failure_class")
            .map_err(|error| database_error(&error))?;
        let Some(class_raw) = class_raw else {
            continue;
        };
        let class = parse_failure_class(&class_raw).ok_or_else(ApiError::internal_error)?;
        let count = row_u64(row, "count")?;
        classes.push((class, count));
        let reason_raw: Option<String> = row
            .try_get("failure_reason")
            .map_err(|error| database_error(&error))?;
        if let Some(reason_raw) = reason_raw {
            let reason = parse_failure_reason(&reason_raw).ok_or_else(ApiError::internal_error)?;
            reasons.push((reason, count));
        }
    }
    Ok(summarize_failures(&classes, &reasons))
}

async fn load_reviews_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    team: TeamFilter<'_>,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> ApiResult<ReviewMetricsView> {
    let row = sqlx::query(REVIEW_SQL)
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_one(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    Ok(ReviewMetricsView {
        total_decisions: row_u64(&row, "total_decisions")?,
        approve: row_u64(&row, "approve")?,
        reject: row_u64(&row, "reject")?,
        request_changes: row_u64(&row, "request_changes")?,
        reviewer_agent: row_u64(&row, "reviewer_agent")?,
        human: row_u64(&row, "human")?,
        system: row_u64(&row, "system")?,
        with_feedback_signature: row_u64(&row, "with_feedback_signature")?,
        distinct_feedback_signatures: row_u64(&row, "distinct_feedback_signatures")?,
    })
}

/// Loads Design Studio activity counts for one project from the same snapshot window.
///
/// Studies, variants, decisions and render jobs are filtered by `created_at` in `[from, to)` and
/// optional team scope through the owning task. Standalone studies have no task and contribute
/// only to the project totals. Decision rows are human decisions; the query only reads durable
/// domain tables (never preview blobs).
#[allow(clippy::too_many_lines)]
async fn load_design_metrics_in_tx(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> ApiResult<DesignMetricsView> {
    let studies = sqlx::query(
        "SELECT COUNT(*)::bigint AS total, \
                COUNT(*) FILTER (WHERE ds.status = 'draft')::bigint AS draft, \
                COUNT(*) FILTER (WHERE ds.status = 'brief_ready')::bigint AS brief_ready, \
                COUNT(*) FILTER (WHERE ds.status = 'rendering')::bigint AS rendering, \
                COUNT(*) FILTER (WHERE ds.status = 'awaiting_decision')::bigint \
                    AS awaiting_decision, \
                COUNT(*) FILTER (WHERE ds.status = 'approved')::bigint AS approved, \
                COUNT(*) FILTER (WHERE ds.status = 'rejected')::bigint AS rejected \
         FROM design_studies ds LEFT JOIN tasks t ON t.id = ds.task_id AND t.project_id = ds.project_id \
         WHERE ds.project_id = $1 AND ds.created_at >= $2 AND ds.created_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4)",
    )
    .bind(project_id)
    .bind(from)
    .bind(to)
    .bind(team_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let variants = sqlx::query(
        "SELECT COUNT(*)::bigint AS total, \
                COUNT(*) FILTER (WHERE v.status = 'ready')::bigint AS ready, \
                COUNT(*) FILTER (WHERE v.status = 'approved')::bigint AS approved, \
                COUNT(*) FILTER (WHERE v.status = 'rejected')::bigint AS rejected \
         FROM design_variants v JOIN design_studies ds ON ds.id = v.study_id \
         LEFT JOIN tasks t ON t.id = ds.task_id AND t.project_id = ds.project_id \
         WHERE ds.project_id = $1 AND v.created_at >= $2 AND v.created_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4)",
    )
    .bind(project_id)
    .bind(from)
    .bind(to)
    .bind(team_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let decisions = sqlx::query(
        "SELECT COUNT(*)::bigint AS total, \
                COUNT(*) FILTER (WHERE d.decision = 'approve_brief')::bigint AS approve_brief, \
                COUNT(*) FILTER (WHERE d.decision = 'approve_variant')::bigint AS approve_variant, \
                COUNT(*) FILTER (WHERE d.decision = 'reject_variant')::bigint AS reject_variant, \
                COUNT(*) FILTER (WHERE d.decision = 'request_revision')::bigint AS request_revision \
         FROM design_decisions d JOIN design_studies ds ON ds.id = d.study_id AND ds.project_id = d.project_id \
         LEFT JOIN tasks t ON t.id = ds.task_id AND t.project_id = ds.project_id \
         WHERE d.project_id = $1 AND d.created_at >= $2 AND d.created_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4)",
    )
    .bind(project_id)
    .bind(from)
    .bind(to)
    .bind(team_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let render_jobs = sqlx::query(
        "SELECT COUNT(*)::bigint AS total, \
                COUNT(*) FILTER (WHERE j.state IN ('queued', 'running'))::bigint AS active, \
                COUNT(*) FILTER (WHERE j.state = 'succeeded')::bigint AS succeeded, \
                COUNT(*) FILTER (WHERE j.state = 'failed')::bigint AS failed, \
                COUNT(*) FILTER (WHERE j.state = 'cancelled')::bigint AS cancelled \
         FROM design_render_jobs j LEFT JOIN tasks t ON t.id = j.task_id AND t.project_id = j.project_id \
         WHERE j.project_id = $1 AND j.created_at >= $2 AND j.created_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4)",
    )
    .bind(project_id)
    .bind(from)
    .bind(to)
    .bind(team_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(DesignMetricsView {
        studies_total: row_u64(&studies, "total")?,
        studies_draft: row_u64(&studies, "draft")?,
        studies_brief_ready: row_u64(&studies, "brief_ready")?,
        studies_rendering: row_u64(&studies, "rendering")?,
        studies_awaiting_decision: row_u64(&studies, "awaiting_decision")?,
        studies_approved: row_u64(&studies, "approved")?,
        studies_rejected: row_u64(&studies, "rejected")?,
        variants_total: row_u64(&variants, "total")?,
        variants_ready: row_u64(&variants, "ready")?,
        variants_approved: row_u64(&variants, "approved")?,
        variants_rejected: row_u64(&variants, "rejected")?,
        decisions_total: row_u64(&decisions, "total")?,
        approve_brief: row_u64(&decisions, "approve_brief")?,
        approve_variant: row_u64(&decisions, "approve_variant")?,
        reject_variant: row_u64(&decisions, "reject_variant")?,
        request_revision: row_u64(&decisions, "request_revision")?,
        render_jobs_total: row_u64(&render_jobs, "total")?,
        render_jobs_active: row_u64(&render_jobs, "active")?,
        render_jobs_succeeded: row_u64(&render_jobs, "succeeded")?,
        render_jobs_failed: row_u64(&render_jobs, "failed")?,
        render_jobs_cancelled: row_u64(&render_jobs, "cancelled")?,
    })
}

#[allow(clippy::too_many_lines)]
async fn load_cost_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    team: TeamFilter<'_>,
    from: OffsetDateTime,
    to: OffsetDateTime,
    bucket: MetricsBucket,
    bounds: &[BucketBounds],
) -> ApiResult<CostMetricsView> {
    let unit = bucket.as_str();
    // Taskless Design generation and Capture chat share the project budget.
    // Include their aggregate usage while excluding them from team breakdowns.
    let sql = format!(
        "SELECT date_trunc('{unit}', s.occurred_at, 'UTC') AS bucket_start, \
                COUNT(*)::bigint AS entries, \
                LEAST(COALESCE(SUM(s.cost_micros), 0), 9223372036854775807)::bigint \
                    AS cost_micros, \
                LEAST(COALESCE(SUM(s.tokens_in), 0), 9223372036854775807)::bigint \
                    AS tokens_in, \
                LEAST(COALESCE(SUM(s.tokens_out), 0), 9223372036854775807)::bigint \
                    AS tokens_out, \
                COUNT(*) FILTER (WHERE s.cost_known)::bigint AS known_cost_entries, \
                COUNT(*) FILTER (WHERE NOT s.cost_known)::bigint AS unknown_cost_entries, \
                COUNT(*) FILTER (WHERE s.tokens_known)::bigint AS known_token_entries, \
                COUNT(*) FILTER (WHERE NOT s.tokens_known)::bigint AS unknown_token_entries \
         FROM spend_ledger s LEFT JOIN tasks t ON t.id = s.task_id AND t.project_id = s.project_id \
         WHERE ($1::uuid IS NULL OR s.project_id = $1) \
           AND s.occurred_at >= $2 AND s.occurred_at < $3 \
           AND ($4::uuid IS NULL OR t.team_id = $4) \
           AND ($5::uuid[] IS NULL OR s.run_id IS NULL OR EXISTS(SELECT 1 FROM runs r \
                WHERE r.id=s.run_id AND r.task_id=t.id \
                  AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5)) \
         GROUP BY 1 ORDER BY 1"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(from)
        .bind(to)
        .bind(team.selected)
        .bind(team.grants)
        .fetch_all(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
    let mut aggregates = Vec::with_capacity(rows.len());
    for row in &rows {
        let bucket_start: OffsetDateTime = row
            .try_get("bucket_start")
            .map_err(|error| database_error(&error))?;
        aggregates.push(CostBucketRow {
            bucket_start: timestamp_from_datetime(bucket_start)?,
            entries: row_u64(row, "entries")?,
            cost_micros: row_u64(row, "cost_micros")?,
            tokens_in: row_u64(row, "tokens_in")?,
            tokens_out: row_u64(row, "tokens_out")?,
            known_cost_entries: row_u64(row, "known_cost_entries")?,
            unknown_cost_entries: row_u64(row, "unknown_cost_entries")?,
            known_token_entries: row_u64(row, "known_token_entries")?,
            unknown_token_entries: row_u64(row, "unknown_token_entries")?,
        });
    }
    Ok(finalize_cost_metrics(bounds, &aggregates))
}

fn wire_loop_state(state: QueueLoopState) -> WireProjectLoopState {
    match state {
        QueueLoopState::Active => WireProjectLoopState::Active,
        QueueLoopState::Paused => WireProjectLoopState::Paused,
        QueueLoopState::Draining => WireProjectLoopState::Draining,
        QueueLoopState::Stopped => WireProjectLoopState::Stopped,
    }
}

#[allow(clippy::too_many_lines)]
async fn load_project_loop_summary_in_tx(
    conn: &mut PgConnection,
    project_id: Uuid,
    team: TeamFilter<'_>,
    tasks: &TaskMetricsView,
    fallback_updated_at: Timestamp,
) -> ApiResult<ProjectLoopSummaryView> {
    let loop_row = sqlx::query(
        "SELECT state, revision, updated_at, stop_reason, stop_detail, stopped_at, deadline_at \
         FROM project_loops WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let (state, revision, updated_at, stop_reason, stop_detail, stopped_at, deadline_at) =
        if let Some(row) = &loop_row {
            let state_raw: String = row
                .try_get("state")
                .map_err(|error| database_error(&error))?;
            let state = QueueLoopState::parse(&state_raw).ok_or_else(ApiError::internal_error)?;
            let revision: i64 = row
                .try_get("revision")
                .map_err(|error| database_error(&error))?;
            let revision = u64::try_from(revision).map_err(|_| ApiError::internal_error())?;
            let updated_raw: OffsetDateTime = row
                .try_get("updated_at")
                .map_err(|error| database_error(&error))?;
            let stop_reason_raw: Option<String> = row
                .try_get("stop_reason")
                .map_err(|error| database_error(&error))?;
            let stop_reason = stop_reason_raw
                .as_deref()
                .map(|raw| ProjectLoopStopReason::parse(raw).ok_or_else(ApiError::internal_error))
                .transpose()?;
            let stop_detail: Option<String> = row
                .try_get("stop_detail")
                .map_err(|error| database_error(&error))?;
            let stopped_at_raw: Option<OffsetDateTime> = row
                .try_get("stopped_at")
                .map_err(|error| database_error(&error))?;
            let deadline_raw: Option<OffsetDateTime> = row
                .try_get("deadline_at")
                .map_err(|error| database_error(&error))?;
            (
                state,
                revision,
                timestamp_from_datetime(updated_raw)?,
                stop_reason,
                stop_detail,
                stopped_at_raw.map(timestamp_from_datetime).transpose()?,
                deadline_raw.map(timestamp_from_datetime).transpose()?,
            )
        } else {
            (
                QueueLoopState::Active,
                0,
                fallback_updated_at,
                None,
                None,
                None,
                None,
            )
        };
    let command_row = sqlx::query(
        "SELECT \
            COUNT(*) FILTER (WHERE status = 'queued')::bigint AS queued_commands, \
            COUNT(*) FILTER (WHERE status IN ('claimed', 'running'))::bigint AS active_commands \
         FROM worker_commands c WHERE c.project_id = $1 \
           AND ($2::uuid IS NULL OR EXISTS (SELECT 1 FROM tasks t \
                 WHERE t.id = c.task_id AND t.project_id = $1 AND t.team_id = $2))
           AND ($3::uuid[] IS NULL OR c.run_id IS NULL OR EXISTS(SELECT 1 FROM runs r
                 WHERE r.id=c.run_id AND r.task_id=c.task_id
                   AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $3))",
    )
    .bind(project_id)
    .bind(team.selected)
    .bind(team.grants)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(ProjectLoopSummaryView {
        state: wire_loop_state(state),
        revision,
        updated_at,
        ready_tasks: tasks.by_status.ready,
        running_tasks: tasks.by_status.running,
        blocked_tasks: tasks.by_status.blocked,
        needs_attention_tasks: tasks.needs_attention_tasks,
        queued_commands: row_u64(&command_row, "queued_commands")?,
        active_commands: row_u64(&command_row, "active_commands")?,
        stop_reason,
        stop_detail: stop_detail.filter(|_| team.grants.is_none()),
        stopped_at,
        deadline_at,
    })
}

#[allow(clippy::too_many_lines)]
async fn load_queue_health_in_tx(
    conn: &mut PgConnection,
    now_ms: i64,
    now: OffsetDateTime,
    tasks: &TaskStatusCountsView,
) -> ApiResult<QueueHealthView> {
    let status_rows = sqlx::query(
        "SELECT status, COUNT(*)::bigint AS count FROM worker_commands GROUP BY status",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut commands = CommandStatusCountsView::default();
    for row in &status_rows {
        let raw: String = row
            .try_get("status")
            .map_err(|error| database_error(&error))?;
        let status = CommandStatus::parse(&raw).ok_or_else(ApiError::internal_error)?;
        let count = row_u64(row, "count")?;
        match status {
            CommandStatus::Queued => commands.queued = add_u64(commands.queued, count),
            CommandStatus::Claimed => commands.claimed = add_u64(commands.claimed, count),
            CommandStatus::Running => commands.running = add_u64(commands.running, count),
            CommandStatus::Completed => commands.completed = add_u64(commands.completed, count),
            CommandStatus::Failed => commands.failed = add_u64(commands.failed, count),
            CommandStatus::Cancelled => commands.cancelled = add_u64(commands.cancelled, count),
        }
        commands.total = add_u64(commands.total, count);
    }
    let lease_row = sqlx::query(
        "SELECT \
            COUNT(*) FILTER (WHERE status IN ('claimed', 'running') \
                AND command_lease_deadline(lease_expires_at, lease_renewed_at, $2) > $1)::bigint AS active_leases, \
            COUNT(*) FILTER (WHERE status IN ('claimed', 'running') \
                AND (lease_expires_at IS NULL OR command_lease_deadline(lease_expires_at, lease_renewed_at, $2) <= $1))::bigint \
                AS expired_leases \
         FROM worker_commands",
    )
    .bind(now)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let active_leases = row_u64(&lease_row, "active_leases")?;
    let expired_leases = row_u64(&lease_row, "expired_leases")?;
    let oldest_row = sqlx::query(
        "SELECT id, created_at FROM worker_commands WHERE status = 'queued' \
         ORDER BY created_at ASC, id ASC LIMIT 1",
    )
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let (oldest_queued_command_id, oldest_queued_at, oldest_queued_age_ms) =
        if let Some(row) = &oldest_row {
            let id: Uuid = row.try_get("id").map_err(|error| database_error(&error))?;
            let created_at: OffsetDateTime = row
                .try_get("created_at")
                .map_err(|error| database_error(&error))?;
            (
                Some(CommandId::from_uuid(id)),
                Some(timestamp_from_datetime(created_at)?),
                Some(age_ms(now_ms, datetime_millis(created_at))),
            )
        } else {
            (None, None, None)
        };
    let stuck_runs: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM runs r \
         WHERE r.status IN ('starting', 'running') \
           AND NOT EXISTS ( \
               SELECT 1 FROM worker_commands c \
               WHERE c.run_id = r.id AND c.status IN ('claimed', 'running') \
                 AND command_lease_deadline(c.lease_expires_at, c.lease_renewed_at, $2) > $1 \
           )",
    )
    .bind(now)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let stuck_runs = u64::try_from(stuck_runs).map_err(|_| ApiError::internal_error())?;
    let loop_rows =
        sqlx::query("SELECT state, COUNT(*)::bigint AS count FROM project_loops GROUP BY state")
            .fetch_all(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?;
    let mut loops = LoopStateCountsView::default();
    for row in &loop_rows {
        let raw: String = row
            .try_get("state")
            .map_err(|error| database_error(&error))?;
        let state = QueueLoopState::parse(&raw).ok_or_else(ApiError::internal_error)?;
        let count = row_u64(row, "count")?;
        match state {
            QueueLoopState::Active => loops.active = add_u64(loops.active, count),
            QueueLoopState::Paused => loops.paused = add_u64(loops.paused, count),
            QueueLoopState::Draining => loops.draining = add_u64(loops.draining, count),
            QueueLoopState::Stopped => loops.stopped = add_u64(loops.stopped, count),
        }
        loops.total = add_u64(loops.total, count);
    }
    Ok(QueueHealthView {
        commands,
        tasks: *tasks,
        active_leases,
        expired_leases,
        pending_recovery: expired_leases,
        oldest_queued_age_ms,
        oldest_queued_at,
        oldest_queued_command_id,
        stuck_runs,
        loops,
    })
}

#[allow(clippy::too_many_lines)]
async fn load_project_summaries_in_tx(
    conn: &mut PgConnection,
) -> ApiResult<Vec<ProjectQueueSummaryView>> {
    let rows = sqlx::query(
        "WITH task_counts AS ( \
            SELECT project_id, \
                COUNT(*) FILTER (WHERE status = 'ready')::bigint AS ready_tasks, \
                COUNT(*) FILTER (WHERE status = 'running')::bigint AS running_tasks, \
                COUNT(*) FILTER (WHERE status = 'blocked')::bigint AS blocked_tasks, \
                COUNT(*) FILTER (WHERE status = 'blocked' OR \
                    (needs_attention_reason IS NOT NULL \
                        AND btrim(needs_attention_reason) <> ''))::bigint \
                    AS needs_attention_tasks \
            FROM tasks WHERE deleted_at IS NULL GROUP BY project_id \
        ), command_counts AS ( \
            SELECT project_id, \
                COUNT(*) FILTER (WHERE status = 'queued')::bigint AS queued_commands, \
                COUNT(*) FILTER (WHERE status IN ('claimed', 'running'))::bigint \
                    AS active_commands \
            FROM worker_commands GROUP BY project_id \
        ), run_counts AS ( \
            SELECT t.project_id, \
                COUNT(*) FILTER (WHERE r.status IN ('starting', 'running', 'waiting_for_approval')) \
                    ::bigint AS active_runs \
            FROM runs r JOIN tasks t ON t.id = r.task_id GROUP BY t.project_id \
        ) \
        SELECT p.id, p.name, p.status, COALESCE(l.state, 'active') AS loop_state, \
            COALESCE(l.revision, 1)::bigint AS loop_revision, \
            l.stop_reason AS loop_stop_reason, l.stop_detail AS loop_stop_detail, \
            l.stopped_at AS loop_stopped_at, l.deadline_at AS loop_deadline_at, \
            COALESCE(tc.ready_tasks, 0)::bigint AS ready_tasks, \
            COALESCE(tc.running_tasks, 0)::bigint AS running_tasks, \
            COALESCE(tc.blocked_tasks, 0)::bigint AS blocked_tasks, \
            COALESCE(tc.needs_attention_tasks, 0)::bigint AS needs_attention_tasks, \
            COALESCE(cc.queued_commands, 0)::bigint AS queued_commands, \
            COALESCE(cc.active_commands, 0)::bigint AS active_commands, \
            COALESCE(rc.active_runs, 0)::bigint AS active_runs \
         FROM projects p \
         LEFT JOIN project_loops l ON l.project_id = p.id \
         LEFT JOIN task_counts tc ON tc.project_id = p.id \
         LEFT JOIN command_counts cc ON cc.project_id = p.id \
         LEFT JOIN run_counts rc ON rc.project_id = p.id \
         WHERE p.deleted_at IS NULL \
         ORDER BY p.id ASC",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut projects = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(|error| database_error(&error))?;
        let name: String = row
            .try_get("name")
            .map_err(|error| database_error(&error))?;
        let status_raw: String = row
            .try_get("status")
            .map_err(|error| database_error(&error))?;
        let project_status = match status_raw.as_str() {
            "active" => ProjectStatus::Active,
            "archived" => ProjectStatus::Archived,
            _ => return Err(ApiError::internal_error()),
        };
        let loop_raw: String = row
            .try_get("loop_state")
            .map_err(|error| database_error(&error))?;
        let loop_state = QueueLoopState::parse(&loop_raw).ok_or_else(ApiError::internal_error)?;
        let loop_revision: i64 = row
            .try_get("loop_revision")
            .map_err(|error| database_error(&error))?;
        let loop_revision = u64::try_from(loop_revision).map_err(|_| ApiError::internal_error())?;
        let loop_stop_reason_raw: Option<String> = row
            .try_get("loop_stop_reason")
            .map_err(|error| database_error(&error))?;
        let loop_stop_reason = loop_stop_reason_raw
            .as_deref()
            .map(|raw| ProjectLoopStopReason::parse(raw).ok_or_else(ApiError::internal_error))
            .transpose()?;
        let loop_stop_detail: Option<String> = row
            .try_get("loop_stop_detail")
            .map_err(|error| database_error(&error))?;
        let loop_stopped_at: Option<OffsetDateTime> = row
            .try_get("loop_stopped_at")
            .map_err(|error| database_error(&error))?;
        let loop_deadline_at: Option<OffsetDateTime> = row
            .try_get("loop_deadline_at")
            .map_err(|error| database_error(&error))?;
        projects.push(ProjectQueueSummaryView {
            project_id: ProjectId::from_uuid(id),
            project_name: redact_bounded(&name, 200),
            project_status,
            loop_state: wire_loop_state(loop_state),
            loop_revision,
            ready_tasks: row_u64(row, "ready_tasks")?,
            running_tasks: row_u64(row, "running_tasks")?,
            blocked_tasks: row_u64(row, "blocked_tasks")?,
            needs_attention_tasks: row_u64(row, "needs_attention_tasks")?,
            queued_commands: row_u64(row, "queued_commands")?,
            active_commands: row_u64(row, "active_commands")?,
            active_runs: row_u64(row, "active_runs")?,
            loop_stop_reason,
            loop_stop_detail,
            loop_stopped_at: loop_stopped_at.map(timestamp_from_datetime).transpose()?,
            loop_deadline_at: loop_deadline_at.map(timestamp_from_datetime).transpose()?,
        });
    }
    Ok(projects)
}
