//! P9 server lifecycle/privacy fixes on real PostgreSQL:
//! - account-stream/event privacy (`/api/v1/me/events`, own account events only, project scoping)
//! - `ConnectInfo` peer IP propagation, audit/session IPs and per-IP login rate limits
//! - task soft-delete API (manager/admin only, active work refusal, parent goal reconciliation,
//!   artifact metadata cleanup, hidden from reads/board/children/runs)
//! - project restore/soft-delete lifecycle APIs (audit, hidden access, archived restore rules)

#![allow(
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::assert_is_empty,
    clippy::bool_assert_comparison,
    clippy::format_push_string
)]

mod p2_07_support;
mod support;

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::time::Duration;

use atrium_contracts::events::SseFrame;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::types::Json;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tower::ServiceExt;
use uuid::Uuid;

use p2_07_support::{
    PASSWORD, Session, TestApp, TestResponse, add_membership, login, seed_account, seed_project,
    send, send_json, short_sse_config,
};

use support::db::migrated_test_db_or_skip;

fn task_id_from(body: &Value) -> Uuid {
    Uuid::parse_str(body["id"].as_str().expect("task id")).expect("task uuid")
}

async fn create_task(app: &TestApp, session: &Session, project: Uuid, body: Value) -> Uuid {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project}/tasks"),
        session.mutation_headers(),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    task_id_from(&response.body)
}

async fn send_with_peer(
    app: &TestApp,
    method: Method,
    uri: &str,
    mut headers: HeaderMap,
    body: Option<&Value>,
    peer: Option<SocketAddr>,
) -> TestResponse {
    let bytes = body.map_or_default(|value| serde_json::to_vec(value).expect("encode body"));
    if body.is_some() && !headers.contains_key(header::CONTENT_TYPE) {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    if !headers.contains_key(header::USER_AGENT) {
        headers.insert(
            header::USER_AGENT,
            HeaderValue::from_static("AtriumP901Test/1.0"),
        );
    }
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in &headers {
        builder = builder.header(name, value);
    }
    let mut request = builder.body(Body::from(bytes)).expect("request");
    if let Some(peer) = peer {
        request.extensions_mut().insert(ConnectInfo(peer));
    }
    let response = app
        .router
        .clone()
        .oneshot(request)
        .await
        .expect("infallible response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read body")
        .to_vec();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    TestResponse {
        status,
        headers,
        body,
        text,
        bytes,
    }
}

fn peer(ip: [u8; 4], port: u16) -> SocketAddr {
    SocketAddr::from((ip, port))
}

async fn latest_session_ip(pool: &PgPool, account_id: Uuid) -> Option<String> {
    sqlx::query_scalar(
        "SELECT ip_address FROM sessions WHERE account_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await
    .expect("session lookup")
    .flatten()
}

async fn raw_login(addr: SocketAddr, email: &str) -> String {
    let body = json!({"email": email, "password": PASSWORD}).to_string();
    let request = format!(
        "POST /api/v1/auth/login HTTP/1.1\r\n\
         Host: 127.0.0.1\r\n\
         User-Agent: AtriumP901Live/1.0\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream
        .write_all(request.as_bytes())
        .await
        .expect("write request");
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .await
        .expect("read response");
    response
}

struct LiveServer {
    addr: SocketAddr,
    handle: tokio::task::JoinHandle<()>,
}

impl LiveServer {
    async fn spawn(app: &TestApp) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let router = app.router.clone();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Self { addr, handle }
    }

    async fn spawn_with_connect_info(app: &TestApp) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let router = app.router.clone();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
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
    async fn connect(server: &LiveServer, path: &str, headers: &[(&str, String)]) -> Self {
        let mut stream = TcpStream::connect(server.addr).await.expect("connect");
        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: AtriumP901Sse/1.0\r\n\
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
            .unwrap_or(0);
        assert_eq!(status, 200, "SSE connect failed: {status_line}");
        let mut header_text = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).await.expect("header");
            if line.trim_end_matches(['\r', '\n']).is_empty() {
                break;
            }
            header_text.push_str(&line);
        }
        Self {
            reader,
            buffer: String::new(),
            closed: false,
        }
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
            if !tokio::time::timeout(remaining, self.next_chunk())
                .await
                .unwrap_or(false)
            {
                return self.buffer.contains(needle);
            }
        }
    }

    async fn drain_for(&mut self, duration: Duration) {
        let deadline = tokio::time::Instant::now() + duration;
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            if !tokio::time::timeout(remaining, self.next_chunk())
                .await
                .unwrap_or(false)
            {
                break;
            }
        }
    }
}

async fn insert_account_event(
    pool: &PgPool,
    account_id: Uuid,
    event_type: &str,
    payload: Value,
) -> Uuid {
    let event_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO events (event_id, type, schema_version, project_id, stream_id, actor_type, \
         actor_id, resource_kind, resource_id, payload, occurred_at) \
         VALUES ($1, $2, 1, NULL, $3, 'system', 'system', 'notification', $1::text, $4, now())",
    )
    .bind(event_id)
    .bind(event_type)
    .bind(format!("account:{account_id}"))
    .bind(Json(payload))
    .execute(pool)
    .await
    .expect("insert account event");
    event_id
}

#[tokio::test]
async fn sse_account_events_are_private_and_include_own_events() {
    let Some(db) =
        migrated_test_db_or_skip("sse_account_events_are_private_and_include_own_events").await
    else {
        return;
    };
    let app = TestApp::with_sse(&db, 4096, short_sse_config());
    let admin = seed_account(&app.pool, "p9-privacy-admin@example.test", "admin").await;
    let viewer = seed_account(&app.pool, "p9-privacy-viewer@example.test", "member").await;
    let other = seed_account(&app.pool, "p9-privacy-other@example.test", "member").await;
    let project = seed_project(&app.pool, "p9-privacy", admin).await;
    add_membership(&app.pool, project, viewer, "viewer", admin).await;
    let admin_session = login(&app, "p9-privacy-admin@example.test").await;
    let viewer_session = login(&app, "p9-privacy-viewer@example.test").await;

    let task = create_task(
        &app,
        &admin_session,
        project,
        json!({"title": "Privacy project event"}),
    )
    .await;
    let project_event_id: Uuid = sqlx::query_scalar(
        "SELECT event_id FROM events WHERE type = 'task.created' AND resource_id = $1",
    )
    .bind(task.to_string())
    .fetch_one(&app.pool)
    .await
    .expect("project event id");

    let viewer_event = insert_account_event(
        &app.pool,
        viewer,
        "notification.created",
        json!({"kind": "test", "for": "viewer"}),
    )
    .await;
    let hidden_project = seed_project(&app.pool, "hidden-from-viewer", admin).await;
    let hidden_notification = insert_account_event(
        &app.pool,
        viewer,
        "notification.created",
        json!({"kind":"test","project_id":hidden_project}),
    )
    .await;
    let admin_event = insert_account_event(
        &app.pool,
        admin,
        "notification.created",
        json!({"kind": "test", "for": "admin"}),
    )
    .await;
    let other_event = insert_account_event(
        &app.pool,
        other,
        "notification.created",
        json!({"kind": "test", "for": "other"}),
    )
    .await;

    let server = LiveServer::spawn(&app).await;

    // Member `/api/v1/me/events`: own account event + visible project event, never other accounts.
    let mut member_stream = SseStream::connect(
        &server,
        "/api/v1/me/events?last_event_id=0",
        &[("Cookie", viewer_session.cookie.clone())],
    )
    .await;
    assert!(
        member_stream
            .wait_for_text(&viewer_event.to_string(), Duration::from_secs(3))
            .await,
        "member did not receive own account event: {}",
        member_stream.buffer
    );
    assert!(
        member_stream
            .wait_for_text(&project_event_id.to_string(), Duration::from_secs(3))
            .await,
        "member did not receive visible project event: {}",
        member_stream.buffer
    );
    member_stream.drain_for(Duration::from_millis(120)).await;
    assert!(
        !member_stream
            .buffer
            .contains(&hidden_notification.to_string())
    );
    assert!(!member_stream.buffer.contains(&hidden_project.to_string()));
    assert!(
        !member_stream.buffer.contains(&other_event.to_string()),
        "other account event leaked to member: {}",
        member_stream.buffer
    );
    assert!(
        !member_stream.buffer.contains(&admin_event.to_string()),
        "admin account event leaked to member: {}",
        member_stream.buffer
    );
    drop(member_stream);

    // Global admin unfiltered `/api/v1/events`: all project events + own account event, but never
    // another account's account event (even the other global admin event).
    let mut admin_stream = SseStream::connect(
        &server,
        "/api/v1/events?last_event_id=0",
        &[("Cookie", admin_session.cookie.clone())],
    )
    .await;
    assert!(
        admin_stream
            .wait_for_text(&admin_event.to_string(), Duration::from_secs(3))
            .await,
        "admin did not receive own account event: {}",
        admin_stream.buffer
    );
    assert!(
        admin_stream
            .wait_for_text(&project_event_id.to_string(), Duration::from_secs(3))
            .await,
        "admin did not receive project event: {}",
        admin_stream.buffer
    );
    admin_stream.drain_for(Duration::from_millis(120)).await;
    assert!(
        !admin_stream.buffer.contains(&viewer_event.to_string()),
        "global admin received another account's event: {}",
        admin_stream.buffer
    );
    assert!(
        !admin_stream.buffer.contains(&other_event.to_string()),
        "global admin received another account's event: {}",
        admin_stream.buffer
    );
    drop(admin_stream);

    // Project-scoped stream is unchanged: only project events, no account events.
    let mut project_stream = SseStream::connect(
        &server,
        &format!("/api/v1/projects/{project}/events?last_event_id=0"),
        &[("Cookie", viewer_session.cookie.clone())],
    )
    .await;
    assert!(
        project_stream
            .wait_for_text(&project_event_id.to_string(), Duration::from_secs(3))
            .await,
        "project event missing from project stream: {}",
        project_stream.buffer
    );
    project_stream.drain_for(Duration::from_millis(120)).await;
    assert!(
        !project_stream.buffer.contains(&viewer_event.to_string()),
        "account event leaked into project-scoped stream: {}",
        project_stream.buffer
    );
    assert!(
        !project_stream.buffer.contains(&admin_event.to_string()),
        "account event leaked into project-scoped stream: {}",
        project_stream.buffer
    );
    let frames: Vec<SseFrame> = atrium_contracts::events::parse_sse_frames(&project_stream.buffer);
    assert!(frames.iter().all(|frame| {
        let envelope: Value = serde_json::from_str(&frame.data).expect("envelope");
        envelope["project_id"] == project.to_string()
    }));
    drop(project_stream);
    drop(server);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn connect_info_peer_ip_populates_audit_session_and_rate_limits() {
    let Some(db) =
        migrated_test_db_or_skip("connect_info_peer_ip_populates_audit_session_and_rate_limits")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let noip = seed_account(&app.pool, "p9-peer-noip@example.test", "member").await;
    let peer_account = seed_account(&app.pool, "p9-peer-ip@example.test", "member").await;
    let live_account = seed_account(&app.pool, "p9-peer-live@example.test", "member").await;

    // Tower oneshot without ConnectInfo still works (existing test pattern); no peer IP stored.
    let _ = login(&app, "p9-peer-noip@example.test").await;
    assert_eq!(latest_session_ip(&app.pool, noip).await, None);

    // Health route remains reachable without ConnectInfo.
    let health = send(&app, Method::GET, "/health/live", HeaderMap::new(), None).await;
    assert_eq!(health.status, StatusCode::OK, "{}", health.text);
    assert_eq!(health.body["status"], "ok");

    // Oneshot with ConnectInfo populates session and audit IP.
    let addr_a = peer([198, 51, 100, 10], 41000);
    let response = send_with_peer(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&json!({"email": "p9-peer-ip@example.test", "password": PASSWORD})),
        Some(addr_a),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(
        latest_session_ip(&app.pool, peer_account).await.as_deref(),
        Some("198.51.100.10")
    );
    let audit_ip: Option<String> = sqlx::query_scalar(
        "SELECT ip_address FROM audit_events \
         WHERE action = 'auth.login.succeeded' AND actor_account_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(peer_account)
    .fetch_optional(&app.pool)
    .await
    .expect("audit query")
    .flatten();
    assert_eq!(audit_ip.as_deref(), Some("198.51.100.10"));

    // Per-IP login failures: five different emails from IP A trip only IP A's bucket.
    for index in 0..5 {
        let response = send_with_peer(
            &app,
            Method::POST,
            "/api/v1/auth/login",
            HeaderMap::new(),
            Some(&json!({
                "email": format!("p9-unknown-{index}@example.test"),
                "password": "Wrong_Password_Value_123!",
            })),
            Some(peer([198, 51, 100, 10], 41001 + index)),
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::UNAUTHORIZED,
            "attempt {index}: {}",
            response.text
        );
    }
    let limited = send_with_peer(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&json!({
            "email": "p9-unknown-5@example.test",
            "password": "Wrong_Password_Value_123!",
        })),
        Some(peer([198, 51, 100, 10], 41010)),
    )
    .await;
    limited.assert_error(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(limited.header("retry-after").is_some());
    let limited_ip_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events \
         WHERE action = 'auth.rate_limited' AND ip_address = '198.51.100.10'",
    )
    .fetch_one(&app.pool)
    .await
    .expect("rate limit audit");
    assert!(limited_ip_audit >= 1);

    // A different peer IP is not affected by IP A's exhausted bucket.
    let other_ip = send_with_peer(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&json!({
            "email": "p9-unknown-6@example.test",
            "password": "Wrong_Password_Value_123!",
        })),
        Some(peer([198, 51, 100, 20], 42000)),
    )
    .await;
    assert_eq!(
        other_ip.status,
        StatusCode::UNAUTHORIZED,
        "{}",
        other_ip.text
    );

    // Public invite acceptance is rate-limited per peer IP too (no shared "unknown" bucket).
    let invite_body = json!({
        "token": "not-a-real-invite-token",
        "display_name": "P9 Invite",
        "password": PASSWORD,
    });
    for index in 0..10 {
        let response = send_with_peer(
            &app,
            Method::POST,
            "/api/v1/auth/invite/accept",
            HeaderMap::new(),
            Some(&invite_body),
            Some(peer([203, 0, 113, 30], 43000 + index)),
        )
        .await;
        assert_ne!(
            response.status,
            StatusCode::TOO_MANY_REQUESTS,
            "invite attempt {index}: {}",
            response.text
        );
    }
    let invite_limited = send_with_peer(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(&invite_body),
        Some(peer([203, 0, 113, 30], 43020)),
    )
    .await;
    invite_limited.assert_error(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let invite_other_ip = send_with_peer(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(&invite_body),
        Some(peer([203, 0, 113, 40], 44000)),
    )
    .await;
    assert_ne!(
        invite_other_ip.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        invite_other_ip.text
    );

    // Live TCP server using `into_make_service_with_connect_info` (same wiring as main.rs)
    // records the real socket peer IP on session and audit rows.
    let server = LiveServer::spawn_with_connect_info(&app).await;
    let raw = raw_login(server.addr, "p9-peer-live@example.test").await;
    assert!(raw.starts_with("HTTP/1.1 200"), "login response: {raw}");
    assert_eq!(
        latest_session_ip(&app.pool, live_account).await.as_deref(),
        Some("127.0.0.1")
    );
    let live_audit_ip: Option<String> = sqlx::query_scalar(
        "SELECT ip_address FROM audit_events \
         WHERE action = 'auth.login.succeeded' AND actor_account_id = $1 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(live_account)
    .fetch_optional(&app.pool)
    .await
    .expect("live audit query")
    .flatten();
    assert_eq!(live_audit_ip.as_deref(), Some("127.0.0.1"));
    drop(server);
    drop(app);
    db.cleanup().await.expect("cleanup");
}

async fn insert_task_artifact(pool: &PgPool, project: Uuid, task: Uuid, uploaded_by: Uuid) -> Uuid {
    let artifact_id = Uuid::now_v7();
    let hex = "a".repeat(64);
    let sha256 = format!("sha256:{hex}");
    let storage_key = format!("sha256/aa/aa/{hex}");
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, task_id, uploaded_by, filename, mime, size_bytes, \
         sha256, storage_key, kind) VALUES ($1, $2, $3, $4, 'evidence.txt', 'text/plain', 12, \
         $5, $6, 'evidence')",
    )
    .bind(artifact_id)
    .bind(project)
    .bind(task)
    .bind(uploaded_by)
    .bind(&sha256)
    .bind(&storage_key)
    .execute(pool)
    .await
    .expect("insert artifact");
    artifact_id
}

async fn insert_run(pool: &PgPool, task: Uuid, status: &str) -> Uuid {
    let run_id = Uuid::now_v7();
    sqlx::query("INSERT INTO runs (id, task_id, attempt_number, status) VALUES ($1, $2, 1, $3)")
        .bind(run_id)
        .bind(task)
        .bind(status)
        .execute(pool)
        .await
        .expect("insert run");
    run_id
}

#[tokio::test]
async fn task_delete_soft_deletes_reconciles_goal_and_hides_from_reads() {
    let Some(db) =
        migrated_test_db_or_skip("task_delete_soft_deletes_reconciles_goal_and_hides_from_reads")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db, 1024 * 1024);
    let creator = seed_account(&app.pool, "p9-task-manager@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p9-task-viewer@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "p9-task-outsider@example.test", "member").await;
    let _global_admin = seed_account(&app.pool, "p9-task-admin@example.test", "admin").await;
    let manager_session = login(&app, "p9-task-manager@example.test").await;
    let viewer_session = login(&app, "p9-task-viewer@example.test").await;
    let outsider_session = login(&app, "p9-task-outsider@example.test").await;
    let admin_session = login(&app, "p9-task-admin@example.test").await;

    let created = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        manager_session.mutation_headers(),
        Some(&json!({"name": "P9 Task Delete"})),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let project = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    add_membership(&app.pool, project, viewer, "viewer", creator).await;

    let goal = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Goal with children"}),
    )
    .await;
    let child_done = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Done child", "parent_id": goal}),
    )
    .await;
    let child_open = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Open child to delete", "parent_id": goal}),
    )
    .await;
    sqlx::query("UPDATE tasks SET status = 'done', revision = 2 WHERE id = $1")
        .bind(child_done)
        .execute(&app.pool)
        .await
        .expect("mark child done");

    let run_id = insert_run(&app.pool, child_open, "succeeded").await;
    let artifact_id = insert_task_artifact(&app.pool, project, child_open, creator).await;

    // Authorization: viewer is forbidden, outsider is hidden (404).
    let denied_viewer = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{child_open}"),
        viewer_session.mutation_headers(),
        None,
    )
    .await;
    denied_viewer.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let denied_outsider = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{child_open}"),
        outsider_session.mutation_headers(),
        None,
    )
    .await;
    denied_outsider.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Active work refusals: running task and queued command task.
    let running_task = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Running task"}),
    )
    .await;
    sqlx::query("UPDATE tasks SET status = 'running', revision = 2 WHERE id = $1")
        .bind(running_task)
        .execute(&app.pool)
        .await
        .expect("mark running");
    let running_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{running_task}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    running_delete.assert_error(StatusCode::CONFLICT, "conflict");

    let queued_task = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Queued task"}),
    )
    .await;
    let queued = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{queued_task}/queue"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    let queued_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{queued_task}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    queued_delete.assert_error(StatusCode::CONFLICT, "conflict");

    // Parent with children cannot be deleted.
    let goal_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{goal}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    goal_delete.assert_error(StatusCode::CONFLICT, "conflict");

    // Successful soft delete of the inactive child task.
    let deleted = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{child_open}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_eq!(deleted.body["deleted"], true);
    assert_eq!(deleted.body["task_id"], child_open.to_string());

    // Row is soft-deleted, not removed.
    let stored_deleted_at: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM tasks WHERE id = $1")
            .bind(child_open)
            .fetch_one(&app.pool)
            .await
            .expect("soft deleted row");
    assert!(stored_deleted_at.is_some());

    // Emitted project event + audit row.
    let event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.deleted' AND task_id = $1",
    )
    .bind(child_open)
    .fetch_one(&app.pool)
    .await
    .expect("delete event");
    assert_eq!(event_count, 1);
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'task.deleted' AND target_id = $1",
    )
    .bind(child_open)
    .fetch_one(&app.pool)
    .await
    .expect("delete audit");
    assert_eq!(audit_count, 1);

    // Artifact metadata was soft-deleted with actor attribution.
    let artifact_deleted: (Option<time::OffsetDateTime>, Option<Uuid>) =
        sqlx::query_as("SELECT deleted_at, deleted_by FROM artifacts WHERE id = $1")
            .bind(artifact_id)
            .fetch_one(&app.pool)
            .await
            .expect("artifact row");
    assert!(artifact_deleted.0.is_some());
    assert_eq!(artifact_deleted.1, Some(creator));

    // Deletion must never count as evidence for the original scope.
    let goal_read = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{goal}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(goal_read.status, StatusCode::OK, "{}", goal_read.text);
    assert_eq!(goal_read.body["status"], "blocked");
    assert_eq!(
        goal_read.body["needs_attention_reason"],
        "goal_scope_incomplete"
    );
    let reconcile_event: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'task.status_changed' AND task_id = $1 \
         AND payload->>'reason' = 'child_deleted' AND payload->>'to_status' = 'blocked'",
    )
    .bind(goal)
    .fetch_one(&app.pool)
    .await
    .expect("reconcile event");
    assert_eq!(reconcile_event, 1);
    let single = create_task(
        &app,
        &manager_session,
        project,
        json!({"title":"Required work"}),
    )
    .await;
    let only = create_task(
        &app,
        &manager_session,
        project,
        json!({"title":"Only child","parent_id":single}),
    )
    .await;
    let removed = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{only}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(removed.status, 200, "{}", removed.text);
    let incomplete:(String,String,Vec<Uuid>)=sqlx::query_as(
        "SELECT t.status,t.needs_attention_reason,a.children FROM tasks t JOIN goal_acceptance_plans a ON a.task_id=t.id WHERE t.id=$1")
        .bind(single).fetch_one(&app.pool).await.unwrap();
    assert_eq!(
        incomplete,
        (
            "blocked".to_string(),
            "goal_scope_incomplete".to_string(),
            vec![only]
        )
    );

    // Hidden from task get, list, board, children and run reads.
    let get_deleted = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{child_open}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    get_deleted.assert_error(StatusCode::NOT_FOUND, "not_found");
    let patch_deleted = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/tasks/{child_open}"),
        manager_session.mutation_headers(),
        Some(&json!({"title": "Resurrect"})),
    )
    .await;
    patch_deleted.assert_error(StatusCode::NOT_FOUND, "not_found");
    let delete_again = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{child_open}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    delete_again.assert_error(StatusCode::NOT_FOUND, "not_found");

    let list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/tasks"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert!(
        list.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != child_open.to_string()),
        "deleted task listed: {}",
        list.text
    );

    let board = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(board.status, StatusCode::OK, "{}", board.text);
    assert!(
        board.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != child_open.to_string()),
        "deleted task on board: {}",
        board.text
    );

    let children = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{goal}/children"),
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(children.status, StatusCode::OK, "{}", children.text);
    let child_ids: Vec<&str> = children.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert_eq!(child_ids, vec![child_done.to_string().as_str()]);
    assert!(!children.text.contains(&child_open.to_string()));

    let run_read = send(
        &app,
        Method::GET,
        &format!("/api/v1/runs/{run_id}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    run_read.assert_error(StatusCode::NOT_FOUND, "not_found");
    let runs = send(
        &app,
        Method::GET,
        &format!("/api/v1/tasks/{child_open}/runs"),
        manager_session.read_headers(),
        None,
    )
    .await;
    runs.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Global admin (not a project member) can delete tasks too.
    let admin_task = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Admin deletes this"}),
    )
    .await;
    let admin_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tasks/{admin_task}"),
        admin_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(admin_delete.status, StatusCode::OK, "{}", admin_delete.text);
    assert_eq!(admin_delete.body["deleted"], true);

    drop(app);
    db.cleanup().await.expect("cleanup");
}

async fn create_project_via(app: &TestApp, session: &Session, name: &str) -> Uuid {
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": name})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Uuid::parse_str(response.body["id"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn project_restore_and_soft_delete_lifecycle() {
    let Some(db) = migrated_test_db_or_skip("project_restore_and_soft_delete_lifecycle").await
    else {
        return;
    };
    let app = TestApp::new(&db, 4096);
    let manager = seed_account(&app.pool, "p9-proj-manager@example.test", "member").await;
    let member = seed_account(&app.pool, "p9-proj-member@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p9-proj-viewer@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "p9-proj-outsider@example.test", "member").await;
    let _admin = seed_account(&app.pool, "p9-proj-admin@example.test", "admin").await;
    let manager_session = login(&app, "p9-proj-manager@example.test").await;
    let member_session = login(&app, "p9-proj-member@example.test").await;
    let viewer_session = login(&app, "p9-proj-viewer@example.test").await;
    let outsider_session = login(&app, "p9-proj-outsider@example.test").await;
    let admin_session = login(&app, "p9-proj-admin@example.test").await;

    let project = create_project_via(&app, &manager_session, "P9 Lifecycle").await;
    add_membership(&app.pool, project, member, "member", manager).await;
    add_membership(&app.pool, project, viewer, "viewer", manager).await;

    // Archive still behaves as before.
    let archived = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/archive"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(archived.status, StatusCode::OK, "{}", archived.text);
    assert_eq!(archived.body["status"], "archived");
    assert!(archived.body["archived_at"].is_string());

    // Restore requires manager/admin role; hidden for outsiders.
    let viewer_restore = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        viewer_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    viewer_restore.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let member_restore = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        member_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    member_restore.assert_error(StatusCode::FORBIDDEN, "forbidden");
    let outsider_restore = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        outsider_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    outsider_restore.assert_error(StatusCode::NOT_FOUND, "not_found");

    let restored = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert_eq!(restored.body["status"], "active");
    assert!(restored.body.get("archived_at").is_none_or(Value::is_null));
    let stored: (
        String,
        Option<time::OffsetDateTime>,
        Option<time::OffsetDateTime>,
    ) = sqlx::query_as("SELECT status, archived_at, deleted_at FROM projects WHERE id = $1")
        .bind(project)
        .fetch_one(&app.pool)
        .await
        .expect("project row");
    assert_eq!(stored.0, "active");
    assert!(stored.1.is_none());
    assert!(stored.2.is_none());

    // Restoring an active project is a conflict.
    let restore_active = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    restore_active.assert_error(StatusCode::CONFLICT, "conflict");

    // Delete authorization: viewer/member forbidden, outsider hidden.
    for session in [&viewer_session, &member_session] {
        let forbidden = send(
            &app,
            Method::DELETE,
            &format!("/api/v1/projects/{project}"),
            session.mutation_headers(),
            None,
        )
        .await;
        forbidden.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let outsider_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}"),
        outsider_session.mutation_headers(),
        None,
    )
    .await;
    outsider_delete.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Active work blocks deletion until cancelled.
    let task = create_task(
        &app,
        &manager_session,
        project,
        json!({"title": "Active task blocks project delete"}),
    )
    .await;
    let queued = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/queue"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(queued.status, StatusCode::OK, "{}", queued.text);
    let blocked_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    blocked_delete.assert_error(StatusCode::CONFLICT, "conflict");
    let cancelled = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/cancel"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(cancelled.status, StatusCode::OK, "{}", cancelled.text);

    let deleted = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_eq!(deleted.body["deleted"], true);
    assert_eq!(deleted.body["project_id"], project.to_string());
    let deleted_at: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT deleted_at FROM projects WHERE id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("deleted project row");
    assert!(deleted_at.is_some());

    // Audited restore/delete actions.
    let restored_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'project.restored' AND target_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("restore audit");
    assert_eq!(restored_audit, 1);
    let deleted_audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'project.deleted' AND target_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("delete audit");
    assert_eq!(deleted_audit, 1);

    // Hidden from get/list/board/memberships/events/restore/delete.
    for session in [&manager_session, &admin_session] {
        let get = send(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{project}"),
            session.read_headers(),
            None,
        )
        .await;
        get.assert_error(StatusCode::NOT_FOUND, "not_found");
    }
    let active_list = send(
        &app,
        Method::GET,
        "/api/v1/projects?status=active",
        admin_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active_list.status, StatusCode::OK, "{}", active_list.text);
    assert!(
        active_list.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != project.to_string())
    );
    let archived_list = send(
        &app,
        Method::GET,
        "/api/v1/projects?status=archived",
        admin_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_list.status,
        StatusCode::OK,
        "{}",
        archived_list.text
    );
    assert!(
        archived_list.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != project.to_string())
    );
    let board = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/board"),
        manager_session.read_headers(),
        None,
    )
    .await;
    board.assert_error(StatusCode::NOT_FOUND, "not_found");
    let memberships = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/memberships"),
        manager_session.read_headers(),
        None,
    )
    .await;
    memberships.assert_error(StatusCode::NOT_FOUND, "not_found");
    let events = send(
        &app,
        Method::GET,
        &format!("/api/v1/events?project_id={project}"),
        manager_session.read_headers(),
        None,
    )
    .await;
    events.assert_error(StatusCode::NOT_FOUND, "not_found");
    let restore_deleted = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/restore"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    restore_deleted.assert_error(StatusCode::NOT_FOUND, "not_found");
    let delete_again = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project}"),
        manager_session.mutation_headers(),
        None,
    )
    .await;
    delete_again.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Archived projects can be deleted by a global admin too.
    let project2 = create_project_via(&app, &manager_session, "P9 Archived Delete").await;
    let archive2 = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project2}/archive"),
        manager_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(archive2.status, StatusCode::OK, "{}", archive2.text);
    let admin_delete = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project2}"),
        admin_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(admin_delete.status, StatusCode::OK, "{}", admin_delete.text);
    let stored2: (
        String,
        Option<time::OffsetDateTime>,
        Option<time::OffsetDateTime>,
    ) = sqlx::query_as("SELECT status, archived_at, deleted_at FROM projects WHERE id = $1")
        .bind(project2)
        .fetch_one(&app.pool)
        .await
        .expect("archived deleted row");
    assert_eq!(stored2.0, "archived");
    assert!(stored2.1.is_some());
    assert!(stored2.2.is_some());

    drop(app);
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn lifecycle_migration_reapplies_idempotently_and_adds_soft_delete_columns() {
    let Some(db) = migrated_test_db_or_skip(
        "lifecycle_migration_reapplies_idempotently_and_adds_soft_delete_columns",
    )
    .await
    else {
        return;
    };
    sqlx::raw_sql(include_str!("../migrations/0019_lifecycle.sql"))
        .execute(db.pool())
        .await
        .expect("reapply 0019_lifecycle.sql");
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT table_name::text, column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND column_name = 'deleted_at' \
           AND table_name IN ('projects', 'tasks') ORDER BY table_name",
    )
    .fetch_all(db.pool())
    .await
    .expect("lifecycle columns");
    assert_eq!(
        columns,
        vec![
            ("projects".to_owned(), "deleted_at".to_owned()),
            ("tasks".to_owned(), "deleted_at".to_owned()),
        ]
    );
    db.cleanup().await.expect("cleanup");
}
