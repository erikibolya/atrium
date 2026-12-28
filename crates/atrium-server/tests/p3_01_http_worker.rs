//! P3-01 layer 4/5 HTTP/API and worker integration tests: loop endpoints drive supervisor state
//! with auth/CSRF/scope/archived checks, audit/events/SSE reflection; worker heartbeat receives
//! deployment drain/run `desired_state`, claims are blocked during deploy drain while an active
//! command completes, and worker capacity changes alter fair-share allocation without sleeps.

#![allow(clippy::too_many_lines, clippy::similar_names)]

mod p2_07_support;
mod p3_04_support;
mod p3_09_support;
mod support;

use std::fmt::Write as _;
use std::time::Duration;

use atrium_contracts::domain::ReviewVerdict as WireVerdict;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandKind, HeartbeatRequest, HeartbeatResponse, RegisterRequest,
    RegisterResponse, RunTaskResult, VerifyEvidence, WORKER_PROTOCOL_VERSION, WorkerCapabilities,
    WorkerCapacity, WorkerDesiredState, WorkerLoad, WorkerRuntimeStatus,
};
use atrium_server::queue::{
    ClaimContext, CommandCompletionStatus, CommandKind as QueueCommandKind, CompleteCommandRequest,
    QueueService,
};
use atrium_server::supervisor::{SupervisorService, WakeReason};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::Row;
use time::OffsetDateTime;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt as _, BufReader};
use tokio::net::TcpStream;
use uuid::Uuid;

use p2_07_support::{
    TestApp as ApiApp, add_membership, bearer_headers, create_pat, login, seed_account,
    seed_project, send_json as send_api_json, short_sse_config,
};
use p3_04_support::{
    TestApp as WorkerApp, create_agent_token, seed_account as seed_worker_account,
    seed_project as seed_worker_project, send_json as send_worker_json,
};
use support::db::migrated_test_db_or_skip;

const ALL_WORKER_SCOPES: &[&str] = &[
    "worker:register",
    "worker:heartbeat",
    "worker:claim",
    "worker:lease",
    "worker:events",
    "worker:result",
];

struct LiveServer {
    addr: std::net::SocketAddr,
    handle: tokio::task::JoinHandle<()>,
}

impl LiveServer {
    async fn spawn(app: &ApiApp) -> Self {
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
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

struct SseReader {
    reader: BufReader<TcpStream>,
    buffer: String,
    closed: bool,
}

impl SseReader {
    async fn connect(
        server: &LiveServer,
        path: &str,
        headers: &[(&str, String)],
    ) -> (u16, String, Self) {
        let mut stream = TcpStream::connect(server.addr).await.expect("connect");
        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUser-Agent: AtriumP301Test/1.0\r\n\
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
}

#[tokio::test]
async fn loop_endpoints_drive_supervisor_state_auth_csrf_archived_audit_and_sse() {
    let Some(db) = migrated_test_db_or_skip(
        "loop_endpoints_drive_supervisor_state_auth_csrf_archived_audit_and_sse",
    )
    .await
    else {
        return;
    };
    let app = ApiApp::with_sse(&db, 4096, short_sse_config());
    let owner = seed_account(&app.pool, "p301-loop-owner@example.test", "owner").await;
    let member = seed_account(&app.pool, "p301-loop-member@example.test", "member").await;
    let manager = seed_account(&app.pool, "p301-loop-manager@example.test", "member").await;
    let viewer = seed_account(&app.pool, "p301-loop-viewer@example.test", "member").await;
    let tester = seed_account(&app.pool, "p301-loop-tester@example.test", "member").await;
    let _outsider = seed_account(&app.pool, "p301-loop-outsider@example.test", "member").await;
    let project = seed_project(&app.pool, "p301-loop-http", owner).await;
    let other_project = seed_project(&app.pool, "p301-loop-other", owner).await;
    add_membership(&app.pool, project, member, "member", owner).await;
    add_membership(&app.pool, project, manager, "manager", owner).await;
    add_membership(&app.pool, project, viewer, "viewer", owner).await;
    add_membership(&app.pool, project, tester, "tester", owner).await;
    let owner_session = login(&app, "p301-loop-owner@example.test").await;
    let member_session = login(&app, "p301-loop-member@example.test").await;
    let viewer_session = login(&app, "p301-loop-viewer@example.test").await;
    let tester_session = login(&app, "p301-loop-tester@example.test").await;
    let outsider_session = login(&app, "p301-loop-outsider@example.test").await;

    // Seed a Ready task for loop counts.
    let task = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, 'Loop task', 'ready')",
    )
    .bind(task)
    .bind(project)
    .execute(&app.pool)
    .await
    .expect("task");

    // Unauthenticated access returns the typed envelope.
    let unauth = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        axum::http::HeaderMap::new(),
        Some(&json!({})),
    )
    .await;
    unauth.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    // Cookie CSRF enforcement.
    let missing_csrf = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        member_session.read_headers(),
        Some(&json!({})),
    )
    .await;
    missing_csrf.assert_error(StatusCode::FORBIDDEN, "csrf_failed");

    // Role matrix: viewer/tester/member cannot manage the loop; outsider gets 404.
    for session in [&viewer_session, &tester_session, &member_session] {
        let denied = send_api_json(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project}/loop/pause"),
            session.mutation_headers(),
            Some(&json!({})),
        )
        .await;
        denied.assert_error(StatusCode::FORBIDDEN, "forbidden");
    }
    let outsider = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        outsider_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    outsider.assert_error(StatusCode::NOT_FOUND, "not_found");

    // PAT scope / read-only / project allowlist.
    let pat_read_only = create_pat(
        &app.pool,
        member,
        &[project],
        &["project:read", "project:write"],
        true,
        "p301-loop-ro",
    )
    .await;
    let ro_denied = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        bearer_headers(&pat_read_only),
        Some(&json!({})),
    )
    .await;
    ro_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_read_only_scope = create_pat(
        &app.pool,
        member,
        &[project],
        &["project:read"],
        false,
        "p301-loop-read",
    )
    .await;
    let scope_denied = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        bearer_headers(&pat_read_only_scope),
        Some(&json!({})),
    )
    .await;
    scope_denied.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");
    let pat_other = create_pat(
        &app.pool,
        owner,
        &[other_project],
        &["project:read", "project:write"],
        false,
        "p301-loop-other",
    )
    .await;
    let other_denied = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        bearer_headers(&pat_other),
        Some(&json!({})),
    )
    .await;
    other_denied.assert_error(StatusCode::NOT_FOUND, "not_found");

    // Owner pause works, persists and audits/emits loop.updated.
    let pause = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(pause.status, StatusCode::OK, "{}", pause.text);
    assert_eq!(pause.body["state"], "paused");
    assert_eq!(pause.body["counts"]["ready"], 1);
    let paused_revision = pause.body["revision"].as_u64().expect("revision");
    let loop_row =
        sqlx::query("SELECT state, revision, updated_by FROM project_loops WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("loop row");
    assert_eq!(loop_row.get::<String, _>("state"), "paused");
    assert_eq!(
        loop_row.get::<i64, _>("revision"),
        i64::try_from(paused_revision).expect("rev")
    );
    assert_eq!(loop_row.get::<Option<Uuid>, _>("updated_by"), Some(owner));
    let loop_event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'loop.updated' \
         AND payload->>'state' = 'paused'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("loop events");
    assert_eq!(loop_event_count, 1);
    let loop_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'loop.updated'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("loop audits");
    assert!(loop_audit_count >= 1);

    // PAT with project:write resumes; resume restarts scheduling state.
    let pat_write = create_pat(
        &app.pool,
        manager,
        &[project],
        &["project:read", "project:write"],
        false,
        "p301-loop-write",
    )
    .await;
    let resume = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/resume"),
        bearer_headers(&pat_write),
        Some(&json!({})),
    )
    .await;
    assert_eq!(resume.status, StatusCode::OK, "{}", resume.text);
    assert_eq!(resume.body["state"], "active");

    // Stale revision conflict preserves ETag/revision semantics.
    let stale = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/drain"),
        owner_session.mutation_headers(),
        Some(&json!({"expected_revision": paused_revision})),
    )
    .await;
    stale.assert_error(StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(
        stale.body["error"]["details"]["revision"],
        resume.body["revision"]
    );

    // Drain with no active leases drives supervisor drain completion once.
    let drain = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/drain"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    assert_eq!(drain.status, StatusCode::OK, "{}", drain.text);
    assert_eq!(drain.body["state"], "draining");
    let drain_snapshot = sqlx::query(
        "SELECT draining_since, drained_at FROM supervisor_project_drains WHERE project_id = $1",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("drain row");
    assert!(
        drain_snapshot
            .get::<Option<OffsetDateTime>, _>("drained_at")
            .is_some()
    );
    let drained_event_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE project_id = $1 AND type = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("drained events");
    assert_eq!(drained_event_count, 1);
    let drained_audit_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE project_id = $1 AND action = 'supervisor.project_drained'",
    )
    .bind(project)
    .fetch_one(&app.pool)
    .await
    .expect("drained audits");
    assert_eq!(drained_audit_count, 1);

    // Loop snapshot reflects persisted state and viewer/PAT read access.
    let loop_get = send_api_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/loop"),
        bearer_headers(&pat_read_only_scope),
        None,
    )
    .await;
    assert_eq!(loop_get.status, StatusCode::OK, "{}", loop_get.text);
    assert_eq!(loop_get.body["state"], "draining");
    assert_eq!(loop_get.body["project_id"], project.to_string());

    // SSE project stream reflects loop.updated and supervisor.project_drained events.
    let events_pat = create_pat(
        &app.pool,
        viewer,
        &[project],
        &["events:read"],
        false,
        "p301-loop-events",
    )
    .await;
    let server = LiveServer::spawn(&app).await;
    let (status, headers, mut stream) = SseReader::connect(
        &server,
        &format!("/api/v1/events?project_id={project}&last_event_id=0"),
        &[("Authorization", format!("Bearer {events_pat}"))],
    )
    .await;
    assert_eq!(status, 200, "headers: {headers}");
    assert!(
        stream
            .wait_for_text("event: loop.updated", Duration::from_secs(2))
            .await
    );
    assert!(
        stream
            .wait_for_text("event: supervisor.project_drained", Duration::from_secs(2))
            .await
    );
    assert!(stream.buffer.contains("\"state\":\"draining\""));

    // Archived projects reject loop mutations with 409 but remain readable.
    sqlx::query("UPDATE projects SET status = 'archived', archived_at = now() WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("archive");
    let archived_pause = send_api_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/loop/pause"),
        owner_session.mutation_headers(),
        Some(&json!({})),
    )
    .await;
    archived_pause.assert_error(StatusCode::CONFLICT, "conflict");
    let archived_read = send_api_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/loop"),
        viewer_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(
        archived_read.status,
        StatusCode::OK,
        "{}",
        archived_read.text
    );

    // Wake broker records loop changes (coalesced generation advances).
    let before = atrium_server::supervisor::supervisor_wake_generation();
    atrium_server::supervisor::wake(WakeReason::LoopChanged);
    assert!(atrium_server::supervisor::supervisor_wake_generation() > before);

    let _ = tester_session;
    let _ = (owner, member, manager, viewer, tester, task);
    db.cleanup().await.expect("cleanup");
}

fn worker_capabilities() -> WorkerCapabilities {
    WorkerCapabilities {
        disk: None,
        opencode_live: None,
        hardware: None,
        labels: Vec::new(),
        command_kinds: CommandKind::P2_KINDS.to_vec(),
        sandboxes: vec![atrium_contracts::worker::SandboxMode::Process],
        toolchains: vec![atrium_contracts::worker::ToolchainInfo {
            name: "git".to_owned(),
            version: "2.43.0".to_owned(),
            path_class: atrium_contracts::worker::ToolchainPathClass::System,
        }],
        renderers: Vec::new(),
        opencode: atrium_contracts::worker::OpencodeCapability {
            version: "0.15.2".to_owned(),
            models: None,
        },
        git: None,
        shell: Some("sh".to_owned()),
    }
}

fn register_body(worker_key: &str, slots: u32) -> Value {
    serde_json::to_value(RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(worker_key.to_owned()),
        name: format!("p301-{worker_key}"),
        version: "0.1.0".to_owned(),
        build_commit: "abc1234".to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: worker_capabilities(),
        capacity: WorkerCapacity {
            slots,
            recommended_slots: None,
            build_capacity_slots: None,
            labels: vec!["wsl".to_owned()],
        },
    })
    .expect("register body")
}

fn worker_headers(token: &str) -> axum::http::HeaderMap {
    let mut headers = bearer_headers(token);
    headers.insert("x-atrium-protocol", "1".parse().expect("protocol"));
    headers
}

async fn register_worker_http(
    app: &WorkerApp,
    token: &str,
    key: &str,
    slots: u32,
) -> (Uuid, RegisterResponse) {
    let response = send_worker_json(
        app,
        Method::POST,
        "/api/v1/worker/register",
        worker_headers(token),
        Some(&register_body(key, slots)),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: RegisterResponse =
        serde_json::from_value(response.body).expect("register response");
    (parsed.worker_id.as_uuid(), parsed)
}

async fn heartbeat_http(
    app: &WorkerApp,
    token: &str,
    worker_id: Uuid,
    status: WorkerRuntimeStatus,
) -> HeartbeatResponse {
    let body = serde_json::to_value(HeartbeatRequest {
        disk: None,
        opencode_live: None,
        worker_id: atrium_contracts::ids::WorkerId::from_uuid(worker_id),
        status,
        active_leases: Vec::new(),
        load: WorkerLoad {
            used_slots: 0,
            capacity_slots: 2,
            recommended_capacity_slots: None,
            build_capacity_slots: None,
        },
        version: "0.1.0".to_owned(),
        build_commit: "abc1234".to_owned(),
        capabilities_digest: "sha256:fixture".to_owned(),
        capabilities: None,
    })
    .expect("heartbeat");
    let response = send_worker_json(
        app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        worker_headers(token),
        Some(&body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    serde_json::from_value(response.body).expect("heartbeat response")
}

async fn claim_http(app: &WorkerApp, token: &str, worker_id: Uuid) -> Option<ClaimResponse> {
    let body = serde_json::to_value(ClaimRequest {
        worker_id: atrium_contracts::ids::WorkerId::from_uuid(worker_id),
        available_slots: 1,
        supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
        wait_ms: 0,
    })
    .expect("claim");
    let response = send_worker_json(
        app,
        Method::POST,
        "/api/v1/worker/claim",
        worker_headers(token),
        Some(&body),
    )
    .await;
    if response.status == StatusCode::NO_CONTENT {
        return None;
    }
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Some(serde_json::from_value(response.body).expect("claim response"))
}

#[tokio::test]
async fn scheduled_worker_update_interrupts_dispatch_and_waits_for_existing_commands() {
    let Some(db) = migrated_test_db_or_skip("p301_worker_update").await else {
        return;
    };
    let app = WorkerApp::new(&db);
    let pool = &app.pool;
    let owner = seed_worker_account(pool, "p301-upgrade@example.test", "owner").await;
    let project = seed_worker_project(pool, "p301-upgrade", owner).await;
    sqlx::query("UPDATE projects SET verify_command='verify.sh' WHERE id=$1")
        .bind(project)
        .execute(pool)
        .await
        .unwrap();
    let scopes = [ALL_WORKER_SCOPES, &["worker:update"]].concat();
    let token = create_agent_token(pool, owner, &[project], &scopes).await;
    let key = "p301-worker-upgrade";
    let (worker, _) = register_worker_http(&app, &token, key, 2).await;
    let supervisor = SupervisorService::new(pool.clone());
    for i in 1..=2 {
        sqlx::query("INSERT INTO tasks (id,project_id,title,status) VALUES ($1,$2,$3,'ready')")
            .bind(Uuid::now_v7())
            .bind(project)
            .bind(format!("Work {i}"))
            .execute(pool)
            .await
            .unwrap();
        supervisor.tick(OffsetDateTime::now_utc()).await.unwrap();
    }
    let leased = claim_http(&app, &token, worker).await.unwrap().command;
    let count = async || {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM worker_commands WHERE status='queued' AND attempt=0",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(count().await, 1);
    let service = atrium_server::updates::UpdateJobService::new(pool.clone());
    let scheduled = service
        .schedule(
            &[worker],
            &p3_09_support::fixture_signed_update("upd-command-1"),
            atrium_server::queue::QueueActor::User(owner),
            Some(owner),
            OffsetDateTime::now_utc(),
        )
        .await
        .unwrap();
    let id = &scheduled[0].0.job_id;
    let update = async || {
        send_worker_json(
            &app,
            Method::POST,
            "/api/v1/worker/update-jobs/claim",
            worker_headers(&token),
            Some(&json!({"worker_id":worker})),
        )
        .await
    };
    let heartbeat = heartbeat_http(&app, &token, worker, WorkerRuntimeStatus::Busy).await;
    let other = claim_http(&app, &token, worker).await;
    let pending = update().await;
    let maintenance = supervisor
        .deploy_drain_status(OffsetDateTime::now_utc())
        .await
        .unwrap();
    assert_eq!(maintenance.active_workers, 0);
    assert_eq!(maintenance.active_leases, 1);
    assert_eq!(
        (heartbeat.desired_state, other.is_none(), pending.status),
        (WorkerDesiredState::Update, true, StatusCode::NO_CONTENT)
    );
    assert_eq!(heartbeat.cancel_requested.len(), 0);
    assert_eq!(count().await, 1);
    let (reregistered, registration) = register_worker_http(&app, &token, key, 2).await;
    assert_eq!(reregistered, worker);
    assert_eq!(registration.desired_state, WorkerDesiredState::Update);
    // An expired command may still be awaiting recovery. It no longer authorizes work.
    sqlx::query("UPDATE worker_commands SET lease_expires_at=now() WHERE id=$1")
        .bind(leased.command_id.as_uuid())
        .execute(pool)
        .await
        .unwrap();
    let dispatch = update().await;
    assert_eq!(dispatch.status, StatusCode::OK, "{}", dispatch.text);
    assert_eq!(dispatch.body["job"]["job_id"], *id);
    assert_eq!(dispatch.body["job"]["attempt"], 1);
    let failed = send_worker_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/update-jobs/{id}/state"),
        worker_headers(&token),
        Some(&json!({"worker_id":worker,"status":"failed",
            "error_code":"update_failed","error_message":"Fixture rejection"})),
    )
    .await;
    assert_eq!(failed.status, StatusCode::OK, "{}", failed.text);
    let resumed = heartbeat_http(&app, &token, worker, WorkerRuntimeStatus::Idle).await;
    assert_eq!(resumed.desired_state, WorkerDesiredState::Run);
    // The first claim also recovers the expired command. Both the original
    // waiting task and the refunded task should now have a fresh lease.
    let first = claim_http(&app, &token, worker).await.unwrap().command;
    let second = claim_http(&app, &token, worker).await.unwrap().command;
    assert_ne!(first.task_id, second.task_id);
    assert!([first.task_id, second.task_id].contains(&leased.task_id));
    assert_ne!(first.command_id, leased.command_id);
    assert_ne!(second.command_id, leased.command_id);
    let attempts: (i32, i32) =
        sqlx::query_as("SELECT attempts_used, infra_attempts FROM tasks WHERE id=$1")
            .bind(leased.task_id.unwrap().as_uuid())
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(attempts, (1, 1));
    assert_eq!(count().await, 0);
}

#[tokio::test]
async fn worker_desired_state_drain_and_claim_block_with_active_command_completion() {
    let Some(db) = migrated_test_db_or_skip(
        "worker_desired_state_drain_and_claim_block_with_active_command_completion",
    )
    .await
    else {
        return;
    };
    let app = WorkerApp::new(&db);
    let owner = seed_worker_account(&app.pool, "p301-worker-owner@example.test", "owner").await;
    let project = seed_worker_project(&app.pool, "p301-worker-project", owner).await;
    sqlx::query("UPDATE projects SET verify_command = 'verify.sh' WHERE id = $1")
        .bind(project)
        .execute(&app.pool)
        .await
        .expect("verify command");
    let token = create_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES).await;
    let (worker_id, registered) = register_worker_http(&app, &token, "p301-worker-deploy", 2).await;
    assert_eq!(registered.desired_state, WorkerDesiredState::Run);

    let now = OffsetDateTime::now_utc();
    let task1 = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, created_at, updated_at) \
         VALUES ($1, $2, 'Deploy task 1', 'ready', $3, $3)",
    )
    .bind(task1)
    .bind(project)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("task1");
    let service = SupervisorService::new(app.pool.clone());
    let ticked = service.tick(now).await.expect("tick");
    assert!(ticked.published);
    assert_eq!(ticked.plan.expect("plan").scheduled_count(), 1);

    let claimed = claim_http(&app, &token, worker_id)
        .await
        .expect("worker claim");
    assert_eq!(claimed.command.task_id.expect("task id").as_uuid(), task1);
    let heartbeat_active = heartbeat_http(&app, &token, worker_id, WorkerRuntimeStatus::Busy).await;
    assert_eq!(heartbeat_active.desired_state, WorkerDesiredState::Run);

    let drain = service
        .start_deploy_drain(
            now + time::Duration::seconds(1),
            Some(60_000),
            None,
            Some(owner),
        )
        .await
        .expect("start deploy drain");
    assert!(drain.active);
    assert_eq!(drain.active_leases, 1);
    let task2 = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, status, created_at, updated_at) \
         VALUES ($1, $2, 'Deploy task 2', 'ready', $3, $3)",
    )
    .bind(task2)
    .bind(project)
    .bind(now + time::Duration::seconds(2))
    .execute(&app.pool)
    .await
    .expect("task2");
    let heartbeat_drain = heartbeat_http(&app, &token, worker_id, WorkerRuntimeStatus::Busy).await;
    assert_eq!(
        heartbeat_drain.desired_state,
        WorkerDesiredState::Drain,
        "worker heartbeat receives drain desired_state during deploy drain"
    );
    assert!(
        claim_http(&app, &token, worker_id).await.is_none(),
        "deploy drain blocks new claims server-side"
    );
    let drain_tick = service
        .tick(now + time::Duration::seconds(2))
        .await
        .expect("drain tick");
    let drain_plan = drain_tick.plan.expect("drain plan");
    assert!(drain_plan.entries.iter().all(|entry| {
        entry.decision == atrium_server::supervisor::PlanDecision::DeployDraining
    }));
    let task2_commands: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE task_id = $1 AND kind = 'run_task'",
    )
    .bind(task2)
    .fetch_one(&app.pool)
    .await
    .expect("task2 commands");
    assert_eq!(task2_commands, 0);

    // Active command completes while drain is active; drain reports completion.
    let queue = QueueService::new(app.pool.clone());
    let complete_at = now + time::Duration::seconds(3);
    let task_id = claimed.command.task_id.expect("task id").as_uuid();
    let result = RunTaskResult {
        branch_name: Some(format!("atrium/task-{task_id}")),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: Vec::new(),
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: None,
        verify: Some(VerifyEvidence {
            command: "verify.sh".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 10,
            output: "tests passed".to_owned(),
            output_truncated: false,
        }),
        agent: None,
        reviewer: Some(atrium_contracts::worker::ReviewerOutcome {
            verdict: Some(WireVerdict::Approve),
            findings: Vec::new(),
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_p301".to_owned()),
            model: None,
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed task".to_owned()),
        audit_report: None,
        artifacts: Vec::new(),
        orchestrator_plan: None,
    };
    queue
        .complete_command(
            &CompleteCommandRequest {
                command_id: claimed.command.command_id.as_uuid(),
                worker_id,
                lease_id: claimed.command.lease_id.as_uuid(),
                lease_token: claimed.command.lease_token.clone(),
                idempotency_key: Some(claimed.command.idempotency_key.clone()),
                status: CommandCompletionStatus::Succeeded,
                result: Some(serde_json::to_value(result).expect("result")),
                error: None,
                usage: None,
                artifacts: Vec::new(),
                started_at: Some(complete_at),
                finished_at: Some(complete_at),
                now: complete_at,
            },
            app.state.worker_completion_hook(),
        )
        .await
        .expect("complete active command");
    let drained = service
        .evaluate_deploy_drain(complete_at + time::Duration::seconds(1))
        .await
        .expect("evaluate drain");
    assert!(drained.drained);
    assert_eq!(drained.active_leases, 0);

    let resumed = service
        .resume_deploy_drain(complete_at + time::Duration::seconds(2), Some(owner))
        .await
        .expect("resume");
    assert!(!resumed.active);
    let heartbeat_run = heartbeat_http(&app, &token, worker_id, WorkerRuntimeStatus::Idle).await;
    assert_eq!(heartbeat_run.desired_state, WorkerDesiredState::Run);
    let resumed_tick = service
        .tick(complete_at + time::Duration::seconds(2))
        .await
        .expect("resumed tick");
    let resumed_plan = resumed_tick.plan.expect("plan");
    assert!(
        resumed_plan
            .entries
            .iter()
            .any(|entry| entry.task_id == task2
                && entry.decision == atrium_server::supervisor::PlanDecision::Scheduled)
    );
    let claimed2 = claim_http(&app, &token, worker_id)
        .await
        .expect("claim after resume");
    assert_eq!(claimed2.command.task_id.expect("task id").as_uuid(), task2);

    let _ = owner;
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_capacity_changes_alter_fair_share_plan_capacity() {
    let Some(db) =
        migrated_test_db_or_skip("worker_capacity_changes_alter_fair_share_plan_capacity").await
    else {
        return;
    };
    let app = WorkerApp::new(&db);
    let owner = seed_worker_account(&app.pool, "p301-cap-owner@example.test", "owner").await;
    let project_a = seed_worker_project(&app.pool, "p301-cap-a", owner).await;
    let project_b = seed_worker_project(&app.pool, "p301-cap-b", owner).await;
    let token_a = create_agent_token(&app.pool, owner, &[project_a], ALL_WORKER_SCOPES).await;
    let token_b = create_agent_token(&app.pool, owner, &[project_b], ALL_WORKER_SCOPES).await;
    let (_worker_a, _) = register_worker_http(&app, &token_a, "p301-cap-wa", 1).await;
    let now = OffsetDateTime::now_utc();
    for (project, title) in [
        (project_a, "CA1"),
        (project_a, "CA2"),
        (project_b, "CB1"),
        (project_b, "CB2"),
    ] {
        sqlx::query(
            "INSERT INTO tasks (id, project_id, title, status, created_at, updated_at) \
             VALUES ($1, $2, $3, 'ready', $4, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(project)
        .bind(title)
        .bind(now)
        .execute(&app.pool)
        .await
        .expect("task");
    }
    let service = SupervisorService::new(app.pool.clone());
    let first = service.tick(now).await.expect("tick");
    let first_plan = first.plan.expect("plan");
    assert_eq!(first_plan.capacity, 1);
    assert_eq!(first_plan.scheduled_count(), 1);

    // Add a second worker with two slots; capacity changes to 3 and fair-share schedules more.
    let (_worker_b, registered_b) = register_worker_http(&app, &token_b, "p301-cap-wb", 2).await;
    assert_eq!(registered_b.desired_state, WorkerDesiredState::Run);
    let second = service
        .tick(now + time::Duration::seconds(1))
        .await
        .expect("tick capacity up");
    let second_plan = second.plan.expect("plan capacity 3");
    assert!(second.published);
    assert_eq!(second_plan.capacity, 3);
    let scheduled_total = second_plan.scheduled_count();
    assert_eq!(scheduled_total, 3, "pool width 1+2 schedules three lanes");
    let a_scheduled = second_plan
        .entries
        .iter()
        .filter(|entry| {
            entry.project_id == project_a
                && entry.decision == atrium_server::supervisor::PlanDecision::Scheduled
        })
        .count();
    let b_scheduled = second_plan
        .entries
        .iter()
        .filter(|entry| {
            entry.project_id == project_b
                && entry.decision == atrium_server::supervisor::PlanDecision::Scheduled
        })
        .count();
    assert_eq!((a_scheduled, b_scheduled), (2, 1));

    // Mark the second worker draining via heartbeat: its capacity is removed from the pool.
    let worker_b_id = registered_b.worker_id.as_uuid();
    let hb = heartbeat_http(&app, &token_b, worker_b_id, WorkerRuntimeStatus::Draining).await;
    assert_eq!(hb.desired_state, WorkerDesiredState::Drain);
    let third = service
        .tick(now + time::Duration::seconds(2))
        .await
        .expect("tick capacity down");
    let third_plan = third.plan.expect("plan capacity 1");
    assert_eq!(third_plan.capacity, 1);
    // Existing in-flight lanes are held; no new claims beyond worker pool width.
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands WHERE status IN ('queued','claimed','running')",
    )
    .fetch_one(&app.pool)
    .await
    .expect("active");
    assert_eq!(active, 3);
    // QueueService claim with worker A still respects its own capacity and project allowlist.
    let queue = QueueService::new(app.pool.clone());
    let claimed = queue
        .claim_next(&ClaimContext {
            worker_id: Uuid::now_v7(),
            allowed_project_ids: vec![project_a],
            supported_kinds: vec![QueueCommandKind::RunTask],
            available_slots: 1,
            now: now + time::Duration::seconds(3),
        })
        .await;
    assert!(claimed.is_err(), "unknown worker cannot claim");

    let _ = owner;
    db.cleanup().await.expect("cleanup");
}
