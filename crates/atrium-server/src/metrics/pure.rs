//! Pure metrics read-model helpers: UTC window/bucket math, aggregation formulas and overflow-safe
//! sums with explicit clock values and no I/O.
//!
//! Window semantics are half-open `[from, to)` in UTC. Buckets are UTC aligned (hour or day) and
//! every bucket intersecting the window is returned, in order, zero-initialized so empty windows
//! produce zero-valued series. Edge buckets are clipped by the window filter: rows are selected by
//! `from <= timestamp < to` before bucket grouping.
//!
//! All arithmetic is deterministic and overflow-safe: sums saturate at `u64::MAX`, durations clamp
//! to non-negative integer milliseconds, and bucket arithmetic uses checked operations.

use std::collections::{BTreeMap, BTreeSet};

use atrium_contracts::metrics::{
    CostBucketView, CostMetricsView, FailureMetricsView, FailureReasonCountView,
    MAX_METRICS_BUCKETS, MetricsBucket, MetricsQuery, MetricsWindow, RunDurationMetricsView,
    RunMetricsView, RunStatusCountsView, TaskMetricsView, TaskStatusCountsView,
    ThroughputBucketView, VerifyMetricsView, WorkerHealthStatus, WorkerHealthSummaryView,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use atrium_core::{FailureClass, FailureReason, RunStatus, TaskStatus};

use crate::queue::WorkerStatus;

/// One UTC bucket boundary pair with canonical timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BucketBounds {
    /// Inclusive bucket start.
    pub start: Timestamp,
    /// Exclusive bucket end.
    pub end: Timestamp,
}

/// Resolved window plus its zero-initialized-safe bucket bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedMetricsWindow {
    /// Wire window echoed in responses.
    pub window: MetricsWindow,
    /// Ordered UTC bucket boundaries intersecting the window.
    pub buckets: Vec<BucketBounds>,
}

/// Returns integer milliseconds since the Unix epoch for `now` (UTC).
#[must_use]
pub fn clock_millis(now: time::OffsetDateTime) -> i64 {
    i64::try_from(now.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

/// Floors `ms` to the start of its UTC bucket for `bucket`.
#[must_use]
pub fn floor_bucket_ms(ms: i64, bucket: MetricsBucket) -> i64 {
    let step = bucket.step_ms();
    ms.div_euclid(step).saturating_mul(step)
}

/// Returns the exclusive end boundary of the UTC bucket containing `ms`.
#[must_use]
pub fn next_bucket_boundary_ms(ms: i64, bucket: MetricsBucket) -> i64 {
    floor_bucket_ms(ms, bucket).saturating_add(bucket.step_ms())
}

/// Counts UTC-aligned buckets intersecting `[from_ms, to_ms)`.
///
/// Returns `None` when the range is empty/reversed or arithmetic overflows.
#[must_use]
pub fn count_buckets(from_ms: i64, to_ms: i64, bucket: MetricsBucket) -> Option<u32> {
    if from_ms >= to_ms {
        return None;
    }
    let step = bucket.step_ms();
    let first = from_ms.div_euclid(step);
    let rem = to_ms.rem_euclid(step);
    let last_exclusive = to_ms.div_euclid(step).checked_add(i64::from(rem != 0))?;
    let count = last_exclusive.checked_sub(first)?;
    u32::try_from(count).ok()
}

/// Resolves a metrics query against explicit `now_ms`:
///
/// - `to` defaults to the next UTC bucket boundary after `now_ms` (end of the current bucket).
/// - `from` defaults to `to - default_bucket_count * step` (24 hourly or 7 daily buckets).
/// - explicit windows are validated for `from < to` and at most [`MAX_METRICS_BUCKETS`] buckets.
///
/// # Errors
///
/// Returns deterministic query-location validation issues for reversed/empty windows, too many
/// buckets or timestamp overflow.
pub fn resolve_metrics_window(
    now_ms: i64,
    query: &MetricsQuery,
) -> Result<ResolvedMetricsWindow, Vec<ValidationIssue>> {
    let bucket = query.bucket.unwrap_or(MetricsBucket::Hour);
    let step = bucket.step_ms();
    let default_from_issue = |code: &str, message: &str| -> Vec<ValidationIssue> {
        vec![ValidationIssue::query("/from", code, message)]
    };
    let to_ms = if let Some(to) = query.to {
        to.unix_millis()
    } else {
        next_bucket_boundary_ms(now_ms, bucket)
    };
    let from_ms = if let Some(from) = query.from {
        from.unix_millis()
    } else {
        let width = i64::from(bucket.default_bucket_count())
            .checked_mul(step)
            .ok_or_else(|| default_from_issue("out_of_range", "Default window is out of range."))?;
        to_ms
            .checked_sub(width)
            .ok_or_else(|| default_from_issue("out_of_range", "Window start is out of range."))?
    };
    if from_ms >= to_ms {
        return Err(vec![ValidationIssue::query(
            "/to",
            "invalid_range",
            "`to` must be greater than `from`.",
        )]);
    }
    let bucket_count = count_buckets(from_ms, to_ms, bucket).ok_or_else(|| {
        vec![ValidationIssue::query(
            "/to",
            "invalid_range",
            "Metrics window is out of range.",
        )]
    })?;
    if bucket_count > MAX_METRICS_BUCKETS {
        return Err(vec![ValidationIssue::query(
            "/to",
            "too_many_buckets",
            format!("Window must contain at most {MAX_METRICS_BUCKETS} buckets."),
        )]);
    }
    let from = Timestamp::from_unix_millis(from_ms).map_err(|_| {
        vec![ValidationIssue::query(
            "/from",
            "out_of_range",
            "Window start is out of range.",
        )]
    })?;
    let to = Timestamp::from_unix_millis(to_ms).map_err(|_| {
        vec![ValidationIssue::query(
            "/to",
            "out_of_range",
            "Window end is out of range.",
        )]
    })?;
    let mut buckets = Vec::with_capacity(usize::try_from(bucket_count).unwrap_or(0));
    let mut start_ms = floor_bucket_ms(from_ms, bucket);
    while start_ms < to_ms {
        let end_ms = start_ms.checked_add(step).ok_or_else(|| {
            vec![ValidationIssue::query(
                "/to",
                "out_of_range",
                "Window bucket end is out of range.",
            )]
        })?;
        let start = Timestamp::from_unix_millis(start_ms).map_err(|_| {
            vec![ValidationIssue::query(
                "/from",
                "out_of_range",
                "Window bucket start is out of range.",
            )]
        })?;
        let end = Timestamp::from_unix_millis(end_ms).map_err(|_| {
            vec![ValidationIssue::query(
                "/to",
                "out_of_range",
                "Window bucket end is out of range.",
            )]
        })?;
        buckets.push(BucketBounds { start, end });
        start_ms = end_ms;
    }
    Ok(ResolvedMetricsWindow {
        window: MetricsWindow { from, to, bucket },
        buckets,
    })
}

/// Overflow-safe sum of non-negative `u64` values, saturating at `u64::MAX`.
#[must_use]
pub fn sum_u64<I>(values: I) -> u64
where
    I: IntoIterator<Item = u64>,
{
    values.into_iter().fold(0_u64, u64::saturating_add)
}

/// Overflow-safe addition of two non-negative `u64` values.
#[must_use]
pub const fn add_u64(left: u64, right: u64) -> u64 {
    left.saturating_add(right)
}

/// Integer average of `total` over `count` (0 when `count` is 0).
#[must_use]
pub const fn average_u64(total: u64, count: u64) -> u64 {
    match total.checked_div(count) {
        Some(value) => value,
        None => 0,
    }
}

/// Non-negative duration in milliseconds when both timestamps exist and are ordered.
#[must_use]
pub fn duration_ms(started_ms: Option<i64>, finished_ms: Option<i64>) -> Option<u64> {
    let (started, finished) = (started_ms?, finished_ms?);
    if finished < started {
        return None;
    }
    u64::try_from(finished - started).ok()
}

/// Minimal per-run fact for pure run-metrics aggregation tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunMetricFact {
    /// Task key used for distinct task counting.
    pub task_key: u64,
    /// Run status.
    pub status: RunStatus,
    /// Sequential attempt number.
    pub attempt_number: u32,
    /// Verify exit code when recorded.
    pub verify_exit_code: Option<i32>,
    /// Whether the latest stored task receipt reports a verification timeout.
    pub verify_timed_out: bool,
    /// True when a merge commit is recorded.
    pub merged: bool,
    /// Start timestamp in Unix milliseconds.
    pub started_at_ms: Option<i64>,
    /// Finish timestamp in Unix milliseconds.
    pub finished_at_ms: Option<i64>,
}

/// Aggregates run metrics from explicit facts using the same formulas as the SQL aggregate.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn aggregate_run_metrics(facts: &[RunMetricFact]) -> RunMetricsView {
    let mut by_status = RunStatusCountsView::default();
    let mut tasks = BTreeSet::new();
    let mut retry_runs = 0_u64;
    let mut max_attempt_number = 0_u32;
    let mut verify = VerifyMetricsView::default();
    let mut started_runs = 0_u64;
    let mut finished_runs = 0_u64;
    let mut timed_runs = 0_u64;
    let mut total_ms = 0_u64;
    let mut max_ms = 0_u64;
    let mut merged_runs = 0_u64;
    for fact in facts {
        match fact.status {
            RunStatus::Starting => by_status.starting = add_u64(by_status.starting, 1),
            RunStatus::Running => by_status.running = add_u64(by_status.running, 1),
            RunStatus::WaitingForApproval => {
                by_status.waiting_for_approval = add_u64(by_status.waiting_for_approval, 1);
            }
            RunStatus::Succeeded => by_status.succeeded = add_u64(by_status.succeeded, 1),
            RunStatus::Failed => by_status.failed = add_u64(by_status.failed, 1),
            RunStatus::Cancelled => by_status.cancelled = add_u64(by_status.cancelled, 1),
        }
        tasks.insert(fact.task_key);
        if fact.attempt_number > 1 {
            retry_runs = add_u64(retry_runs, 1);
        }
        max_attempt_number = max_attempt_number.max(fact.attempt_number);
        match (fact.verify_timed_out, fact.verify_exit_code) {
            (false, None) => verify.not_run = add_u64(verify.not_run, 1),
            (false, Some(0)) => verify.passed = add_u64(verify.passed, 1),
            _ => verify.failed = add_u64(verify.failed, 1),
        }
        if fact.started_at_ms.is_some() {
            started_runs = add_u64(started_runs, 1);
        }
        if fact.finished_at_ms.is_some() {
            finished_runs = add_u64(finished_runs, 1);
        }
        if let Some(duration) = duration_ms(fact.started_at_ms, fact.finished_at_ms) {
            timed_runs = add_u64(timed_runs, 1);
            total_ms = add_u64(total_ms, duration);
            max_ms = max_ms.max(duration);
        }
        if fact.merged {
            merged_runs = add_u64(merged_runs, 1);
        }
    }
    let total = u64::try_from(facts.len()).unwrap_or(u64::MAX);
    by_status.total = total;
    verify.total = add_u64(add_u64(verify.passed, verify.failed), verify.not_run);
    let completed_runs = add_u64(
        add_u64(by_status.succeeded, by_status.failed),
        by_status.cancelled,
    );
    let active_runs = add_u64(
        add_u64(by_status.starting, by_status.running),
        by_status.waiting_for_approval,
    );
    RunMetricsView {
        total_runs: total,
        tasks_with_runs: u64::try_from(tasks.len()).unwrap_or(u64::MAX),
        by_status,
        active_runs,
        retry_runs,
        max_attempt_number,
        verify,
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
    }
}

/// Minimal per-task fact for pure task-metrics aggregation tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskMetricFact {
    /// Task status.
    pub status: TaskStatus,
    /// True when the task needs attention (`blocked` or attention reason set).
    pub needs_attention: bool,
    /// Persisted same-signature streak.
    pub same_signature_streak: u32,
    /// True when a feedback signature is recorded.
    pub has_feedback_signature: bool,
    /// Agent attempts spent.
    pub attempts_used: u64,
    /// Infrastructure attempts spent.
    pub infra_attempts: u64,
}

/// Aggregates current task snapshot counters from explicit facts.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn aggregate_task_metrics(facts: &[TaskMetricFact]) -> TaskMetricsView {
    let mut by_status = TaskStatusCountsView::default();
    let mut needs_attention_tasks = 0_u64;
    let mut repeated_failure_tasks = 0_u64;
    let mut tasks_with_feedback_signature = 0_u64;
    let mut tasks_with_agent_attempts = 0_u64;
    let mut tasks_with_infra_attempts = 0_u64;
    let mut agent_attempts_total = 0_u64;
    let mut infra_attempts_total = 0_u64;
    for fact in facts {
        match fact.status {
            TaskStatus::Backlog => by_status.backlog = add_u64(by_status.backlog, 1),
            TaskStatus::Ready => by_status.ready = add_u64(by_status.ready, 1),
            TaskStatus::Running => by_status.running = add_u64(by_status.running, 1),
            TaskStatus::Review => by_status.review = add_u64(by_status.review, 1),
            TaskStatus::Done => by_status.done = add_u64(by_status.done, 1),
            TaskStatus::Blocked => by_status.blocked = add_u64(by_status.blocked, 1),
            TaskStatus::Cancelled => by_status.cancelled = add_u64(by_status.cancelled, 1),
        }
        if fact.needs_attention {
            needs_attention_tasks = add_u64(needs_attention_tasks, 1);
        }
        if fact.same_signature_streak > 1 {
            repeated_failure_tasks = add_u64(repeated_failure_tasks, 1);
        }
        if fact.has_feedback_signature {
            tasks_with_feedback_signature = add_u64(tasks_with_feedback_signature, 1);
        }
        if fact.attempts_used > 0 {
            tasks_with_agent_attempts = add_u64(tasks_with_agent_attempts, 1);
        }
        if fact.infra_attempts > 0 {
            tasks_with_infra_attempts = add_u64(tasks_with_infra_attempts, 1);
        }
        agent_attempts_total = add_u64(agent_attempts_total, fact.attempts_used);
        infra_attempts_total = add_u64(infra_attempts_total, fact.infra_attempts);
    }
    let total = u64::try_from(facts.len()).unwrap_or(u64::MAX);
    by_status.total = total;
    TaskMetricsView {
        total_tasks: total,
        by_status,
        blocked_tasks: by_status.blocked,
        needs_attention_tasks,
        repeated_failure_tasks,
        tasks_with_feedback_signature,
        tasks_with_agent_attempts,
        tasks_with_infra_attempts,
        agent_attempts_total,
        infra_attempts_total,
    }
}

/// Aggregates failure classification split from stored class/reason counts.
#[must_use]
pub fn summarize_failures(
    classes: &[(FailureClass, u64)],
    reasons: &[(FailureReason, u64)],
) -> FailureMetricsView {
    let count_for = |wanted: FailureClass| -> u64 {
        sum_u64(
            classes
                .iter()
                .filter(|(class, _)| *class == wanted)
                .map(|(_, count)| *count),
        )
    };
    let infrastructure = count_for(FailureClass::Infrastructure);
    let task_attributable = count_for(FailureClass::TaskAttributable);
    let review_rejection = count_for(FailureClass::ReviewRejection);
    let configuration = count_for(FailureClass::Configuration);
    let non_infrastructure = add_u64(add_u64(task_attributable, review_rejection), configuration);
    let classified_failures = add_u64(infrastructure, non_infrastructure);
    let mut merged: BTreeMap<FailureReason, u64> = BTreeMap::new();
    for (reason, count) in reasons {
        let entry = merged.entry(*reason).or_insert(0);
        *entry = add_u64(*entry, *count);
    }
    let by_reason = merged
        .into_iter()
        .map(|(reason, count)| FailureReasonCountView {
            reason: reason.into(),
            count,
        })
        .collect();
    FailureMetricsView {
        classified_failures,
        infrastructure,
        task_attributable,
        review_rejection,
        configuration,
        non_infrastructure,
        by_reason,
    }
}

/// One aggregated throughput SQL bucket row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThroughputStartedRow {
    /// UTC bucket start timestamp.
    pub bucket_start: Timestamp,
    /// Number of runs started in the bucket.
    pub count: u64,
}

/// One aggregated finished-runs SQL bucket row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThroughputFinishedRow {
    /// UTC bucket start timestamp.
    pub bucket_start: Timestamp,
    /// Terminal run status in the bucket.
    pub status: RunStatus,
    /// Number of runs finished in the bucket with this status.
    pub count: u64,
}

/// Builds the zero-initialized throughput series and merges grouped rows by bucket start.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn finalize_throughput_buckets(
    buckets: &[BucketBounds],
    started_rows: &[ThroughputStartedRow],
    finished_rows: &[ThroughputFinishedRow],
) -> Vec<ThroughputBucketView> {
    let index: BTreeMap<i64, usize> = buckets
        .iter()
        .enumerate()
        .map(|(idx, bounds)| (bounds.start.unix_millis(), idx))
        .collect();
    let mut result: Vec<ThroughputBucketView> = buckets
        .iter()
        .map(|bounds| ThroughputBucketView {
            bucket_start: bounds.start,
            bucket_end: bounds.end,
            runs_started: 0,
            runs_finished: 0,
            runs_succeeded: 0,
            runs_failed: 0,
            runs_cancelled: 0,
        })
        .collect();
    for row in started_rows {
        if let Some(&idx) = index.get(&row.bucket_start.unix_millis()) {
            result[idx].runs_started = add_u64(result[idx].runs_started, row.count);
        }
    }
    for row in finished_rows {
        if let Some(&idx) = index.get(&row.bucket_start.unix_millis()) {
            let bucket = &mut result[idx];
            bucket.runs_finished = add_u64(bucket.runs_finished, row.count);
            match row.status {
                RunStatus::Succeeded => {
                    bucket.runs_succeeded = add_u64(bucket.runs_succeeded, row.count);
                }
                RunStatus::Failed => bucket.runs_failed = add_u64(bucket.runs_failed, row.count),
                RunStatus::Cancelled => {
                    bucket.runs_cancelled = add_u64(bucket.runs_cancelled, row.count);
                }
                RunStatus::Starting | RunStatus::Running | RunStatus::WaitingForApproval => {}
            }
        }
    }
    result
}

/// One aggregated spend-ledger bucket row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostBucketRow {
    /// UTC bucket start timestamp.
    pub bucket_start: Timestamp,
    /// Ledger entries in the bucket.
    pub entries: u64,
    /// Sum of `cost_micros`.
    pub cost_micros: u64,
    /// Sum of `tokens_in`.
    pub tokens_in: u64,
    /// Sum of `tokens_out`.
    pub tokens_out: u64,
    /// Entries with known cost.
    pub known_cost_entries: u64,
    /// Entries with unknown cost.
    pub unknown_cost_entries: u64,
    /// Entries with known tokens.
    pub known_token_entries: u64,
    /// Entries with unknown tokens.
    pub unknown_token_entries: u64,
}

/// Builds the zero-initialized cost series and totals using overflow-safe sums.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn finalize_cost_metrics(buckets: &[BucketBounds], rows: &[CostBucketRow]) -> CostMetricsView {
    let index: BTreeMap<i64, usize> = buckets
        .iter()
        .enumerate()
        .map(|(idx, bounds)| (bounds.start.unix_millis(), idx))
        .collect();
    let mut result: Vec<CostBucketView> = buckets
        .iter()
        .map(|bounds| CostBucketView {
            bucket_start: bounds.start,
            bucket_end: bounds.end,
            entries: 0,
            cost_micros: 0,
            tokens_in: 0,
            tokens_out: 0,
            total_tokens: 0,
            known_cost_entries: 0,
            unknown_cost_entries: 0,
            known_token_entries: 0,
            unknown_token_entries: 0,
        })
        .collect();
    for row in rows {
        if let Some(&idx) = index.get(&row.bucket_start.unix_millis()) {
            let bucket = &mut result[idx];
            bucket.entries = add_u64(bucket.entries, row.entries);
            bucket.cost_micros = add_u64(bucket.cost_micros, row.cost_micros);
            bucket.tokens_in = add_u64(bucket.tokens_in, row.tokens_in);
            bucket.tokens_out = add_u64(bucket.tokens_out, row.tokens_out);
            bucket.total_tokens = add_u64(bucket.tokens_in, bucket.tokens_out);
            bucket.known_cost_entries = add_u64(bucket.known_cost_entries, row.known_cost_entries);
            bucket.unknown_cost_entries =
                add_u64(bucket.unknown_cost_entries, row.unknown_cost_entries);
            bucket.known_token_entries =
                add_u64(bucket.known_token_entries, row.known_token_entries);
            bucket.unknown_token_entries =
                add_u64(bucket.unknown_token_entries, row.unknown_token_entries);
        }
    }
    let entries = sum_u64(result.iter().map(|bucket| bucket.entries));
    let cost_micros = sum_u64(result.iter().map(|bucket| bucket.cost_micros));
    let tokens_in = sum_u64(result.iter().map(|bucket| bucket.tokens_in));
    let tokens_out = sum_u64(result.iter().map(|bucket| bucket.tokens_out));
    let known_cost_entries = sum_u64(result.iter().map(|bucket| bucket.known_cost_entries));
    let unknown_cost_entries = sum_u64(result.iter().map(|bucket| bucket.unknown_cost_entries));
    let known_token_entries = sum_u64(result.iter().map(|bucket| bucket.known_token_entries));
    let unknown_token_entries = sum_u64(result.iter().map(|bucket| bucket.unknown_token_entries));
    CostMetricsView {
        entries,
        cost_micros,
        tokens_in,
        tokens_out,
        total_tokens: add_u64(tokens_in, tokens_out),
        known_cost_entries,
        unknown_cost_entries,
        known_token_entries,
        unknown_token_entries,
        by_bucket: result,
    }
}

/// Minimal worker fact for pure effective status/summary classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerHealthFact {
    /// Stored worker runtime status.
    pub status: WorkerStatus,
    /// True when the worker registration is revoked.
    pub revoked: bool,
    /// Last heartbeat timestamp in Unix milliseconds.
    pub last_heartbeat_at_ms: Option<i64>,
    /// Registration timestamp in Unix milliseconds.
    pub registered_at_ms: i64,
    /// Stored stale-build flag.
    pub stale_build: bool,
    /// Advertised capacity slots.
    pub capacity_slots: u64,
    /// Command slots in use, excluding independent Git work.
    pub used_slots: u64,
    /// Active command and Git leases held by the worker.
    pub active_leases: u64,
}

/// Computes the effective Ops worker health status at explicit `now_ms`.
///
/// Precedence: revoked, then offline (stored offline or heartbeat/registration at or before
/// `now - offline_after`), then draining/updating/degraded, then busy/idle.
#[must_use]
pub fn effective_worker_status(
    fact: &WorkerHealthFact,
    now_ms: i64,
    offline_after_ms: i64,
) -> WorkerHealthStatus {
    if fact.revoked {
        return WorkerHealthStatus::Revoked;
    }
    let reference = fact.last_heartbeat_at_ms.unwrap_or(fact.registered_at_ms);
    let threshold = i128::from(now_ms) - i128::from(offline_after_ms);
    let stale = i128::from(reference) <= threshold;
    if fact.status == WorkerStatus::Offline || stale {
        return WorkerHealthStatus::Offline;
    }
    match fact.status {
        WorkerStatus::Draining => WorkerHealthStatus::Draining,
        WorkerStatus::Updating => WorkerHealthStatus::Updating,
        WorkerStatus::Degraded => WorkerHealthStatus::Degraded,
        WorkerStatus::Busy => WorkerHealthStatus::Busy,
        WorkerStatus::Idle | WorkerStatus::Offline => WorkerHealthStatus::Idle,
    }
}

/// Aggregates worker health summary counters with overflow-safe sums.
#[must_use]
pub fn summarize_worker_health(
    entries: &[(WorkerHealthStatus, WorkerHealthFact)],
) -> WorkerHealthSummaryView {
    let mut summary = WorkerHealthSummaryView::default();
    for (effective, fact) in entries {
        summary.registered = add_u64(summary.registered, 1);
        match effective {
            WorkerHealthStatus::Idle => {
                summary.idle = add_u64(summary.idle, 1);
                summary.online = add_u64(summary.online, 1);
            }
            WorkerHealthStatus::Busy => {
                summary.busy = add_u64(summary.busy, 1);
                summary.online = add_u64(summary.online, 1);
            }
            WorkerHealthStatus::Draining => {
                summary.draining = add_u64(summary.draining, 1);
            }
            WorkerHealthStatus::Updating => {
                summary.updating = add_u64(summary.updating, 1);
            }
            WorkerHealthStatus::Degraded => {
                summary.degraded = add_u64(summary.degraded, 1);
            }
            WorkerHealthStatus::Offline => {
                summary.offline = add_u64(summary.offline, 1);
            }
            WorkerHealthStatus::Revoked => {
                summary.revoked = add_u64(summary.revoked, 1);
            }
        }
        if !matches!(effective, WorkerHealthStatus::Revoked) && fact.stale_build {
            summary.stale_build = add_u64(summary.stale_build, 1);
        }
        if matches!(
            effective,
            WorkerHealthStatus::Idle
                | WorkerHealthStatus::Busy
                | WorkerHealthStatus::Draining
                | WorkerHealthStatus::Updating
                | WorkerHealthStatus::Degraded
        ) {
            summary.total_capacity_slots =
                add_u64(summary.total_capacity_slots, fact.capacity_slots);
        }
        summary.used_slots = add_u64(summary.used_slots, fact.used_slots);
        summary.active_leases = add_u64(summary.active_leases, fact.active_leases);
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_facts_produce_zero_metrics() {
        let runs = aggregate_run_metrics(&[]);
        assert_eq!(runs.total_runs, 0);
        assert!(runs.by_status.is_consistent());
        assert_eq!(runs.tasks_with_runs, 0);
        assert_eq!(runs.durations.average_ms, 0);
        let tasks = aggregate_task_metrics(&[]);
        assert_eq!(tasks.total_tasks, 0);
        assert!(tasks.by_status.is_consistent());
        let failures = summarize_failures(&[], &[]);
        assert_eq!(failures.classified_failures, 0);
        let buckets = resolve_metrics_window(
            0,
            &MetricsQuery {
                from: Some(Timestamp::parse("2026-12-15T10:00:00.000Z").expect("ts")),
                to: Some(Timestamp::parse("2026-12-15T12:00:00.000Z").expect("ts")),
                bucket: Some(MetricsBucket::Hour),
                team_id: None,
            },
        )
        .expect("window");
        let throughput = finalize_throughput_buckets(&buckets.buckets, &[], &[]);
        assert_eq!(throughput.len(), 2);
        assert!(throughput.iter().all(|bucket| bucket.runs_finished == 0));
        let cost = finalize_cost_metrics(&buckets.buckets, &[]);
        assert_eq!(cost.entries, 0);
        assert_eq!(cost.total_tokens, 0);
        assert_eq!(cost.by_bucket.len(), 2);
    }

    #[test]
    fn saturating_sums_do_not_overflow() {
        assert_eq!(add_u64(u64::MAX, 5), u64::MAX);
        assert_eq!(sum_u64([u64::MAX, 1, 2]), u64::MAX);
        assert_eq!(average_u64(10, 4), 2);
        assert_eq!(average_u64(10, 0), 0);
    }
}
