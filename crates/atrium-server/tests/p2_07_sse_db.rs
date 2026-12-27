//! P2-07 real-Postgres SSE tests: Last-Event-ID/after_seq replay, live tail ordering with no
//! gaps/duplicates, project/allowlist/visibility isolation, invalid cursors, keepalive,
//! revocation stream close and redaction.

#![allow(
    clippy::similar_names,
    clippy::assert_is_empty,
    clippy::int_plus_one,
    clippy::format_push_string,
    clippy::match_same_arms,
    clippy::bool_assert_comparison,
    clippy::too_many_lines
)]

mod p2_07_support;
mod support;

use std::fmt::Write as _;
use std::time::Duration;

use atrium_contracts::events::SseFrame;
use atrium_server::queue::{
    AppendWorkerEventsRequest, ClaimContext, CommandKind, QueueService, WorkerEventInput,
};
use atrium_server::tokens::{TokenKind, generate_token, hash_token};
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use uuid::Uuid;

use p2_07_support::{
    TestApp, add_membership, bearer_headers, create_pat, login, seed_account, seed_project,
    seed_worker, send, send_json, short_sse_config,
};
use support::db::migrated_test_db_or_skip;

struct LiveServer {
    addr: std::net::SocketAddr,
    handle: tokio::task::JoinHandle<()>,
}

impl LiveServer {
    async fn spawn(app: &TestApp) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let router = app.router.clone();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Self { addr, handle }
    }
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

struct SseStream {
    reader: BufReader<TcpStream>,
    buffer: String,
    closed: bool,
}

impl SseStream {
    async fn connect(
        server: &LiveServer,
        path: &str,
        headers: &[(&str, String)],
    ) -> (u16, String, Self) {
        let mut stream = TcpStream::connect(server.addr).await.expect("connect");
        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: AtriumSseTest/1.0\r\n\
             Accept: text/event-stream\r\nConnection: close\r\n"
        );
        for (name, value) in headers {
            let _ = write!(request, "{name}: {value}\r\n");
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).await.expect("status");
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|value| value.parse::<u16>().ok())
            .expect("status code");
        let mut header_text = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).await.expect("header");
            if line.trim_end_matches(['\r', '\n']).is_empty() {
                break;
            }
            header_text.push_str(&line);
        }
        (
            status,
            header_text,
            Self {
                reader,
                buffer: String::new(),
                closed: false,
            },
        )
    }

    async fn next_chunk(&mut self) -> bool {
        if self.closed {
            return false;
        }
        let mut size_line = String::new();
        match self.reader.read_line(&mut size_line).await {
            Ok(0) | Err(_) => {
                self.closed = true;
                return false;
            }
            Ok(_) => {}
        }
        let size_text = size_line.trim().split(';').next().unwrap_or_default();
        let Ok(size) = usize::from_str_radix(size_text, 16) else {
            self.closed = true;
            return false;
        };
        if size == 0 {
            self.closed = true;
            return false;
        }
        let mut data = vec![0_u8; size];
        if self.reader.read_exact(&mut data).await.is_err() {
            self.closed = true;
            return false;
        }
        let mut crlf = [0_u8; 2];
        if self.reader.read_exact(&mut crlf).await.is_err() {
            self.closed = true;
            return false;
        }
        self.buffer.push_str(&String::from_utf8_lossy(&data));
        true
    }

    fn frames(&self) -> Vec<SseFrame> {
        atrium_contracts::events::parse_sse_frames(&self.buffer)
    }

    async fn wait_for_frames(&mut self, count: usize, timeout: Duration) -> Vec<SseFrame> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let frames = self.frames();
            if frames.len() >= count {
                return frames;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(
                !remaining.is_zero(),
                "timeout waiting for {count} SSE frames; got {}; buffer={}",
                frames.len(),
                self.buffer
            );
            let chunk = tokio::time::timeout(remaining, self.next_chunk())
                .await
                .unwrap_or_else(|_| {
                    panic!(
                        "timeout waiting for SSE frames; got {}; buffer={}",
                        frames.len(),
                        self.buffer
                    )
                });
            if !chunk {
                return self.frames();
            }
        }
    }

    async fn wait_for_text(&mut self, needle: &str, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if self.buffer.contains(needle) {
                return true;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return self.buffer.contains(needle);
            }
            let chunk = tokio::time::timeout(remaining, self.next_chunk())
                .await
                .unwrap_or(false);
            if !chunk {
                return self.buffer.contains(needle);
            }
        }
    }

    async fn wait_closed(&mut self, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        while !self.closed {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return false;
            }
            let chunk = tokio::time::timeout(remaining, self.next_chunk())
                .await
                .unwrap_or(false);
            if !chunk {
                return self.closed;
            }
        }
        true
    }
}

async fn create_task(
    app: &TestApp,
    session: &p2_07_support::Session,
    project: Uuid,
    title: &str,
) -> Uuid {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        session.mutation_headers(),
        Some(&json!({"title": title})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Uuid::parse_str(response.body["id"].as_str().unwrap()).unwrap()
}

async fn event_ids_for_project(pool: &PgPool, project: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT event_id FROM events WHERE project_id = $1 ORDER BY seq ASC")
        .bind(project)
        .fetch_all(pool)
        .await
        .expect("project events")
}

fn assert_header_contains(header_text: &str, expected: &str) {
    let lower = header_text.to_ascii_lowercase();
    assert!(
        lower.contains(&expected.to_ascii_lowercase()),
        "expected header {expected:?} in {header_text:?}"
    );
}

#[tokio::test]
async fn passive_streams_cannot_outlive_idle_expiry_or_project_deletion() {
    let Some(db) = migrated_test_db_or_skip("sse_idle_expiry").await else {
        return;
    };
    let clock = std::sync::Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, 4096, clock.clone());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "sse-idle", owner).await;
    let server = LiveServer::spawn(&app).await;
    for idle in [true, false] {
        let session = login(&app, "owner@example.test").await;
        let cookie = [("Cookie", session.cookie.clone())];
        let base = format!("/api/v1/projects/{project}");
        let (status, _, mut all) = SseStream::connect(&server, "/api/v1/me/events", &cookie).await;
        assert_eq!(status, 200);
        let (status, _, mut scoped) =
            SseStream::connect(&server, &format!("{base}/events"), &cookie).await;
        assert_eq!(status, 200);
        for stream in [&mut all, &mut scoped] {
            assert!(
                stream
                    .wait_for_text("keepalive", Duration::from_secs(2))
                    .await
            );
        }
        if idle {
            clock.set(clock.current() + atrium_server::auth::DEFAULT_SESSION_IDLE_TIMEOUT);
        } else {
            let deleted = send_json(
                &app,
                Method::DELETE,
                &base,
                session.mutation_headers(),
                None,
            )
            .await;
            assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
        }
        for stream in [&mut all, &mut scoped] {
            assert!(
                stream.wait_closed(Duration::from_secs(2)).await,
                "idle={idle}"
            );
            assert!(
                stream.frames().is_empty(),
                "a hidden project event was delivered"
            );
        }
    }
    drop(server);
    drop(app);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn changing_membership_or_token_stops_delivery_before_the_next_batch() {
    for change in [
        "membership",
        "demotion",
        "project_grant",
        "rotation",
        "events_scope",
        "session",
    ] {
        let Some(db) = migrated_test_db_or_skip("sse_access_change").await else {
            return;
        };
        // A nonempty batch needs its own check even with a long idle recheck interval.
        let mut config = short_sse_config();
        config.auth_recheck_interval = Duration::from_secs(60);
        let app = TestApp::with_sse(&db, 4096, config);
        let pool = &app.pool;
        let owner = seed_account(pool, "owner@example.test", "owner").await;
        let global = change == "demotion";
        let member = seed_account(
            pool,
            "member@example.test",
            if global { "admin" } else { "member" },
        )
        .await;
        let project = seed_project(pool, "sse-current", owner).await;
        if !global {
            add_membership(pool, project, member, "viewer", owner).await;
        }
        let admin = login(&app, "owner@example.test").await;
        let credentials = if matches!(change, "membership" | "demotion" | "session") {
            ("Cookie", login(&app, "member@example.test").await.cookie)
        } else {
            let pat = create_pat(pool, member, &[project], &["events:read"], true, "live").await;
            ("Authorization", format!("Bearer {pat}"))
        };
        let server = LiveServer::spawn(&app).await;
        let (status, _, mut all) = SseStream::connect(
            &server,
            "/api/v1/me/events",
            std::slice::from_ref(&credentials),
        )
        .await;
        assert_eq!(status, 200);
        let (status, _, mut scoped) = SseStream::connect(
            &server,
            &format!("/api/v1/projects/{project}/events"),
            &[credentials],
        )
        .await;
        assert_eq!(status, 200);
        let original = create_task(&app, &admin, project, "Visible").await;
        for stream in [&mut all, &mut scoped] {
            assert!(
                stream
                    .wait_for_text(&original.to_string(), Duration::from_secs(3))
                    .await
            );
        }
        let sql = match change {
            "membership" => "DELETE FROM project_memberships WHERE account_id=$1",
            "demotion" => "UPDATE accounts SET global_role='member' WHERE id=$1",
            "project_grant" => {
                "DELETE FROM personal_access_token_projects WHERE token_id IN (SELECT id FROM personal_access_tokens WHERE account_id=$1)"
            }
            "rotation" => {
                "UPDATE personal_access_tokens SET token_hash=repeat('a',64) WHERE account_id=$1"
            }
            "events_scope" => {
                "UPDATE personal_access_tokens SET scopes=ARRAY['project:read'] WHERE account_id=$1"
            }
            _ => "UPDATE sessions SET revoked_at=now() WHERE account_id=$1",
        };
        assert_eq!(
            sqlx::query(sql)
                .bind(member)
                .execute(pool)
                .await
                .unwrap()
                .rows_affected(),
            1
        );
        let private = create_task(&app, &admin, project, "Hidden after permission loss").await;
        for stream in [&mut all, &mut scoped] {
            let closed = stream.wait_closed(Duration::from_secs(2)).await;
            assert!(
                !stream.buffer.contains(&private.to_string()),
                "delivered after {change}"
            );
            assert!(closed, "still open after {change}");
        }
        drop(server);
        drop(app);
        db.cleanup().await.unwrap();
    }
}

#[tokio::test]
async fn project_stream_delivers_the_joined_revision_and_membership_updates() {
    let Some(db) = migrated_test_db_or_skip("sse_project_change").await else {
        return;
    };
    let app = TestApp::with_sse(&db, 4096, short_sse_config());
    let owner = seed_account(&app.pool, "owner@example.test", "owner").await;
    let viewer = seed_account(&app.pool, "view@example.test", "member").await;
    let project = seed_project(&app.pool, "sse-visible", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    let admin = login(&app, "owner@example.test").await;
    let session = login(&app, "view@example.test").await;
    let server = LiveServer::spawn(&app).await;
    let base = format!("/api/v1/projects/{project}");
    let (status, _, mut stream) = SseStream::connect(
        &server,
        &format!("{base}/events"),
        &[("Cookie", session.cookie)],
    )
    .await;
    assert_eq!(status, 200);
    for (path, body) in [
        (
            base.clone(),
            json!({"description":"Private detail","expected_revision":1}),
        ),
        (
            format!("{base}/memberships/{viewer}"),
            json!({"role":"member"}),
        ),
    ] {
        let response = send_json(
            &app,
            Method::PATCH,
            &path,
            admin.mutation_headers(),
            Some(&body),
        )
        .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
    assert!(
        stream
            .wait_for_text("membership.updated", Duration::from_secs(2))
            .await
    );
    let frames = stream.frames();
    assert_eq!(frames.len(), 2);
    let first: Value = serde_json::from_str(&frames[0].data).unwrap();
    assert_eq!(first["type"], "project.updated");
    assert_eq!(
        first["resource"],
        json!({"kind":"project","id":project,"revision":2})
    );
    assert_eq!(first["payload"]["changed_fields"], json!(["description"]));
    assert!(!stream.buffer.contains("Private detail"));
    let second: Value = serde_json::from_str(&frames[1].data).unwrap();
    assert_eq!(second["payload"]["role"], "member");
    assert_eq!(second["payload"]["account_id"], json!(viewer));
    drop(stream);
    drop(server);
    drop(app);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn sse_replays_live_tails_resumes_without_gaps_or_duplicates() {
    let Some(db) =
        migrated_test_db_or_skip("sse_replays_live_tails_resumes_without_gaps_or_duplicates").await
    else {
        return;
    };
    let app = TestApp::with_sse(&db, 4096, short_sse_config());
    let owner = seed_account(&app.pool, "sse-owner@example.test", "owner").await;
    let viewer = seed_account(&app.pool, "sse-viewer@example.test", "member").await;
    let project_a = seed_project(&app.pool, "sse-a", owner).await;
    let project_b = seed_project(&app.pool, "sse-b", owner).await;
    add_membership(&app.pool, project_a, viewer, "viewer", owner).await;
    let owner_session = login(&app, "sse-owner@example.test").await;
    let pat = create_pat(
        &app.pool,
        viewer,
        &[project_a],
        &["events:read"],
        false,
        "sse-pat",
    )
    .await;
    let pat_headers = vec![("Authorization", format!("Bearer {pat}"))];

    // Seed events in both projects, including a worker run event with a secret payload.
    let task_a = create_task(&app, &owner_session, project_a, "Replay task").await;
    let _task_b = create_task(&app, &owner_session, project_b, "Other project task").await;
    let served = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task_a}/queue"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(served.status, StatusCode::OK, "{}", served.text);
    let worker = seed_worker(&app.pool, "sse-worker").await;
    let service = QueueService::new(app.pool.clone());
    let claimed = service
        .claim_next(&ClaimContext {
            worker_id: worker,
            allowed_project_ids: vec![project_a],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim")
        .expect("command");
    service
        .append_worker_events(&AppendWorkerEventsRequest {
            command_id: claimed.command.id,
            worker_id: worker,
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            events: vec![WorkerEventInput {
                worker_seq: 1,
                event_type: "run.log".to_owned(),
                occurred_at: OffsetDateTime::now_utc(),
                payload: json!({"line": "hello", "password": "TEST_SseSecret"}),
            }],
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("append worker events");
    let project_a_events = event_ids_for_project(&app.pool, project_a).await;
    let project_b_events = event_ids_for_project(&app.pool, project_b).await;
    assert!(!project_a_events.is_empty());
    assert!(!project_b_events.is_empty());
    let expected_initial = project_a_events.len();

    let server = LiveServer::spawn(&app).await;
    let (status, headers, mut stream) = SseStream::connect(
        &server,
        &format!("/api/v1/events?project_id={project_a}&last_event_id=0"),
        &pat_headers,
    )
    .await;
    assert_eq!(status, 200);
    assert_header_contains(&headers, "content-type: text/event-stream; charset=utf-8");
    assert_header_contains(&headers, "cache-control: no-cache");
    assert_header_contains(&headers, "x-accel-buffering: no");
    assert_header_contains(&headers, "x-atrium-stream-seq:");
    assert!(
        stream
            .wait_for_text("retry: 3000", Duration::from_secs(2))
            .await,
        "missing retry preamble: {}",
        stream.buffer
    );
    let frames = stream
        .wait_for_frames(expected_initial, Duration::from_secs(4))
        .await;
    assert_eq!(frames.len(), expected_initial);
    let mut last_seq = 0_u64;
    for frame in &frames {
        let id: u64 = frame.id.parse().expect("numeric SSE id");
        let envelope: Value = serde_json::from_str(&frame.data).expect("envelope JSON");
        assert_eq!(envelope["seq"].as_u64(), Some(id));
        assert_eq!(frame.event, envelope["type"].as_str().unwrap());
        assert_eq!(envelope["version"], 1);
        assert_eq!(envelope["project_id"], project_a.to_string());
        assert_eq!(envelope["stream_id"], format!("project:{project_a}"));
        assert!(envelope["actor"]["id"].as_str().is_some());
        assert!(
            id > last_seq,
            "frames strictly increasing without duplicates"
        );
        last_seq = id;
        assert!(Uuid::parse_str(envelope["id"].as_str().unwrap()).is_ok());
    }
    assert!(!stream.buffer.contains("TEST_SseSecret"));
    assert!(
        stream.buffer.contains("\"password\":\"[REDACTED]\"")
            || stream.buffer.contains("\"password\": \"[REDACTED]\""),
        "worker secret payload was not redacted: {}",
        stream.buffer
    );
    for other_event in &project_b_events {
        assert!(
            !stream.buffer.contains(&other_event.to_string()),
            "project B event leaked into filtered stream"
        );
    }

    // Live event arrives after connect.
    let live_task = create_task(&app, &owner_session, project_a, "Live task").await;
    let frames_with_live = stream
        .wait_for_frames(expected_initial + 1, Duration::from_secs(4))
        .await;
    assert_eq!(frames_with_live.len(), expected_initial + 1);
    let live_frame = frames_with_live.last().unwrap();
    let live_seq: u64 = live_frame.id.parse().unwrap();
    assert!(live_seq > last_seq);
    let live_envelope: Value = serde_json::from_str(&live_frame.data).unwrap();
    assert_eq!(live_envelope["type"], "task.created");
    assert_eq!(live_envelope["resource"]["id"], live_task.to_string());
    assert_eq!(live_envelope["project_id"], project_a.to_string());
    last_seq = live_seq;
    drop(stream);

    // Reconnect with Last-Event-ID replays only missed events (no duplicates/gaps).
    let after_task = create_task(&app, &owner_session, project_a, "After disconnect").await;
    let (status, _, mut resumed) = SseStream::connect(
        &server,
        &format!("/api/v1/events?project_id={project_a}"),
        &[
            ("Authorization", format!("Bearer {pat}")),
            ("Last-Event-ID", last_seq.to_string()),
        ],
    )
    .await;
    assert_eq!(status, 200);
    let resumed_frames = resumed.wait_for_frames(1, Duration::from_secs(4)).await;
    assert_eq!(resumed_frames.len(), 1, "only the missed event replays");
    let resumed_envelope: Value = serde_json::from_str(&resumed_frames[0].data).unwrap();
    assert_eq!(resumed_envelope["type"], "task.created");
    assert_eq!(resumed_envelope["resource"]["id"], after_task.to_string());
    let resumed_seq: u64 = resumed_frames[0].id.parse().unwrap();
    assert_eq!(resumed_seq, last_seq + 1);
    drop(resumed);

    // Query fallback `last_event_id` and `after_seq` behave identically.
    let (status, _, mut fallback) = SseStream::connect(
        &server,
        &format!("/api/v1/events?project_id={project_a}&last_event_id={resumed_seq}"),
        &pat_headers,
    )
    .await;
    assert_eq!(status, 200);
    let fallback_task = create_task(&app, &owner_session, project_a, "Fallback task").await;
    let fallback_frames = fallback.wait_for_frames(1, Duration::from_secs(4)).await;
    assert_eq!(fallback_frames.len(), 1);
    let fallback_envelope: Value = serde_json::from_str(&fallback_frames[0].data).unwrap();
    assert_eq!(
        fallback_envelope["resource"]["id"],
        fallback_task.to_string()
    );
    assert!(fallback_frames[0].id.parse::<u64>().unwrap() > resumed_seq);
    drop(fallback);

    // Project alias route streams the same project stream with its own header.
    let (status, headers, mut alias) = SseStream::connect(
        &server,
        &format!("/api/v1/projects/{project_a}/events?last_event_id=0"),
        &pat_headers,
    )
    .await;
    assert_eq!(status, 200);
    assert_header_contains(&headers, "text/event-stream");
    let alias_frames = alias
        .wait_for_frames(expected_initial + 1, Duration::from_secs(4))
        .await;
    assert!(alias_frames.len() > expected_initial);
    assert!(alias_frames.iter().all(
        |frame| serde_json::from_str::<Value>(&frame.data).unwrap()["project_id"]
            == project_a.to_string()
    ));
    drop(alias);
    drop(server);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn sse_enforces_auth_visibility_keepalive_and_revocation_close() {
    let Some(db) =
        migrated_test_db_or_skip("sse_enforces_auth_visibility_keepalive_and_revocation_close")
            .await
    else {
        return;
    };
    let app = TestApp::with_sse(&db, 4096, short_sse_config());
    let owner = seed_account(&app.pool, "sse2-owner@example.test", "owner").await;
    let viewer = seed_account(&app.pool, "sse2-viewer@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "sse2-outsider@example.test", "member").await;
    let project_a = seed_project(&app.pool, "sse2-a", owner).await;
    let project_b = seed_project(&app.pool, "sse2-b", owner).await;
    add_membership(&app.pool, project_a, viewer, "viewer", owner).await;
    let owner_session = login(&app, "sse2-owner@example.test").await;
    let viewer_session = login(&app, "sse2-viewer@example.test").await;
    let outsider_session = login(&app, "sse2-outsider@example.test").await;
    let pat_a = create_pat(
        &app.pool,
        viewer,
        &[project_a],
        &["events:read"],
        false,
        "sse2-pat-a",
    )
    .await;
    let pat_b = create_pat(
        &app.pool,
        owner,
        &[project_b],
        &["events:read"],
        false,
        "sse2-pat-b",
    )
    .await;
    let pat_no_scope = create_pat(
        &app.pool,
        viewer,
        &[project_a],
        &["task:read"],
        false,
        "sse2-pat-no-scope",
    )
    .await;
    let agent_generated = generate_token(TokenKind::Agent).expect("agent token");
    sqlx::query(
        "INSERT INTO agent_tokens (id, name, token_hash, token_prefix, scopes, created_by) \
         VALUES ($1, 'sse-agent', $2, $3, ARRAY['worker:claim'], $4)",
    )
    .bind(Uuid::now_v7())
    .bind(&agent_generated.token_hash)
    .bind(&agent_generated.token_prefix)
    .bind(owner)
    .execute(&app.pool)
    .await
    .expect("agent token row");

    let event_a = create_task(&app, &owner_session, project_a, "A task").await;
    let event_b = create_task(&app, &owner_session, project_b, "B task").await;
    let a_ids = event_ids_for_project(&app.pool, project_a).await;
    let b_ids = event_ids_for_project(&app.pool, project_b).await;

    // Authz/error cases via router (non-stream error envelopes).
    let unauth = send(&app, Method::GET, "/api/v1/events", HeaderMap::new(), None).await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");
    let agent_denied = send(
        &app,
        Method::GET,
        "/api/v1/events",
        bearer_headers(&agent_generated.token),
        None,
    )
    .await;
    agent_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let no_scope = send(
        &app,
        Method::GET,
        &format!("/api/v1/events?project_id={project_a}"),
        bearer_headers(&pat_no_scope),
        None,
    )
    .await;
    no_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let wrong_project = send(
        &app,
        Method::GET,
        &format!("/api/v1/events?project_id={project_b}"),
        bearer_headers(&pat_a),
        None,
    )
    .await;
    wrong_project.assert_error(StatusCode::NOT_FOUND, "not_found");
    let wrong_project_path = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_b}/events"),
        bearer_headers(&pat_a),
        None,
    )
    .await;
    wrong_project_path.assert_error(StatusCode::NOT_FOUND, "not_found");
    let outsider_project = send(
        &app,
        Method::GET,
        &format!("/api/v1/events?project_id={project_a}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    outsider_project.assert_error(StatusCode::NOT_FOUND, "not_found");
    // An authenticated member with no memberships gets an authorized but empty live stream; raw
    // connect below verifies it.
    let invalid_id = send(
        &app,
        Method::GET,
        "/api/v1/events?last_event_id=oops",
        bearer_headers(&pat_a),
        None,
    )
    .await;
    invalid_id.assert_error(StatusCode::BAD_REQUEST, "malformed_request");

    let server = LiveServer::spawn(&app).await;

    // Visitor with no memberships: unfiltered stream replays no project events.
    let (status, _, mut empty_stream) = SseStream::connect(
        &server,
        "/api/v1/events?last_event_id=0",
        &[("Cookie", outsider_session.cookie.clone())],
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        empty_stream
            .wait_for_text("retry: 3000", Duration::from_secs(2))
            .await
    );
    tokio::time::sleep(Duration::from_millis(120)).await;
    let _ = empty_stream.next_chunk().await;
    assert!(empty_stream.frames().is_empty(), "no events for outsider");
    drop(empty_stream);

    // PAT allowlist A unfiltered stream only sees project A.
    let (status, _, mut pat_stream) = SseStream::connect(
        &server,
        "/api/v1/events?last_event_id=0",
        &[("Authorization", format!("Bearer {pat_a}"))],
    )
    .await;
    assert_eq!(status, 200);
    let frames = pat_stream
        .wait_for_frames(a_ids.len(), Duration::from_secs(4))
        .await;
    assert_eq!(frames.len(), a_ids.len());
    for frame in &frames {
        let envelope: Value = serde_json::from_str(&frame.data).unwrap();
        assert_eq!(envelope["project_id"], project_a.to_string());
    }
    assert!(!pat_stream.buffer.contains(&b_ids[0].to_string()));
    // Keepalive comment arrives on the short test interval.
    assert!(
        pat_stream
            .wait_for_text(": keepalive", Duration::from_secs(2))
            .await,
        "expected keepalive comment: {}",
        pat_stream.buffer
    );
    drop(pat_stream);

    // Session member unfiltered stream also sees only project A.
    let (status, _, mut session_stream) = SseStream::connect(
        &server,
        "/api/v1/events?last_event_id=0",
        &[("Cookie", viewer_session.cookie.clone())],
    )
    .await;
    assert_eq!(status, 200);
    let frames = session_stream
        .wait_for_frames(a_ids.len(), Duration::from_secs(4))
        .await;
    assert_eq!(frames.len(), a_ids.len());
    for frame in &frames {
        let envelope: Value = serde_json::from_str(&frame.data).unwrap();
        assert_eq!(envelope["project_id"], project_a.to_string());
    }
    assert!(!session_stream.buffer.contains(&b_ids[0].to_string()));
    drop(session_stream);

    // PAT allowlist B can stream B, but not A.
    let (status, _, mut b_stream) = SseStream::connect(
        &server,
        &format!("/api/v1/events?project_id={project_b}&last_event_id=0"),
        &[("Authorization", format!("Bearer {pat_b}"))],
    )
    .await;
    assert_eq!(status, 200);
    let b_frames = b_stream
        .wait_for_frames(b_ids.len(), Duration::from_secs(4))
        .await;
    assert_eq!(b_frames.len(), b_ids.len());
    drop(b_stream);

    // Revoking the PAT closes the open stream on the next auth re-check.
    let (status, _, mut revocable) = SseStream::connect(
        &server,
        &format!("/api/v1/events?project_id={project_a}&last_event_id=0"),
        &[("Authorization", format!("Bearer {pat_a}"))],
    )
    .await;
    assert_eq!(status, 200);
    let _ = revocable
        .wait_for_frames(a_ids.len(), Duration::from_secs(4))
        .await;
    let token_hash = hash_token(&pat_a);
    let updated =
        sqlx::query("UPDATE personal_access_tokens SET revoked_at = now() WHERE token_hash = $1")
            .bind(token_hash)
            .execute(&app.pool)
            .await
            .expect("revoke PAT");
    assert_eq!(updated.rows_affected(), 1);
    assert!(
        revocable.wait_closed(Duration::from_secs(3)).await,
        "revoked PAT stream did not close: {}",
        revocable.buffer
    );
    drop(revocable);

    // Project alias works with session cookie too.
    let (status, headers, mut alias) = SseStream::connect(
        &server,
        &format!("/api/v1/projects/{project_a}/events?last_event_id=0"),
        &[("Cookie", viewer_session.cookie.clone())],
    )
    .await;
    assert_eq!(status, 200);
    assert_header_contains(&headers, "text/event-stream; charset=utf-8");
    let alias_frames = alias
        .wait_for_frames(a_ids.len(), Duration::from_secs(4))
        .await;
    assert_eq!(alias_frames.len(), a_ids.len());
    drop(alias);
    let _ = (event_a, event_b);

    drop(server);
    drop(app);
    db.cleanup().await.expect("cleanup");
}
