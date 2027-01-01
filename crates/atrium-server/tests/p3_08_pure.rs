//! P3-08 layer-1 pure tests: explicit-clock UTC bucket/window math, aggregation formulas,
//! overflow safety, empty/zero behavior and filter/window validation (no DB, no sleeps).

#![allow(
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::field_reassign_with_default
)]

use atrium_contracts::metrics::{
    DAY_BUCKET_MS, HOUR_BUCKET_MS, MAX_METRICS_BUCKETS, MetricsBucket, MetricsQuery,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationLocation;
use atrium_core::{FailureClass, FailureReason, RunStatus, TaskStatus};
use atrium_server::metrics::pure::{
    BucketBounds, CostBucketRow, RunMetricFact, TaskMetricFact, ThroughputFinishedRow,
    ThroughputStartedRow, WorkerHealthFact, add_u64, aggregate_run_metrics, aggregate_task_metrics,
    average_u64, clock_millis, count_buckets, duration_ms, effective_worker_status,
    finalize_cost_metrics, finalize_throughput_buckets, floor_bucket_ms, next_bucket_boundary_ms,
    resolve_metrics_window, sum_u64, summarize_failures, summarize_worker_health,
};
use atrium_server::queue::WorkerStatus;
use time::OffsetDateTime;

fn ms(value: &str) -> i64 {
    Timestamp::parse(value)
        .expect("canonical timestamp")
        .unix_millis()
}

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("canonical timestamp")
}

fn datetime(value: &str) -> OffsetDateTime {
    datetime_ms(ms(value))
}

fn datetime_ms(value: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(value) * 1_000_000)
        .expect("offset datetime")
}

fn bounds_from(from: &str, to: &str, bucket: MetricsBucket) -> Vec<BucketBounds> {
    resolve_metrics_window(
        0,
        &MetricsQuery {
            team_id: None,
            from: Some(ts(from)),
            to: Some(ts(to)),
            bucket: Some(bucket),
        },
    )
    .expect("valid window")
    .buckets
}

#[test]
fn utc_hour_and_day_bucket_boundaries_are_aligned_and_deterministic() {
    let now_ms = ms("2026-12-15T12:35:56.789Z");
    assert_eq!(clock_millis(datetime("2026-12-15T12:35:56.789Z")), now_ms);
    assert_eq!(
        floor_bucket_ms(now_ms, MetricsBucket::Hour),
        ms("2026-12-15T12:00:00.000Z")
    );
    assert_eq!(
        next_bucket_boundary_ms(now_ms, MetricsBucket::Hour),
        ms("2026-12-15T13:00:00.000Z")
    );
    assert_eq!(
        floor_bucket_ms(now_ms, MetricsBucket::Day),
        ms("2026-12-15T00:00:00.000Z")
    );
    assert_eq!(
        next_bucket_boundary_ms(now_ms, MetricsBucket::Day),
        ms("2026-12-16T00:00:00.000Z")
    );

    // Exact boundary maps to the start of that bucket and next boundary is one step later.
    let midnight = ms("2026-12-16T00:00:00.000Z");
    assert_eq!(floor_bucket_ms(midnight, MetricsBucket::Day), midnight);
    assert_eq!(
        next_bucket_boundary_ms(midnight, MetricsBucket::Day),
        ms("2026-12-17T00:00:00.000Z")
    );

    // Month/year rollover and leap day.
    let new_year_eve = ms("2026-12-31T23:59:59.999Z");
    assert_eq!(
        next_bucket_boundary_ms(new_year_eve, MetricsBucket::Day),
        ms("2027-01-01T00:00:00.000Z")
    );
    assert_eq!(
        next_bucket_boundary_ms(new_year_eve, MetricsBucket::Hour),
        ms("2027-01-01T00:00:00.000Z")
    );
    let leap_day = ms("2028-02-29T12:00:00.000Z");
    assert_eq!(
        next_bucket_boundary_ms(leap_day, MetricsBucket::Day),
        ms("2028-03-01T00:00:00.000Z")
    );

    // Pre-epoch timestamps floor correctly with Euclidean division (no drift to a later bucket).
    let pre_epoch = ms("1969-12-31T23:30:00.000Z");
    assert_eq!(
        floor_bucket_ms(pre_epoch, MetricsBucket::Hour),
        ms("1969-12-31T23:00:00.000Z")
    );
    assert_eq!(
        floor_bucket_ms(pre_epoch, MetricsBucket::Day),
        ms("1969-12-31T00:00:00.000Z")
    );

    // Bucket width constants are exactly one hour/day.
    assert_eq!(HOUR_BUCKET_MS, 3_600_000);
    assert_eq!(DAY_BUCKET_MS, 86_400_000);
}

#[test]
fn default_windows_are_bounded_and_partial_bounds_resolve_deterministically() {
    let now = ms("2026-12-15T12:35:56.789Z");

    let default_hour = resolve_metrics_window(now, &MetricsQuery::default()).expect("default hour");
    assert_eq!(default_hour.window.bucket, MetricsBucket::Hour);
    assert_eq!(default_hour.window.to, ts("2026-12-15T13:00:00.000Z"));
    assert_eq!(default_hour.window.from, ts("2026-12-14T13:00:00.000Z"));
    assert_eq!(default_hour.buckets.len(), 24);

    let default_day = resolve_metrics_window(
        now,
        &MetricsQuery {
            bucket: Some(MetricsBucket::Day),
            ..MetricsQuery::default()
        },
    )
    .expect("default day");
    assert_eq!(default_day.window.to, ts("2026-12-16T00:00:00.000Z"));
    assert_eq!(default_day.window.from, ts("2026-12-09T00:00:00.000Z"));
    assert_eq!(default_day.buckets.len(), 7);
    assert_eq!(default_day.buckets[0].start, ts("2026-12-09T00:00:00.000Z"));
    assert_eq!(default_day.buckets[6].end, ts("2026-12-16T00:00:00.000Z"));

    // Only `from`: `to` is the end of the current bucket at now.
    let only_from = resolve_metrics_window(
        now,
        &MetricsQuery {
            team_id: None,
            from: Some(ts("2026-12-15T11:00:00.000Z")),
            to: None,
            bucket: None,
        },
    )
    .expect("only from");
    assert_eq!(only_from.window.from, ts("2026-12-15T11:00:00.000Z"));
    assert_eq!(only_from.window.to, ts("2026-12-15T13:00:00.000Z"));
    assert_eq!(only_from.buckets.len(), 2);

    // Only `to`: `from` defaults to the configured default bucket count before `to`.
    let only_to = resolve_metrics_window(
        now,
        &MetricsQuery {
            team_id: None,
            from: None,
            to: Some(ts("2026-12-15T10:00:00.000Z")),
            bucket: Some(MetricsBucket::Day),
        },
    )
    .expect("only to");
    assert_eq!(only_to.window.to, ts("2026-12-15T10:00:00.000Z"));
    assert_eq!(only_to.window.from, ts("2026-12-08T10:00:00.000Z"));
    // Window [Dec 8 10:00, Dec 15 10:00) intersects 8 UTC day buckets (Dec 8..15).
    assert_eq!(only_to.buckets.len(), 8);
    assert_eq!(only_to.buckets[0].start, ts("2026-12-08T00:00:00.000Z"));
    assert_eq!(only_to.buckets[7].end, ts("2026-12-16T00:00:00.000Z"));
}

#[test]
fn explicit_windows_clip_to_utc_bucket_boundaries_and_validate_range_and_cap() {
    let unaligned = resolve_metrics_window(
        ms("2026-12-15T12:35:56.789Z"),
        &MetricsQuery {
            team_id: None,
            from: Some(ts("2026-12-15T10:15:00.000Z")),
            to: Some(ts("2026-12-15T12:30:00.000Z")),
            bucket: Some(MetricsBucket::Hour),
        },
    )
    .expect("unaligned hourly");
    assert_eq!(unaligned.window.from, ts("2026-12-15T10:15:00.000Z"));
    assert_eq!(unaligned.window.to, ts("2026-12-15T12:30:00.000Z"));
    assert_eq!(unaligned.buckets.len(), 3);
    assert_eq!(unaligned.buckets[0].start, ts("2026-12-15T10:00:00.000Z"));
    assert_eq!(unaligned.buckets[2].end, ts("2026-12-15T13:00:00.000Z"));

    let day_cross = resolve_metrics_window(
        0,
        &MetricsQuery {
            team_id: None,
            from: Some(ts("2026-12-15T05:00:00.000Z")),
            to: Some(ts("2026-12-16T05:00:00.000Z")),
            bucket: Some(MetricsBucket::Day),
        },
    )
    .expect("day cross");
    assert_eq!(day_cross.buckets.len(), 2);
    assert_eq!(day_cross.buckets[0].start, ts("2026-12-15T00:00:00.000Z"));
    assert_eq!(day_cross.buckets[1].end, ts("2026-12-17T00:00:00.000Z"));

    let reversed = resolve_metrics_window(
        0,
        &MetricsQuery {
            team_id: None,
            from: Some(ts("2026-12-15T13:00:00.000Z")),
            to: Some(ts("2026-12-15T10:00:00.000Z")),
            bucket: None,
        },
    )
    .expect_err("reversed");
    assert_eq!(reversed[0].path, "/to");
    assert_eq!(reversed[0].code, "invalid_range");
    assert_eq!(reversed[0].location, ValidationLocation::Query);

    // 1001 hourly buckets exceeds the cap; exactly 1000 is accepted.
    let cap_plus_one = resolve_metrics_window(
        0,
        &MetricsQuery {
            team_id: None,
            from: Some(ts("2026-12-01T00:00:00.000Z")),
            to: Some(ts("2027-01-11T17:00:00.000Z")),
            bucket: Some(MetricsBucket::Hour),
        },
    )
    .expect_err("too many hourly buckets");
    assert_eq!(cap_plus_one[0].path, "/to");
    assert_eq!(cap_plus_one[0].code, "too_many_buckets");
    assert_eq!(
        count_buckets(
            ms("2026-12-01T00:00:00.000Z"),
            ms("2027-01-11T16:00:00.000Z"),
            MetricsBucket::Hour
        ),
        Some(MAX_METRICS_BUCKETS)
    );
    assert_eq!(count_buckets(10, 10, MetricsBucket::Hour), None);
    assert_eq!(count_buckets(20, 10, MetricsBucket::Hour), None);
}

#[test]
fn run_metrics_formula_handles_statuses_retries_verify_durations_and_merges() {
    let facts = vec![
        RunMetricFact {
            task_key: 1,
            status: RunStatus::Succeeded,
            attempt_number: 1,
            verify_exit_code: Some(0),
            verify_timed_out: false,
            merged: true,
            started_at_ms: Some(1_000),
            finished_at_ms: Some(3_000),
        },
        RunMetricFact {
            task_key: 1,
            status: RunStatus::Failed,
            attempt_number: 2,
            verify_exit_code: Some(2),
            verify_timed_out: false,
            merged: false,
            started_at_ms: Some(3_000),
            finished_at_ms: Some(8_000),
        },
        RunMetricFact {
            task_key: 2,
            status: RunStatus::Running,
            attempt_number: 1,
            verify_exit_code: None,
            verify_timed_out: false,
            merged: false,
            started_at_ms: Some(9_000),
            finished_at_ms: None,
        },
        RunMetricFact {
            task_key: 3,
            status: RunStatus::WaitingForApproval,
            attempt_number: 3,
            verify_exit_code: None,
            verify_timed_out: false,
            merged: false,
            started_at_ms: None,
            finished_at_ms: None,
        },
        RunMetricFact {
            task_key: 4,
            status: RunStatus::Cancelled,
            attempt_number: 1,
            verify_exit_code: None,
            verify_timed_out: false,
            merged: false,
            started_at_ms: Some(10_000),
            finished_at_ms: Some(9_000),
        },
        RunMetricFact {
            task_key: 5,
            status: RunStatus::Starting,
            attempt_number: 1,
            verify_exit_code: None,
            verify_timed_out: false,
            merged: false,
            started_at_ms: None,
            finished_at_ms: None,
        },
    ];
    let metrics = aggregate_run_metrics(&facts);
    assert_eq!(metrics.total_runs, 6);
    assert_eq!(metrics.tasks_with_runs, 5);
    assert_eq!(metrics.by_status.starting, 1);
    assert_eq!(metrics.by_status.running, 1);
    assert_eq!(metrics.by_status.waiting_for_approval, 1);
    assert_eq!(metrics.by_status.succeeded, 1);
    assert_eq!(metrics.by_status.failed, 1);
    assert_eq!(metrics.by_status.cancelled, 1);
    assert!(metrics.by_status.is_consistent());
    assert_eq!(metrics.active_runs, 3);
    assert_eq!(metrics.completed_runs, 3);
    assert_eq!(metrics.retry_runs, 2);
    assert_eq!(metrics.max_attempt_number, 3);
    assert_eq!(metrics.verify.passed, 1);
    assert_eq!(metrics.verify.failed, 1);
    assert_eq!(metrics.verify.not_run, 4);
    assert_eq!(metrics.verify.total, 6);
    assert_eq!(metrics.durations.started_runs, 4);
    assert_eq!(metrics.durations.finished_runs, 3);
    assert_eq!(metrics.durations.timed_runs, 2);
    assert_eq!(metrics.durations.total_ms, 7_000);
    assert_eq!(metrics.durations.average_ms, 3_500);
    assert_eq!(metrics.durations.max_ms, 5_000);
    assert_eq!(metrics.merged_runs, 1);

    // Empty sets produce zero values and no panics.
    let empty = aggregate_run_metrics(&[]);
    assert_eq!(empty.total_runs, 0);
    assert_eq!(empty.durations.average_ms, 0);
    assert_eq!(empty.verify.total, 0);
    assert!(empty.by_status.is_consistent());
    assert_eq!(duration_ms(Some(5), Some(4)), None);
    assert_eq!(duration_ms(None, Some(4)), None);
    assert_eq!(duration_ms(Some(5), Some(5)), Some(0));
}

#[test]
fn task_failure_throughput_and_cost_aggregations_are_exact_and_overflow_safe() {
    let tasks = vec![
        TaskMetricFact {
            status: TaskStatus::Ready,
            needs_attention: false,
            same_signature_streak: 1,
            has_feedback_signature: true,
            attempts_used: 1,
            infra_attempts: 0,
        },
        TaskMetricFact {
            status: TaskStatus::Blocked,
            needs_attention: true,
            same_signature_streak: 2,
            has_feedback_signature: true,
            attempts_used: 2,
            infra_attempts: 1,
        },
        TaskMetricFact {
            status: TaskStatus::Done,
            needs_attention: true,
            same_signature_streak: 0,
            has_feedback_signature: false,
            attempts_used: u64::MAX,
            infra_attempts: 2,
        },
    ];
    let task_metrics = aggregate_task_metrics(&tasks);
    assert_eq!(task_metrics.total_tasks, 3);
    assert_eq!(task_metrics.by_status.ready, 1);
    assert_eq!(task_metrics.by_status.blocked, 1);
    assert_eq!(task_metrics.by_status.done, 1);
    assert_eq!(task_metrics.blocked_tasks, 1);
    assert_eq!(task_metrics.needs_attention_tasks, 2);
    assert_eq!(task_metrics.repeated_failure_tasks, 1);
    assert_eq!(task_metrics.tasks_with_feedback_signature, 2);
    assert_eq!(task_metrics.tasks_with_agent_attempts, 3);
    assert_eq!(task_metrics.tasks_with_infra_attempts, 2);
    assert_eq!(task_metrics.agent_attempts_total, u64::MAX);
    assert_eq!(task_metrics.infra_attempts_total, 3);
    assert!(task_metrics.by_status.is_consistent());

    let failures = summarize_failures(
        &[
            (FailureClass::Infrastructure, 2),
            (FailureClass::TaskAttributable, 3),
            (FailureClass::ReviewRejection, 1),
            (FailureClass::Configuration, 4),
            (FailureClass::Infrastructure, 1),
        ],
        &[
            (FailureReason::Timeout, 2),
            (FailureReason::VerifyFailed, 3),
            (FailureReason::Timeout, 1),
        ],
    );
    assert_eq!(failures.infrastructure, 3);
    assert_eq!(failures.task_attributable, 3);
    assert_eq!(failures.review_rejection, 1);
    assert_eq!(failures.configuration, 4);
    assert_eq!(failures.non_infrastructure, 8);
    assert_eq!(failures.classified_failures, 11);
    assert_eq!(failures.by_reason.len(), 2);
    assert_eq!(failures.by_reason[0].reason, FailureReason::Timeout.into());
    assert_eq!(failures.by_reason[0].count, 3);
    assert_eq!(
        failures.by_reason[1].reason,
        FailureReason::VerifyFailed.into()
    );
    assert_eq!(failures.by_reason[1].count, 3);
    let empty_failures = summarize_failures(&[], &[]);
    assert_eq!(empty_failures.classified_failures, 0);
    assert_eq!(empty_failures.by_reason.len(), 0);

    let buckets = bounds_from(
        "2026-12-15T10:00:00.000Z",
        "2026-12-15T12:00:00.000Z",
        MetricsBucket::Hour,
    );
    let started = vec![
        ThroughputStartedRow {
            bucket_start: ts("2026-12-15T10:00:00.000Z"),
            count: 2,
        },
        ThroughputStartedRow {
            bucket_start: ts("2026-12-15T11:00:00.000Z"),
            count: u64::MAX,
        },
        // Unknown bucket is ignored rather than creating an out-of-window entry.
        ThroughputStartedRow {
            bucket_start: ts("2026-12-15T13:00:00.000Z"),
            count: 9,
        },
    ];
    let finished = vec![
        ThroughputFinishedRow {
            bucket_start: ts("2026-12-15T10:00:00.000Z"),
            status: RunStatus::Succeeded,
            count: 1,
        },
        ThroughputFinishedRow {
            bucket_start: ts("2026-12-15T10:00:00.000Z"),
            status: RunStatus::Failed,
            count: 2,
        },
        ThroughputFinishedRow {
            bucket_start: ts("2026-12-15T11:00:00.000Z"),
            status: RunStatus::Cancelled,
            count: 1,
        },
    ];
    let throughput = finalize_throughput_buckets(&buckets, &started, &finished);
    assert_eq!(throughput.len(), 2);
    assert_eq!(throughput[0].runs_started, 2);
    assert_eq!(throughput[0].runs_finished, 3);
    assert_eq!(throughput[0].runs_succeeded, 1);
    assert_eq!(throughput[0].runs_failed, 2);
    assert_eq!(throughput[0].runs_cancelled, 0);
    assert_eq!(throughput[1].runs_started, u64::MAX);
    assert_eq!(throughput[1].runs_finished, 1);
    assert_eq!(throughput[1].runs_cancelled, 1);
    assert_eq!(throughput[0].bucket_start, ts("2026-12-15T10:00:00.000Z"));
    assert_eq!(throughput[1].bucket_end, ts("2026-12-15T12:00:00.000Z"));
    let empty_throughput = finalize_throughput_buckets(&buckets, &[], &[]);
    assert!(
        empty_throughput
            .iter()
            .all(|bucket| bucket.runs_finished == 0
                && bucket.runs_started == 0
                && bucket.runs_succeeded == 0
                && bucket.runs_failed == 0
                && bucket.runs_cancelled == 0)
    );

    let cost_rows = vec![
        CostBucketRow {
            bucket_start: ts("2026-12-15T10:00:00.000Z"),
            entries: 2,
            cost_micros: 250_000,
            tokens_in: 100,
            tokens_out: 50,
            known_cost_entries: 1,
            unknown_cost_entries: 1,
            known_token_entries: 1,
            unknown_token_entries: 1,
        },
        CostBucketRow {
            bucket_start: ts("2026-12-15T11:00:00.000Z"),
            entries: 1,
            cost_micros: u64::MAX,
            tokens_in: u64::MAX,
            tokens_out: 2,
            known_cost_entries: 1,
            unknown_cost_entries: 0,
            known_token_entries: 1,
            unknown_token_entries: 0,
        },
    ];
    let cost = finalize_cost_metrics(&buckets, &cost_rows);
    assert_eq!(cost.entries, 3);
    assert_eq!(cost.cost_micros, u64::MAX);
    assert_eq!(cost.tokens_in, u64::MAX);
    assert_eq!(cost.tokens_out, 52);
    assert_eq!(cost.total_tokens, u64::MAX);
    assert_eq!(cost.known_cost_entries, 2);
    assert_eq!(cost.unknown_cost_entries, 1);
    assert_eq!(cost.known_token_entries, 2);
    assert_eq!(cost.unknown_token_entries, 1);
    assert_eq!(cost.by_bucket.len(), 2);
    assert_eq!(cost.by_bucket[0].cost_micros, 250_000);
    assert_eq!(cost.by_bucket[0].unknown_cost_entries, 1);
    assert_eq!(cost.by_bucket[1].total_tokens, u64::MAX);
    let empty_cost = finalize_cost_metrics(&buckets, &[]);
    assert_eq!(empty_cost.entries, 0);
    assert_eq!(empty_cost.total_tokens, 0);
    assert!(empty_cost.by_bucket.iter().all(|b| b.entries == 0));

    assert_eq!(add_u64(u64::MAX, 1), u64::MAX);
    assert_eq!(sum_u64([u64::MAX, 10]), u64::MAX);
    assert_eq!(average_u64(10, 0), 0);
    assert_eq!(average_u64(10, 3), 3);
}

#[test]
fn worker_health_status_precedence_and_summary_are_deterministic() {
    let now_ms = ms("2026-12-15T12:00:00.000Z");
    let offline_after_ms = 300_000;
    let fresh = ms("2026-12-15T11:57:30.000Z"); // exactly 150s old
    let stale = ms("2026-12-15T11:55:00.000Z"); // exactly 300s old => offline at boundary

    let base = WorkerHealthFact {
        status: WorkerStatus::Idle,
        revoked: false,
        last_heartbeat_at_ms: Some(fresh),
        registered_at_ms: ms("2026-12-15T10:00:00.000Z"),
        stale_build: false,
        capacity_slots: 2,
        used_slots: 1,
        active_leases: 1,
    };
    assert_eq!(
        effective_worker_status(&base, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Idle
    );

    let mut busy = base;
    busy.status = WorkerStatus::Busy;
    assert_eq!(
        effective_worker_status(&busy, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Busy
    );
    let mut draining = base;
    draining.status = WorkerStatus::Draining;
    assert_eq!(
        effective_worker_status(&draining, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Draining
    );
    let mut updating = base;
    updating.status = WorkerStatus::Updating;
    assert_eq!(
        effective_worker_status(&updating, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Updating
    );
    let mut degraded = base;
    degraded.status = WorkerStatus::Degraded;
    assert_eq!(
        effective_worker_status(&degraded, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Degraded
    );

    let mut stale_fact = base;
    stale_fact.last_heartbeat_at_ms = Some(stale);
    assert_eq!(
        effective_worker_status(&stale_fact, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Offline,
        "heartbeat at exactly now - threshold is offline"
    );
    let mut never_heartbeat = base;
    never_heartbeat.last_heartbeat_at_ms = None;
    never_heartbeat.registered_at_ms = stale;
    assert_eq!(
        effective_worker_status(&never_heartbeat, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Offline
    );
    let mut stored_offline = base;
    stored_offline.status = WorkerStatus::Offline;
    assert_eq!(
        effective_worker_status(&stored_offline, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Offline
    );
    let mut revoked = base;
    revoked.revoked = true;
    revoked.status = WorkerStatus::Busy;
    assert_eq!(
        effective_worker_status(&revoked, now_ms, offline_after_ms),
        atrium_contracts::metrics::WorkerHealthStatus::Revoked,
        "revoked takes precedence over runtime state"
    );

    let mut stale_build = base;
    stale_build.stale_build = true;
    stale_build.capacity_slots = 4;
    stale_build.used_slots = 2;
    stale_build.active_leases = 2;
    let entries = vec![
        (atrium_contracts::metrics::WorkerHealthStatus::Idle, base),
        (atrium_contracts::metrics::WorkerHealthStatus::Busy, busy),
        (
            atrium_contracts::metrics::WorkerHealthStatus::Draining,
            draining,
        ),
        (
            atrium_contracts::metrics::WorkerHealthStatus::Updating,
            updating,
        ),
        (
            atrium_contracts::metrics::WorkerHealthStatus::Degraded,
            degraded,
        ),
        (
            atrium_contracts::metrics::WorkerHealthStatus::Offline,
            stale_fact,
        ),
        (
            atrium_contracts::metrics::WorkerHealthStatus::Revoked,
            revoked,
        ),
        (
            atrium_contracts::metrics::WorkerHealthStatus::Idle,
            stale_build,
        ),
    ];
    let summary = summarize_worker_health(&entries);
    assert_eq!(summary.registered, 8);
    assert_eq!(summary.online, 3);
    assert_eq!(summary.idle, 2);
    assert_eq!(summary.busy, 1);
    assert_eq!(summary.draining, 1);
    assert_eq!(summary.updating, 1);
    assert_eq!(summary.degraded, 1);
    assert_eq!(summary.offline, 1);
    assert_eq!(summary.revoked, 1);
    assert_eq!(summary.stale_build, 1);
    // Reachable capacity excludes the offline and revoked workers (2+2+2+2+2+4 = 14).
    assert_eq!(summary.total_capacity_slots, 14);
    assert_eq!(summary.used_slots, 9);
    assert_eq!(summary.active_leases, 9);
    assert!(summary.is_consistent());

    let git = WorkerHealthFact {
        active_leases: 2,
        ..base
    };
    let mixed =
        summarize_worker_health(&[(atrium_contracts::metrics::WorkerHealthStatus::Busy, git)]);
    assert_eq!((mixed.used_slots, mixed.active_leases), (1, 2));

    let empty = summarize_worker_health(&[]);
    assert_eq!(empty.registered, 0);
    assert!(empty.is_consistent());
}

#[test]
fn verification_timeout_overrides_zero_and_missing_exit_without_double_counting() {
    let facts = [Some(0), None, Some(2)].map(|verify_exit_code| RunMetricFact {
        task_key: 1,
        status: RunStatus::Failed,
        attempt_number: 1,
        verify_exit_code,
        verify_timed_out: true,
        merged: false,
        started_at_ms: None,
        finished_at_ms: None,
    });
    let verify = aggregate_run_metrics(&facts).verify;
    assert_eq!(
        (verify.passed, verify.failed, verify.not_run, verify.total),
        (0, 3, 0, 3)
    );
}
