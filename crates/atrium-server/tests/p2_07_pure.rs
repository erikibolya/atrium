//! P2-07 pure validation/unit tests for artifact MIME/filename rules, storage containment,
//! SSE framing helpers and recovery interval parsing.

#![allow(clippy::too_many_lines)]

mod support;

use std::fs;
use std::time::Duration;

use atrium_contracts::common::{ActorKind, ActorRef};
use atrium_contracts::events::{
    EventEnvelope, EventType, StreamId, format_sse_event, format_sse_keepalive, format_sse_retry,
    parse_sse_frames,
};
use atrium_contracts::ids::{EventId, ProjectId};
use atrium_contracts::time::Timestamp;
use atrium_server::api::recovery::parse_recovery_interval;
use atrium_server::artifacts::{
    ArtifactConfig, ArtifactStore, detect_mime, encode_content_disposition_filename,
    validate_filename, validate_kind,
};
use atrium_server::events_api::{
    DEFAULT_SSE_AUTH_RECHECK, DEFAULT_SSE_KEEPALIVE, DEFAULT_SSE_POLL, SseConfig,
    frame_for_envelope, parse_sse_stream_text,
};
use uuid::Uuid;

#[test]
fn mime_sniffing_allowlists_images_video_json_text_and_rejects_binary() {
    assert_eq!(detect_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
    assert_eq!(detect_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
    assert_eq!(detect_mime(b"GIF89a..."), Some("image/gif"));
    assert_eq!(detect_mime(b"RIFF1234WEBPVP8 "), Some("image/webp"));
    assert_eq!(detect_mime(b"\x00\x00\x00\x18ftypmp42"), Some("video/mp4"));
    assert_eq!(
        detect_mime(&[0x1A, 0x45, 0xDF, 0xA3, 1, 2]),
        Some("video/webm")
    );
    assert_eq!(detect_mime(b"%PDF-1.7"), Some("application/pdf"));
    assert_eq!(detect_mime(br#"{"ok":true}"#), Some("application/json"));
    assert_eq!(detect_mime(b"  [1,2,3]"), Some("application/json"));
    assert_eq!(detect_mime(b"hello world\n"), Some("text/plain"));
    assert_eq!(
        detect_mime(b"<html><script>alert(1)</script>"),
        Some("text/plain")
    );
    assert_eq!(detect_mime(&[0_u8, 1, 2, 3]), None);
    assert_eq!(detect_mime(b""), None);
    assert_eq!(detect_mime(br#"{"broken": "#), Some("text/plain"));
}

#[test]
fn filename_and_kind_validation_rejects_traversal_reserved_and_control_names() {
    assert_eq!(
        validate_filename(Some(" screenshot.png ")),
        Ok("screenshot.png".to_owned())
    );
    assert_eq!(
        validate_filename(Some("report 2026-12.pdf")),
        Ok("report 2026-12.pdf".to_owned())
    );
    assert!(validate_filename(None).is_err());
    assert!(validate_filename(Some("")).is_err());
    assert!(validate_filename(Some(&"a".repeat(256))).is_err());
    for name in [
        "../evil.png",
        "dir/file.png",
        "dir\\file.png",
        "a:b.png",
        ".env",
        "name.",
        "CON.txt",
        "lpt9.log",
        "bad\u{0007}name",
        "quote\".png",
    ] {
        assert!(
            validate_filename(Some(name)).is_err(),
            "expected rejection for {name:?}"
        );
    }
    assert_eq!(
        validate_kind(" screenshot_1 "),
        Ok("screenshot_1".to_owned())
    );
    assert!(validate_kind("").is_err());
    assert!(validate_kind("BadKind").is_err());
    assert!(validate_kind("has space").is_err());
    assert!(validate_kind(&"k".repeat(65)).is_err());
    assert_eq!(
        encode_content_disposition_filename("my screenshot é.png"),
        "my%20screenshot%20%C3%A9.png"
    );
}

#[test]
fn artifact_store_is_contained_content_addressed_and_rejects_bad_keys() {
    let root = std::env::temp_dir().join(format!("atrium-p207-pure-{}", Uuid::now_v7()));
    let store = ArtifactStore::new(ArtifactConfig::new(root.clone(), 1024));
    store.check_writable().expect("root writable");
    let hex = "a".repeat(64);
    let key = store.store_blob(&hex, b"payload-1").expect("store blob");
    assert_eq!(key, format!("sha256/aa/aa/{hex}"));
    assert_eq!(store.read_blob(&key).expect("read blob"), b"payload-1");
    // Storing identical content is idempotent; different length under the same hash is rejected.
    assert_eq!(
        store
            .store_blob(&hex, b"payload-1")
            .expect("idempotent store"),
        key
    );
    assert!(store.store_blob(&hex, b"different-length-payload").is_err());
    assert!(store.store_blob("../escape", b"x").is_err());
    assert!(store.store_blob(&"G".repeat(64), b"x").is_err());
    assert!(store.read_blob("sha256/aa/aa/../../outside").is_err());
    assert!(store.read_blob(&format!("sha256/bb/aa/{hex}")).is_err());
    assert!(store.read_blob("nope").is_err());
    // The stored blob path is derived from the hash, never a filename.
    assert!(root.join(&key).is_file());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn artifact_store_rejects_symlink_targets_on_unix() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("atrium-p207-symlink-{}", Uuid::now_v7()));
        let outside = std::env::temp_dir().join(format!("atrium-p207-outside-{}", Uuid::now_v7()));
        fs::create_dir_all(&root).unwrap();
        fs::write(&outside, b"outside-secret").unwrap();
        let hex = "c".repeat(64);
        let parent = root.join("sha256").join("cc").join("cc");
        fs::create_dir_all(&parent).unwrap();
        symlink(&outside, parent.join(&hex)).unwrap();
        let store = ArtifactStore::new(ArtifactConfig::new(root.clone(), 1024));
        assert!(store.read_blob(&format!("sha256/cc/cc/{hex}")).is_err());
        assert!(store.store_blob(&hex, b"outside-secret").is_err());
        let _ = fs::remove_file(&outside);
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn sse_framing_helpers_emit_contract_wire_format_and_parse_back() {
    let project_id = ProjectId::from_uuid(Uuid::now_v7());
    let envelope = EventEnvelope::new(
        EventId::from_uuid(Uuid::now_v7()),
        42,
        StreamId::project(project_id),
        EventType::parse("task.created").unwrap(),
        Some(project_id),
        Timestamp::parse("2026-12-15T12:34:56.789Z").unwrap(),
        ActorRef::new(ActorKind::User, "0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e02"),
        serde_json::json!({"title": "Hello"}),
    );
    let frame = frame_for_envelope(&envelope).expect("frame");
    assert!(frame.starts_with("id: 42\nevent: task.created\ndata: "));
    assert!(frame.ends_with("\n\n"));
    assert_eq!(format_sse_event(&envelope).unwrap(), frame);
    assert!(format_sse_retry().starts_with("retry: 3000\n\n"));
    assert_eq!(format_sse_keepalive(), ": keepalive\n\n");
    let stream = format!("retry: 3000\n\n: keepalive\n\n{frame}");
    let parsed = parse_sse_frames(&stream);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "42");
    assert_eq!(parsed[0].event, "task.created");
    let data: serde_json::Value = serde_json::from_str(&parsed[0].data).unwrap();
    assert_eq!(data["seq"], 42);
    assert_eq!(data["stream_id"], format!("project:{project_id}"));
    assert_eq!(data["project_id"], project_id.to_string());
    assert_eq!(parse_sse_stream_text(&stream).len(), 1);
}

#[test]
fn sse_defaults_and_recovery_interval_parsing_are_stable() {
    let config = SseConfig::default();
    assert_eq!(config.keepalive, Duration::from_secs(15));
    assert_eq!(config.keepalive, DEFAULT_SSE_KEEPALIVE);
    assert_eq!(config.poll_interval, Duration::from_millis(200));
    assert_eq!(config.poll_interval, DEFAULT_SSE_POLL);
    assert_eq!(config.auth_recheck_interval, Duration::from_secs(2));
    assert_eq!(config.auth_recheck_interval, DEFAULT_SSE_AUTH_RECHECK);
    assert_eq!(config.batch_size, 200);
    assert_eq!(parse_recovery_interval(None), Some(Duration::from_secs(30)));
    assert_eq!(parse_recovery_interval(Some("0")), None);
    assert_eq!(
        parse_recovery_interval(Some("250")),
        Some(Duration::from_millis(250))
    );
    assert_eq!(parse_recovery_interval(Some("invalid")), None);
}
