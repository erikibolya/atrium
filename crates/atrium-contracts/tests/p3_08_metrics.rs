//! P3-08 contract tests: metrics/health DTO fixtures round-trip, strict query validation,
//! schema derivation, invariant consistency and no-secret fixture hygiene.

#![allow(clippy::too_many_lines)]

use atrium_contracts::metrics::{
    CommandStatusCountsView, CostMetricsView, DAY_BUCKET_MS, FailureMetricsView, HOUR_BUCKET_MS,
    LoopStateCountsView, MAX_METRICS_BUCKETS, MetricsBucket, MetricsQuery, MetricsWindow,
    OpsMetricsView, OpsQueueView, OpsWorkersView, ProjectLoopSummaryView, ProjectMetricsView,
    ProjectQueueSummaryView, QueueHealthView, ReviewMetricsView, RunDurationMetricsView,
    RunMetricsView, RunStatusCountsView, TaskMetricsView, TaskStatusCountsView,
    ThroughputBucketView, VerifyMetricsView, WorkerHealthSummaryView,
};
use atrium_contracts::ops::ProjectLoopState;
use atrium_contracts::projects::ProjectStatus;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::{Validate, ValidationLocation};
use serde_json::{Value, json};

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("timestamp")
}

#[test]
fn project_metrics_fixture_round_trips_and_invariants_hold() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/metrics_project.json")).expect("fixture json");
    let view: ProjectMetricsView =
        serde_json::from_value(fixture.clone()).expect("project metrics fixture deserializes");
    assert_eq!(view.project_id.as_uuid().to_string(), fixture["project_id"]);
    assert_eq!(view.server_time, view.as_of);
    assert_eq!(view.as_of_seq, 42);
    assert_eq!(view.window.bucket, MetricsBucket::Hour);
    assert_eq!(
        view.window.from.unix_millis(),
        ts("2026-12-15T10:00:00.000Z").unix_millis()
    );
    assert!(view.runs.by_status.is_consistent());
    assert!(view.tasks.by_status.is_consistent());
    assert_eq!(view.tasks.blocked_tasks, view.tasks.by_status.blocked);
    assert_eq!(
        view.loop_summary.blocked_tasks,
        view.tasks.by_status.blocked
    );
    assert_eq!(view.throughput.len(), 3);
    assert_eq!(view.cost.by_bucket.len(), 3);
    assert_eq!(view.failures.classified_failures, 2);
    assert_eq!(view.failures.infrastructure, 1);
    assert_eq!(view.failures.task_attributable, 1);
    assert_eq!(
        view.failures.non_infrastructure,
        view.failures.task_attributable
            + view.failures.review_rejection
            + view.failures.configuration
    );
    let bucket_cost: u64 = view
        .cost
        .by_bucket
        .iter()
        .map(|bucket| bucket.cost_micros)
        .sum();
    assert_eq!(bucket_cost, view.cost.cost_micros);
    assert_eq!(
        view.runs.verify.total,
        view.runs.verify.passed + view.runs.verify.failed + view.runs.verify.not_run
    );
    assert_eq!(
        view.runs.durations.average_ms,
        view.runs.durations.total_ms / view.runs.durations.timed_runs
    );
    assert_eq!(
        serde_json::to_value(&view).expect("serialize project metrics"),
        fixture
    );
}

#[test]
fn ops_metrics_fixture_round_trips_and_invariants_hold() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/metrics_ops.json")).expect("fixture json");
    let view: OpsMetricsView =
        serde_json::from_value(fixture.clone()).expect("ops metrics fixture deserializes");
    assert!(view.runs.by_status.is_consistent());
    assert!(view.tasks.by_status.is_consistent());
    assert!(view.workers.is_consistent());
    assert_eq!(view.workers.online, view.workers.idle + view.workers.busy);
    assert_eq!(view.workers.used_slots, view.workers.active_leases);
    assert_eq!(view.queue.pending_recovery, view.queue.expired_leases);
    assert_eq!(view.queue.loops.total, 3);
    assert_eq!(view.projects.len(), 1);
    assert_eq!(
        view.queue.commands.total,
        view.queue.commands.queued
            + view.queue.commands.claimed
            + view.queue.commands.running
            + view.queue.commands.completed
            + view.queue.commands.failed
            + view.queue.commands.cancelled
    );
    assert_eq!(
        serde_json::to_value(&view).expect("serialize ops metrics"),
        fixture
    );
}

#[test]
fn ops_workers_and_queue_views_round_trip_and_optional_fields_are_omitted() {
    let workers = OpsWorkersView {
        server_time: ts("2026-12-15T12:35:56.789Z"),
        as_of: ts("2026-12-15T12:35:56.789Z"),
        as_of_seq: 0,
        expected_commit: None,
        summary: WorkerHealthSummaryView::default(),
        workers: Vec::new(),
    };
    let value = serde_json::to_value(&workers).expect("workers");
    assert!(value.get("expected_commit").is_none());
    assert_eq!(
        serde_json::from_value::<OpsWorkersView>(value).expect("decode workers"),
        workers
    );

    let queue = OpsQueueView {
        server_time: ts("2026-12-15T12:35:56.789Z"),
        as_of: ts("2026-12-15T12:35:56.789Z"),
        as_of_seq: 0,
        health: QueueHealthView {
            commands: CommandStatusCountsView::default(),
            tasks: TaskStatusCountsView::default(),
            active_leases: 0,
            expired_leases: 0,
            pending_recovery: 0,
            oldest_queued_age_ms: None,
            oldest_queued_at: None,
            oldest_queued_command_id: None,
            stuck_runs: 0,
            loops: LoopStateCountsView::default(),
        },
        projects: vec![ProjectQueueSummaryView {
            project_id: atrium_contracts::ids::ProjectId::from_uuid(
                "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00"
                    .parse()
                    .expect("uuid"),
            ),
            project_name: "Atrium".to_owned(),
            project_status: ProjectStatus::Active,
            loop_state: ProjectLoopState::Active,
            loop_revision: 1,
            ready_tasks: 0,
            running_tasks: 0,
            blocked_tasks: 0,
            needs_attention_tasks: 0,
            queued_commands: 0,
            active_commands: 0,
            active_runs: 0,
            loop_stop_reason: None,
            loop_stop_detail: None,
            loop_stopped_at: None,
            loop_deadline_at: None,
        }],
    };
    let value = serde_json::to_value(&queue).expect("queue");
    assert!(value["health"].get("oldest_queued_age_ms").is_none());
    assert!(value["health"].get("oldest_queued_at").is_none());
    assert!(value["health"].get("oldest_queued_command_id").is_none());
    assert_eq!(
        serde_json::from_value::<OpsQueueView>(value).expect("decode queue"),
        queue
    );
}

#[test]
fn metrics_query_is_strict_and_validates_window_order() {
    let default: MetricsQuery = serde_json::from_value(json!({})).expect("default query");
    assert_eq!(default, MetricsQuery::default());
    assert!(default.validate().is_ok());

    let query: MetricsQuery = serde_json::from_value(json!({
        "from": "2026-12-15T10:00:00.000Z",
        "to": "2026-12-15T13:00:00.000Z",
        "bucket": "day"
    }))
    .expect("valid query");
    assert_eq!(query.bucket, Some(MetricsBucket::Day));
    assert!(query.validate().is_ok());
    let round_trip: MetricsQuery =
        serde_json::from_value(serde_json::to_value(&query).expect("serialize")).expect("decode");
    assert_eq!(round_trip, query);

    assert!(serde_json::from_value::<MetricsQuery>(json!({"extra": true})).is_err());
    assert!(
        serde_json::from_value::<MetricsQuery>(json!({"bucket": "minute"})).is_err(),
        "unknown bucket enum values are rejected"
    );
    assert!(
        serde_json::from_value::<MetricsQuery>(json!({
            "from": "2026-12-15T13:00:00Z"
        }))
        .is_err(),
        "timestamp must use canonical millisecond UTC form"
    );

    let reversed = MetricsQuery {
        from: Some(ts("2026-12-15T13:00:00.000Z")),
        to: Some(ts("2026-12-15T10:00:00.000Z")),
        bucket: None,
        team_id: None,
    };
    let issues = reversed.validate().expect_err("reversed window");
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].path, "/to");
    assert_eq!(issues[0].code, "invalid_range");
    assert_eq!(issues[0].location, ValidationLocation::Query);

    let equal = MetricsQuery {
        from: Some(ts("2026-12-15T10:00:00.000Z")),
        to: Some(ts("2026-12-15T10:00:00.000Z")),
        bucket: Some(MetricsBucket::Hour),
        team_id: None,
    };
    assert!(equal.validate().is_err());
    assert_eq!(MetricsBucket::Hour.step_ms(), HOUR_BUCKET_MS);
    assert_eq!(MetricsBucket::Day.step_ms(), DAY_BUCKET_MS);
    assert_eq!(MetricsBucket::Hour.as_str(), "hour");
    assert_eq!(MetricsBucket::Day.as_str(), "day");
    assert_eq!(MetricsBucket::ALL.len(), 2);
    assert_eq!(MAX_METRICS_BUCKETS, 1_000);
}

#[test]
fn metrics_dto_schemas_are_derivable_without_float_money() {
    for schema in [
        serde_json::to_value(schemars::schema_for!(ProjectMetricsView)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(OpsMetricsView)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(OpsWorkersView)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(OpsQueueView)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(MetricsQuery)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(MetricsWindow)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(MetricsBucket)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(RunMetricsView)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(CostMetricsView)).expect("schema"),
        serde_json::to_value(schemars::schema_for!(FailureMetricsView)).expect("schema"),
    ] {
        let text = schema.to_string();
        assert!(text.contains("\"type\""));
        assert!(!text.contains("f64"), "float money/values must not appear");
        assert!(!text.contains("cost_usd"), "canonical money is cost_micros");
    }
    let query_schema = serde_json::to_value(schemars::schema_for!(MetricsQuery)).expect("schema");
    assert_eq!(query_schema["additionalProperties"], false);
    let project_schema =
        serde_json::to_value(schemars::schema_for!(ProjectMetricsView)).expect("schema");
    let text = project_schema.to_string();
    for field in [
        "server_time",
        "as_of",
        "as_of_seq",
        "window",
        "runs",
        "throughput",
        "cost",
        "loop_summary",
        "unknown_cost_entries",
    ] {
        assert!(text.contains(field), "missing schema field {field}");
    }
    let _ = (
        VerifyMetricsView::default(),
        RunDurationMetricsView::default(),
        RunStatusCountsView::default(),
        ReviewMetricsView::default(),
        TaskMetricsView::default(),
        ThroughputBucketView {
            bucket_start: ts("2026-12-15T10:00:00.000Z"),
            bucket_end: ts("2026-12-15T11:00:00.000Z"),
            runs_started: 0,
            runs_finished: 0,
            runs_succeeded: 0,
            runs_failed: 0,
            runs_cancelled: 0,
        },
        ProjectLoopSummaryView {
            state: ProjectLoopState::Active,
            revision: 1,
            updated_at: ts("2026-12-15T10:00:00.000Z"),
            ready_tasks: 0,
            running_tasks: 0,
            blocked_tasks: 0,
            needs_attention_tasks: 0,
            queued_commands: 0,
            active_commands: 0,
            stop_reason: None,
            stop_detail: None,
            stopped_at: None,
            deadline_at: None,
        },
    );
}

#[test]
fn fixtures_contain_no_secrets_or_float_money() {
    for (name, content) in [
        (
            "metrics_project.json",
            include_str!("fixtures/metrics_project.json"),
        ),
        (
            "metrics_ops.json",
            include_str!("fixtures/metrics_ops.json"),
        ),
    ] {
        let lower = content.to_ascii_lowercase();
        for forbidden in [
            "atr_pat_",
            "atr_agt_",
            "bearer ",
            "lease_token",
            "password",
            "authorization",
            "cost_usd",
            "/home/",
            "c:\\",
            "users\\",
        ] {
            assert!(
                !lower.contains(forbidden),
                "{name} must not contain forbidden marker {forbidden}"
            );
        }
    }
}
