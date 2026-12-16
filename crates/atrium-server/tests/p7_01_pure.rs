//! P7-01 layer 1/2 tests: deterministic alert evaluation and transitions, version/build/uptime
//! helpers, contract validation/strictness and log redaction helpers.

#![allow(clippy::too_many_lines)]

use atrium_contracts::ops::{
    OPS_LOG_MAX_FIELDS, OpsAlertKind, OpsAlertState, OpsAlertSummaryView, OpsAlertUnit,
    OpsLogEntry, OpsLogLevel, OpsLogListQuery, OpsLogsView, OpsRunCategory, OpsRunListQuery,
    OpsStorageQuery,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate;
use atrium_server::observability::alerts::{
    AlertThresholds, evaluate_alerts, state_for, summarize_alerts,
};
use atrium_server::observability::version::{format_build_commit, uptime_ms};
use atrium_server::observability::{
    AlertMeasurements, AlertTracker, LogStore, LogStoreConfig, redact_output_line,
};

#[test]
fn log_ring_config_validates_env_values() {
    let defaults = LogStoreConfig::from_lookup(|_| None).expect("defaults");
    assert_eq!(defaults, LogStoreConfig::default());
    let custom = LogStoreConfig::from_lookup(|name| match name {
        "ATRIUM_LOG_RING_CAPACITY" => Some("123".to_owned()),
        "ATRIUM_LOG_RING_MAX_BYTES" => Some("4096".to_owned()),
        "ATRIUM_LOG_RING_RETENTION_MS" => Some("5000".to_owned()),
        _ => None,
    })
    .expect("custom");
    assert_eq!(custom.capacity_entries, 123);
    assert_eq!(custom.max_bytes, 4096);
    assert_eq!(custom.retention_ms, 5_000);
    let bad = LogStoreConfig::from_lookup(|name| match name {
        "ATRIUM_LOG_RING_CAPACITY" => Some("TEST_BAD_NUMBER".to_owned()),
        _ => None,
    })
    .expect_err("malformed");
    assert!(!bad.to_string().contains("TEST_BAD_NUMBER"));
    let out_of_range = LogStoreConfig::from_lookup(|name| match name {
        "ATRIUM_LOG_RING_MAX_BYTES" => Some("10".to_owned()),
        _ => None,
    })
    .expect_err("too small");
    assert!(out_of_range.to_string().contains("out of range"));
}

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("canonical timestamp")
}

fn default_measurements() -> AlertMeasurements {
    AlertMeasurements::default()
}

#[test]
fn alert_threshold_boundaries_are_deterministic() {
    let now = ts("2026-12-15T12:00:00.000Z");
    let thresholds = AlertThresholds::default();

    assert_eq!(state_for(0, Some(1), Some(2)), OpsAlertState::Normal);
    assert_eq!(state_for(1, Some(1), Some(2)), OpsAlertState::Warning);
    assert_eq!(state_for(2, Some(1), Some(2)), OpsAlertState::Critical);
    assert_eq!(state_for(10, Some(1), Some(2)), OpsAlertState::Critical);
    assert_eq!(state_for(0, None, Some(1)), OpsAlertState::Normal);
    assert_eq!(state_for(1, None, Some(1)), OpsAlertState::Critical);
    assert_eq!(state_for(5, None, None), OpsAlertState::Normal);

    // Empty measurements evaluate every kind as normal in deterministic order.
    let empty = evaluate_alerts(&default_measurements(), &thresholds, now);
    assert_eq!(empty.len(), OpsAlertKind::ALL.len());
    let kinds: Vec<OpsAlertKind> = empty.iter().map(|alert| alert.kind).collect();
    assert_eq!(kinds, OpsAlertKind::ALL.to_vec());
    assert!(
        empty
            .iter()
            .all(|alert| alert.state == OpsAlertState::Normal)
    );
    assert!(
        empty.iter().all(|alert| alert.since == now
            && alert.last_changed == now
            && alert.evaluated_at == now)
    );
    let summary = summarize_alerts(&empty);
    assert_eq!(summary.total, 9);
    assert_eq!(summary.normal, 9);
    assert_eq!(summary.warning, 0);
    assert_eq!(summary.critical, 0);
    assert_eq!(summary.highest, OpsAlertState::Normal);
    assert!(summary.is_consistent());

    // Every threshold boundary (below / equal warning / equal critical) is exact.
    let measurements = AlertMeasurements {
        workers_offline: thresholds.workers_offline_warning,
        workers_stale_build: thresholds.workers_stale_build_critical,
        queue_backlog: thresholds.queue_backlog_critical,
        oldest_queued_age_ms: Some(thresholds.queue_oldest_age_warning_ms),
        stuck_runs: thresholds.stuck_runs_critical,
        completed_runs: 4,
        failed_runs: 4,
        database_ready: false,
        artifact_root_writable: false,
        artifact_quota_usage_bps: Some(thresholds.artifact_quota_usage_critical_bps),
    };
    let alerts = evaluate_alerts(&measurements, &thresholds, now);
    let find = |kind: OpsAlertKind| {
        alerts
            .iter()
            .find(|alert| alert.kind == kind)
            .expect("kind")
    };
    assert_eq!(
        find(OpsAlertKind::WorkersOffline).state,
        OpsAlertState::Warning
    );
    assert_eq!(
        find(OpsAlertKind::WorkersStaleBuild).state,
        OpsAlertState::Critical
    );
    assert_eq!(
        find(OpsAlertKind::QueueBacklog).state,
        OpsAlertState::Critical
    );
    assert_eq!(
        find(OpsAlertKind::QueueOldestAge).state,
        OpsAlertState::Warning
    );
    assert_eq!(find(OpsAlertKind::StuckRuns).state, OpsAlertState::Critical);
    assert_eq!(find(OpsAlertKind::FailedRate).state, OpsAlertState::Normal);
    assert_eq!(find(OpsAlertKind::FailedRate).measured_value, 10_000);
    assert_eq!(
        find(OpsAlertKind::DatabaseNotReady).state,
        OpsAlertState::Critical
    );
    assert_eq!(
        find(OpsAlertKind::DatabaseNotReady).unit,
        OpsAlertUnit::Boolean
    );
    assert_eq!(
        find(OpsAlertKind::ArtifactRootUnwritable).state,
        OpsAlertState::Critical
    );
    assert_eq!(
        find(OpsAlertKind::ArtifactQuotaUsage).state,
        OpsAlertState::Critical
    );
    let summary = summarize_alerts(&alerts);
    assert_eq!(summary.highest, OpsAlertState::Critical);
    assert!(summary.critical >= 6);
    assert!(summary.is_consistent());

    // Failed rate: minimum sample gate, then warning/critical by integer basis points.
    let mut rate = AlertMeasurements {
        completed_runs: thresholds.failed_rate_min_samples,
        failed_runs: 1,
        ..AlertMeasurements::default()
    };
    assert_eq!(rate.failed_rate_bps(), 2_000);
    let alerts = evaluate_alerts(&rate, &thresholds, now);
    assert_eq!(
        alerts
            .iter()
            .find(|alert| alert.kind == OpsAlertKind::FailedRate)
            .expect("failed rate")
            .state,
        OpsAlertState::Normal
    );
    rate.completed_runs = 5;
    rate.failed_runs = 2; // 4000 bps -> warning
    let alerts = evaluate_alerts(&rate, &thresholds, now);
    assert_eq!(
        alerts
            .iter()
            .find(|alert| alert.kind == OpsAlertKind::FailedRate)
            .expect("failed rate")
            .state,
        OpsAlertState::Warning
    );
    rate.failed_runs = 3; // 6000 bps -> critical
    let alerts = evaluate_alerts(&rate, &thresholds, now);
    assert_eq!(
        alerts
            .iter()
            .find(|alert| alert.kind == OpsAlertKind::FailedRate)
            .expect("failed rate")
            .state,
        OpsAlertState::Critical
    );
}

#[test]
fn alert_transitions_keep_since_without_spam_and_reset_on_change() {
    let thresholds = AlertThresholds::default();
    let tracker = AlertTracker::new();
    let t0 = ts("2026-12-15T12:00:00.000Z");
    let t1 = ts("2026-12-15T12:01:00.000Z");
    let t2 = ts("2026-12-15T12:02:00.000Z");

    let mut measurements = AlertMeasurements {
        workers_offline: 1,
        ..AlertMeasurements::default()
    };
    let first = tracker.apply(evaluate_alerts(&measurements, &thresholds, t0), t0);
    let offline = first
        .iter()
        .find(|alert| alert.kind == OpsAlertKind::WorkersOffline)
        .expect("offline alert");
    assert_eq!(offline.state, OpsAlertState::Warning);
    assert_eq!(offline.since, t0);
    assert_eq!(offline.last_changed, t0);

    // Same state at a later evaluation: since/last_changed stay stable (no spam).
    let second = tracker.apply(evaluate_alerts(&measurements, &thresholds, t1), t1);
    let offline = second
        .iter()
        .find(|alert| alert.kind == OpsAlertKind::WorkersOffline)
        .expect("offline alert");
    assert_eq!(offline.state, OpsAlertState::Warning);
    assert_eq!(offline.since, t0);
    assert_eq!(offline.last_changed, t0);
    assert_eq!(offline.evaluated_at, t1);

    // Escalation to critical changes since/last_changed at the transition time.
    measurements.workers_offline = 2;
    let third = tracker.apply(evaluate_alerts(&measurements, &thresholds, t2), t2);
    let offline = third
        .iter()
        .find(|alert| alert.kind == OpsAlertKind::WorkersOffline)
        .expect("offline alert");
    assert_eq!(offline.state, OpsAlertState::Critical);
    assert_eq!(offline.since, t2);
    assert_eq!(offline.last_changed, t2);

    // Recovery back to normal updates since/last_changed again.
    measurements.workers_offline = 0;
    let t3 = ts("2026-12-15T12:03:00.000Z");
    let fourth = tracker.apply(evaluate_alerts(&measurements, &thresholds, t3), t3);
    let offline = fourth
        .iter()
        .find(|alert| alert.kind == OpsAlertKind::WorkersOffline)
        .expect("offline alert");
    assert_eq!(offline.state, OpsAlertState::Normal);
    assert_eq!(offline.since, t3);
    assert_eq!(offline.last_changed, t3);

    tracker.clear();
    let after_clear = tracker.apply(evaluate_alerts(&measurements, &thresholds, t3), t3);
    let offline = after_clear
        .iter()
        .find(|alert| alert.kind == OpsAlertKind::WorkersOffline)
        .expect("offline alert");
    assert_eq!(offline.since, t3);
}

#[test]
fn alert_threshold_configuration_validates_and_uses_defaults() {
    let defaults = AlertThresholds::from_lookup(|_| None).expect("defaults");
    assert_eq!(defaults, AlertThresholds::default());

    let custom = AlertThresholds::from_lookup(|name| match name {
        "ATRIUM_ALERT_WORKERS_OFFLINE_WARNING" => Some("3".to_owned()),
        "ATRIUM_ALERT_WORKERS_OFFLINE_CRITICAL" => Some("4".to_owned()),
        "ATRIUM_ALERT_FAILED_RATE_MIN_SAMPLES" => Some("10".to_owned()),
        "ATRIUM_ALERT_FAILED_RATE_WINDOW_MS" => Some("60000".to_owned()),
        _ => None,
    })
    .expect("custom thresholds");
    assert_eq!(custom.workers_offline_warning, 3);
    assert_eq!(custom.workers_offline_critical, 4);
    assert_eq!(custom.failed_rate_min_samples, 10);
    assert_eq!(custom.failed_rate_window_ms, 60_000);

    let inverted = AlertThresholds::from_lookup(|name| match name {
        "ATRIUM_ALERT_QUEUE_BACKLOG_WARNING" => Some("100".to_owned()),
        "ATRIUM_ALERT_QUEUE_BACKLOG_CRITICAL" => Some("10".to_owned()),
        _ => None,
    })
    .expect_err("inverted warning");
    assert!(inverted.to_string().contains("warning threshold"));

    let malformed = AlertThresholds::from_lookup(|name| match name {
        "ATRIUM_ALERT_STUCK_RUNS_WARNING" => Some("TEST_NOT_A_NUMBER".to_owned()),
        _ => None,
    })
    .expect_err("malformed value");
    assert!(!malformed.to_string().contains("TEST_NOT_A_NUMBER"));

    let zero_samples = AlertThresholds::from_lookup(|name| match name {
        "ATRIUM_ALERT_FAILED_RATE_MIN_SAMPLES" => Some("0".to_owned()),
        _ => None,
    })
    .expect_err("zero samples");
    assert!(zero_samples.to_string().contains("out of range"));

    let now = ts("2026-12-15T12:00:00.000Z");
    let query = defaults.failed_rate_metrics_query(now);
    assert_eq!(query.to, Some(now));
    assert_eq!(
        query.from.map(Timestamp::unix_millis),
        Some(now.unix_millis() - 3_600_000)
    );
}

#[test]
fn version_build_uptime_and_enum_helpers_are_honest() {
    assert_eq!(format_build_commit(None), None);
    assert_eq!(format_build_commit(Some("   ")), None);
    assert_eq!(
        format_build_commit(Some("  abc1234 \n")).as_deref(),
        Some("abc1234")
    );
    let long = "a".repeat(200);
    assert_eq!(
        format_build_commit(Some(&long)).map(|value| value.len()),
        Some(128)
    );

    let started = ts("2026-12-15T12:00:00.000Z");
    let later = ts("2026-12-15T12:00:05.250Z");
    assert_eq!(uptime_ms(started, later), 5_250);
    assert_eq!(uptime_ms(later, started), 0);
    assert_eq!(uptime_ms(started, started), 0);

    for level in OpsLogLevel::ALL {
        assert_eq!(OpsLogLevel::parse(level.as_str()), Some(level));
    }
    assert_eq!(OpsLogLevel::parse("fatal"), None);
    for state in [
        OpsAlertState::Normal,
        OpsAlertState::Warning,
        OpsAlertState::Critical,
    ] {
        assert_eq!(OpsAlertState::parse(state.as_str()), Some(state));
    }
    for kind in OpsAlertKind::ALL {
        assert_eq!(OpsAlertKind::parse(kind.as_str()), Some(kind));
    }
    for category in OpsRunCategory::ALL {
        assert_eq!(OpsRunCategory::parse(category.as_str()), Some(category));
    }
    assert_eq!(OpsRunCategory::parse("unknown"), None);
}

#[test]
fn ops_queries_and_entries_validate_strictly() {
    let query = OpsLogListQuery {
        level: Some(OpsLogLevel::Warn),
        target: Some("atrium_server".to_owned()),
        request_id: Some("req-1".to_owned()),
        q: Some("login".to_owned()),
        since: Some(ts("2026-12-15T11:00:00.000Z")),
        limit: Some(50),
        ..OpsLogListQuery::default()
    };
    assert!(query.validate().is_ok());
    let serialized = serde_json::to_string(&query).expect("serialize");
    let unknown = format!("{}{}", &serialized[..serialized.len() - 1], ",\"extra\":1}");
    assert!(serde_json::from_str::<OpsLogListQuery>(&unknown).is_err());

    let invalid = OpsLogListQuery {
        limit: Some(0),
        q: Some("x".repeat(201)),
        target: Some("t".repeat(201)),
        cursor: Some("c".repeat(513)),
        ..OpsLogListQuery::default()
    };
    let issues = invalid.validate().expect_err("invalid query");
    assert!(issues.iter().any(|issue| issue.path == "/limit"
        && issue.code == "out_of_range"
        && issue.location == atrium_contracts::validation::ValidationLocation::Body));
    assert!(issues.iter().any(|issue| issue.path == "/q"));
    assert!(issues.iter().any(|issue| issue.path == "/target"));
    assert!(issues.iter().any(|issue| issue.path == "/cursor"));

    let runs = OpsRunListQuery {
        limit: Some(201),
        ..OpsRunListQuery::default()
    };
    assert!(runs.validate().is_err());
    let storage = OpsStorageQuery { limit: Some(0) };
    assert!(storage.validate().is_err());
    assert!(OpsStorageQuery { limit: Some(100) }.validate().is_ok());

    let entry = OpsLogEntry {
        seq: 1,
        timestamp: ts("2026-12-15T12:00:00.000Z"),
        level: OpsLogLevel::Info,
        target: "atrium_server::auth".to_owned(),
        message: "request completed".to_owned(),
        request_id: Some("req-1".to_owned()),
        project_id: None,
        actor_id: None,
        worker_id: None,
        action: Some("http.request".to_owned()),
        status: Some("200".to_owned()),
        latency_ms: Some(5),
        fields: serde_json::Map::default(),
    };
    assert!(entry.validate().is_ok());
    let mut too_many = entry.clone();
    for index in 0..=OPS_LOG_MAX_FIELDS {
        too_many
            .fields
            .insert(format!("k{index}"), serde_json::Value::Bool(true));
    }
    assert!(too_many.validate().is_err());

    let view = OpsLogsView {
        server_time: entry.timestamp,
        as_of: entry.timestamp,
        items: vec![entry],
        next_cursor: Some("abc".to_owned()),
        has_more: true,
        retention: atrium_contracts::ops::OpsLogRetentionView {
            capacity_entries: 10,
            max_bytes: 1024,
            retention_ms: 60_000,
            stored_entries: 1,
            stored_bytes: 100,
            dropped_entries: 0,
            oldest_timestamp: Some(ts("2026-12-15T12:00:00.000Z")),
            newest_timestamp: Some(ts("2026-12-15T12:00:00.000Z")),
            persistent: false,
            single_process: true,
        },
    };
    let json = serde_json::to_value(&view).expect("serialize logs view");
    let roundtrip: OpsLogsView = serde_json::from_value(json).expect("deserialize logs view");
    assert_eq!(roundtrip, view);

    let summary = OpsAlertSummaryView {
        normal: 2,
        warning: 1,
        critical: 1,
        total: 4,
        highest: OpsAlertState::Critical,
    };
    assert!(summary.is_consistent());
}

#[test]
fn log_store_and_output_redaction_bound_and_redact() {
    let now = ts("2026-12-15T12:00:00.000Z");
    let store = LogStore::new(LogStoreConfig::new(2, 4096, 60_000));
    let entry = |message: &str| OpsLogEntry {
        seq: 0,
        timestamp: now,
        level: OpsLogLevel::Info,
        target: "atrium_server::test".to_owned(),
        message: message.to_owned(),
        request_id: Some("req-1".to_owned()),
        project_id: None,
        actor_id: Some("actor-1".to_owned()),
        worker_id: None,
        action: None,
        status: None,
        latency_ms: None,
        fields: serde_json::Map::default(),
    };

    let stored = store.push(
        entry(
            "Authorization: Bearer TEST_BEARER_SECRET password=TEST_PASSWORD_SECRET \
             postgres://atrium:TEST_DB_SECRET@localhost:5432/db?token=TEST_QUERY_SECRET",
        ),
        now,
    );
    assert_eq!(stored.seq, 1);
    assert!(!stored.message.contains("TEST_BEARER_SECRET"));
    assert!(!stored.message.contains("TEST_PASSWORD_SECRET"));
    assert!(!stored.message.contains("TEST_DB_SECRET"));
    assert!(!stored.message.contains("TEST_QUERY_SECRET"));
    assert!(stored.message.contains("[REDACTED]"));

    let second = store.push(entry("second"), now);
    let third = store.push(entry("third"), now);
    assert_eq!(second.seq, 2);
    assert_eq!(third.seq, 3);
    let view = store.query(&OpsLogListQuery::default(), None, 10, now);
    assert_eq!(view.items.len(), 2);
    assert_eq!(view.items[0].seq, 3);
    assert_eq!(view.items[1].seq, 2);
    assert_eq!(view.retention.stored_entries, 2);
    assert_eq!(view.retention.dropped_entries, 1);
    assert!(!view.retention.persistent);
    assert!(view.retention.single_process);

    // Secret field names are redacted unconditionally, including extra fields.
    let mut sensitive = entry("sensitive fields");
    sensitive.fields.insert(
        "cookie".to_owned(),
        serde_json::Value::String("TEST_COOKIE".to_owned()),
    );
    sensitive.fields.insert(
        "note".to_owned(),
        serde_json::Value::String("Bearer TEST_NOTE_SECRET".to_owned()),
    );
    let stored = store.push(sensitive, now);
    assert_eq!(
        stored.fields.get("cookie"),
        Some(&serde_json::Value::String("[REDACTED]".to_owned()))
    );
    let note = stored
        .fields
        .get("note")
        .and_then(serde_json::Value::as_str)
        .expect("note");
    assert!(!note.contains("TEST_NOTE_SECRET"));

    let line = redact_output_line(
        "atrium request token=TEST_OUTPUT_SECRET atr_pat_TEST_output_token_value",
    );
    assert!(!line.contains("TEST_OUTPUT_SECRET"));
    assert!(!line.contains("atr_pat_TEST_output_token_value"));
    assert!(line.contains("[REDACTED]"));
}

#[test]
fn log_store_retains_bounded_bytes_and_age() {
    let now = ts("2026-12-15T12:00:00.000Z");
    let store = LogStore::new(LogStoreConfig::new(10, 256, 5_000));
    let entry = |timestamp: Timestamp| OpsLogEntry {
        seq: 0,
        timestamp,
        level: OpsLogLevel::Info,
        target: "t".to_owned(),
        message: "x".repeat(250),
        request_id: None,
        project_id: None,
        actor_id: None,
        worker_id: None,
        action: None,
        status: None,
        latency_ms: None,
        fields: serde_json::Map::default(),
    };
    let stored = store.push(entry(now), now);
    let retention = store.retention_at(now);
    assert!(retention.stored_bytes <= 256 || retention.stored_entries == 0);
    let _ = stored;

    let fresh = LogStore::new(LogStoreConfig::new(10, 4096, 1_000));
    fresh.push(entry(now), now);
    let later = ts("2026-12-15T12:00:10.000Z");
    let view = fresh.query(&OpsLogListQuery::default(), None, 10, later);
    assert_eq!(view.items, Vec::<OpsLogEntry>::new());
    assert_eq!(view.retention.dropped_entries, 1);
}
