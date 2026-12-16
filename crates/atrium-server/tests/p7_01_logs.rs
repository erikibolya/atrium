//! P7-01 bounded ring buffer and structured tracing capture tests: redaction of fake secrets,
//! field extraction, filters, cursor/caps, overflow, retention and concurrent access.

#![allow(clippy::too_many_lines, clippy::similar_names)]

use std::sync::Arc;
use std::thread;

use atrium_contracts::ids::ProjectId;
use atrium_contracts::ops::{OpsLogEntry, OpsLogLevel, OpsLogListQuery};
use atrium_contracts::time::Timestamp;
use atrium_server::observability::logging::{
    LogCaptureLayer, LogStore, LogStoreConfig, current_timestamp, redact_output_line,
};
use tracing_subscriber::prelude::*;
use uuid::Uuid;

fn ts(value: &str) -> Timestamp {
    Timestamp::parse(value).expect("canonical timestamp")
}

fn entry(seq_message: &str, timestamp: Timestamp) -> OpsLogEntry {
    OpsLogEntry {
        seq: 0,
        timestamp,
        level: OpsLogLevel::Info,
        target: "atrium_server::unit".to_owned(),
        message: seq_message.to_owned(),
        request_id: None,
        project_id: None,
        actor_id: None,
        worker_id: None,
        action: None,
        status: None,
        latency_ms: None,
        fields: serde_json::Map::default(),
    }
}

#[test]
fn tracing_layer_captures_structured_fields_and_redacts_fake_secrets() {
    let store = LogStore::new(LogStoreConfig::new(100, 256 * 1024, 7 * 24 * 3_600_000));
    let subscriber = tracing_subscriber::registry().with(LogCaptureLayer::new(store.clone()));
    let project_id = Uuid::now_v7();
    let request_id = Uuid::now_v7().to_string();
    tracing::subscriber::with_default(subscriber, || {
        let span = tracing::info_span!(
            "http.request",
            request_id = %request_id,
            path = "/api/v1/projects?token=TEST_QUERY_SECRET"
        );
        let _guard = span.enter();
        tracing::info!(
            target: "atrium_server::test",
            project_id = %project_id,
            actor_id = "actor-1",
            worker_id = "worker-1",
            action = "task.queue",
            status = 200_u64,
            latency_ms = 37_u64,
            authorization = "Bearer TEST_HEADER_SECRET",
            cookie = "atrium_session=TEST_COOKIE_SECRET",
            note = "DATABASE_URL=postgres://atrium:TEST_DB_SECRET@localhost:5432/atrium?sslpassword=TEST_QUERY_SECRET",
            "request failed for atr_pat_TEST_layer_secret and password=TEST_PASSWORD_SECRET"
        );
    });

    let now = current_timestamp();
    let view = store.query(&OpsLogListQuery::default(), None, 10, now);
    assert_eq!(view.items.len(), 1, "captured entries: {:?}", view.items);
    let captured = &view.items[0];
    assert_eq!(captured.level, OpsLogLevel::Info);
    assert_eq!(captured.target, "atrium_server::test");
    assert_eq!(captured.request_id.as_deref(), Some(request_id.as_str()));
    assert_eq!(captured.project_id, Some(ProjectId::from_uuid(project_id)));
    assert_eq!(captured.actor_id.as_deref(), Some("actor-1"));
    assert_eq!(captured.worker_id.as_deref(), Some("worker-1"));
    assert_eq!(captured.action.as_deref(), Some("task.queue"));
    assert_eq!(captured.status.as_deref(), Some("200"));
    assert_eq!(captured.latency_ms, Some(37));
    assert!(captured.message.contains("[REDACTED]"));
    assert_eq!(
        captured.fields.get("authorization"),
        Some(&serde_json::Value::String("[REDACTED]".to_owned()))
    );
    assert_eq!(
        captured.fields.get("cookie"),
        Some(&serde_json::Value::String("[REDACTED]".to_owned()))
    );
    let serialized = serde_json::to_string(captured).expect("serialize");
    for secret in [
        "TEST_HEADER_SECRET",
        "TEST_COOKIE_SECRET",
        "TEST_DB_SECRET",
        "TEST_PASSWORD_SECRET",
        "atr_pat_TEST_layer_secret",
        "TEST_QUERY_SECRET",
    ] {
        assert!(
            !serialized.contains(secret),
            "captured log leaked {secret}: {serialized}"
        );
    }
}

#[test]
fn ring_store_filters_cursor_caps_and_retention() {
    let t0 = ts("2026-12-15T12:00:00.000Z");
    let t1 = ts("2026-12-15T12:01:00.000Z");
    let t2 = ts("2026-12-15T12:02:00.000Z");
    let project = ProjectId::from_uuid(Uuid::now_v7());
    let store = LogStore::new(LogStoreConfig::new(10, 1024 * 1024, 3_600_000));

    let mut first = entry("alpha login atr_pat_TEST_filter_secret", t0);
    first.level = OpsLogLevel::Error;
    first.target = "atrium_server::auth".to_owned();
    first.request_id = Some("req-a".to_owned());
    first.project_id = Some(project);
    first.actor_id = Some("actor-a".to_owned());
    first.worker_id = Some("worker-a".to_owned());
    first.action = Some("auth.login".to_owned());
    first.status = Some("401".to_owned());
    first.latency_ms = Some(12);
    let first = store.push(first, t0);

    let mut second = entry("beta task queued", t1);
    second.level = OpsLogLevel::Warn;
    second.target = "atrium_server::queue".to_owned();
    second.request_id = Some("req-b".to_owned());
    let second = store.push(second, t1);

    let mut third = entry("gamma queue flushed", t2);
    third.level = OpsLogLevel::Info;
    third.target = "atrium_server::queue::worker".to_owned();
    third.request_id = Some("req-c".to_owned());
    let third = store.push(third, t2);

    assert_eq!((first.seq, second.seq, third.seq), (1, 2, 3));

    // Filters: exact level, target prefix, request_id, project, actor/worker, text query, since.
    let by_level = store.query(
        &OpsLogListQuery {
            level: Some(OpsLogLevel::Warn),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(by_level.items.len(), 1);
    assert_eq!(by_level.items[0].seq, 2);

    let by_target = store.query(
        &OpsLogListQuery {
            target: Some("atrium_server::queue".to_owned()),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(by_target.items.len(), 2);
    assert_eq!(by_target.items[0].seq, 3);

    let by_target_exact = store.query(
        &OpsLogListQuery {
            target: Some("atrium_server::que".to_owned()),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(by_target_exact.items, Vec::<OpsLogEntry>::new());

    let by_request = store.query(
        &OpsLogListQuery {
            request_id: Some("req-a".to_owned()),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(by_request.items.len(), 1);
    assert_eq!(by_request.items[0].actor_id.as_deref(), Some("actor-a"));
    assert_eq!(by_request.items[0].worker_id.as_deref(), Some("worker-a"));
    assert_eq!(by_request.items[0].action.as_deref(), Some("auth.login"));
    assert_eq!(by_request.items[0].status.as_deref(), Some("401"));
    assert_eq!(by_request.items[0].latency_ms, Some(12));
    assert!(!by_request.items[0].message.contains("TEST_filter_secret"));
    assert!(by_request.items[0].message.contains("[REDACTED]"));

    let by_project = store.query(
        &OpsLogListQuery {
            project_id: Some(project),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(by_project.items.len(), 1);
    assert_eq!(by_project.items[0].seq, 1);

    let by_text = store.query(
        &OpsLogListQuery {
            q: Some("FLUSHED".to_owned()),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(by_text.items.len(), 1);
    assert_eq!(by_text.items[0].seq, 3);

    let since = store.query(
        &OpsLogListQuery {
            since: Some(t1),
            ..OpsLogListQuery::default()
        },
        None,
        10,
        t2,
    );
    assert_eq!(since.items.len(), 2);
    assert_eq!(since.items[0].seq, 3);

    // Cursor pagination: newest first, before_seq excludes newer or equal entries.
    let page1 = store.query(&OpsLogListQuery::default(), None, 2, t2);
    assert_eq!(page1.items.len(), 2);
    assert!(page1.has_more);
    assert_eq!(page1.next_seq, Some(2));
    let page2 = store.query(&OpsLogListQuery::default(), page1.next_seq, 2, t2);
    assert_eq!(page2.items.len(), 1);
    assert!(!page2.has_more);
    assert_eq!(page2.next_seq, None);
    assert_eq!(page2.items[0].seq, 1);

    // Retention prunes entries older than retention_ms at query/push time.
    let stale_now = ts("2026-12-15T14:00:00.000Z");
    let pruned = store.query(&OpsLogListQuery::default(), None, 10, stale_now);
    assert_eq!(pruned.items, Vec::<OpsLogEntry>::new());
    assert_eq!(pruned.retention.stored_entries, 0);
    assert_eq!(pruned.retention.dropped_entries, 3);
}

#[test]
fn ring_store_enforces_capacity_and_byte_caps() {
    let now = ts("2026-12-15T12:00:00.000Z");
    let store = LogStore::new(LogStoreConfig::new(3, 4096, 60_000));
    for index in 0..5 {
        store.push(entry(&format!("entry-{index}"), now), now);
    }
    let view = store.query(&OpsLogListQuery::default(), None, 10, now);
    assert_eq!(view.items.len(), 3);
    assert_eq!(view.items[0].message, "entry-4");
    assert_eq!(view.items[2].message, "entry-2");
    assert_eq!(view.retention.dropped_entries, 2);
    assert!(view.retention.stored_bytes <= 4096);

    let tiny = LogStore::new(LogStoreConfig::new(10, 256, 60_000));
    let stored = tiny.push(entry(&"x".repeat(500), now), now);
    assert_eq!(stored.seq, 1);
    let retention = tiny.retention_at(now);
    assert_eq!(retention.stored_entries, 0);
    assert_eq!(retention.dropped_entries, 1);
    assert!(retention.stored_bytes <= 256);
}

#[test]
fn ring_store_is_thread_safe_and_sequence_monotonic() {
    let now = ts("2026-12-15T12:00:00.000Z");
    let store = Arc::new(LogStore::new(LogStoreConfig::new(64, 1024 * 1024, 60_000)));
    let mut handles = Vec::new();
    for thread_index in 0..8 {
        let store = Arc::clone(&store);
        handles.push(thread::spawn(move || {
            let mut sequences = Vec::new();
            for index in 0..30 {
                let mut log = entry(&format!("t{thread_index}-{index}"), now);
                log.request_id = Some(format!("req-{thread_index}"));
                let stored = store.push(log, now);
                sequences.push(stored.seq);
            }
            sequences
        }));
    }
    let mut all_sequences = Vec::new();
    for handle in handles {
        all_sequences.extend(handle.join().expect("thread joins"));
    }
    all_sequences.sort_unstable();
    all_sequences.dedup();
    assert_eq!(all_sequences.len(), 8 * 30);
    assert_eq!(*all_sequences.first().expect("first seq"), 1);
    assert_eq!(*all_sequences.last().expect("last seq"), 240);

    let view = store.query(&OpsLogListQuery::default(), None, 200, now);
    assert_eq!(view.items.len(), 64);
    assert!(view.items.windows(2).all(|pair| pair[0].seq > pair[1].seq));
    assert_eq!(view.retention.stored_entries, 64);
    assert_eq!(view.retention.dropped_entries, 240 - 64);
    assert!(
        view.items
            .iter()
            .all(|entry| entry.message.starts_with('t'))
    );
}

#[test]
fn output_line_redaction_strips_fake_secrets() {
    let line = "2026-12-15 INFO Authorization: Bearer TEST_BEARER atr_agt_TEST_token_value \
                cookie=atrium_session=TEST_COOKIE postgres://u:TEST_DB@host/db?access_token=TEST_Q";
    let redacted = redact_output_line(line);
    for secret in [
        "TEST_BEARER",
        "atr_agt_TEST_token_value",
        "TEST_COOKIE",
        "TEST_DB",
        "TEST_Q",
    ] {
        assert!(!redacted.contains(secret), "leaked {secret}: {redacted}");
    }
    assert!(redacted.contains("[REDACTED]"));
}
