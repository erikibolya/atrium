//! P2-02 worker protocol v1 server integration tests (real PostgreSQL + HTTP router):
//! registration idempotency/binding, heartbeat/stale-build/cancellation signals, claim allowlist/
//! capacity/loop/payload rendering, lease ownership, idempotent event batches and result
//! submission with the completion-hook seam.
#![allow(clippy::too_many_lines, clippy::similar_names)]

mod support;
#[path = "support/worker_claim.rs"]
mod worker_claim;

#[path = "support/lease_delivery.rs"]
mod lease_delivery;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use atrium_contracts::Validate;
use atrium_contracts::common::TokenUsage;
use atrium_contracts::domain::{
    FailureReason, ProtocolFailureClass, ReviewFinding, ReviewFindingSeverity, ReviewVerdict,
};
use atrium_contracts::ids::{LeaseId, WorkerId};
use atrium_contracts::scopes::Scope;
use atrium_contracts::worker::{
    ClaimRequest, CommandEnvelope, CommandKind, CommandPayload, CommandResultPayload,
    CommandResultRequest, CommandResultResponse, CommandResultStatus, CommitSummary,
    HeartbeatRequest, HeartbeatResponse, LeaseExtendRequest, LeaseExtendResponse, MergeRunResult,
    RegisterRequest, RegisterResponse, RunTaskResult, VerifyEvidence, WORKER_PROTOCOL_VERSION,
    WorkerCapabilities, WorkerCapacity, WorkerDesiredState, WorkerEventBatchRequest, WorkerLoad,
    WorkerRunEvent, WorkerRunEventType, WorkerRuntimeStatus,
};
use atrium_server::AppState;
use atrium_server::auth::{AuthConfig, PasswordHasher, SystemClock};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, EXPECTED_COMMIT_ENV, ServerConfig};
use atrium_server::queue::{
    CommandCompletionHook, CompletionContext, CompletionHookFuture, CreateTaskInput,
    EnqueueMergeRunRequest, InsertReviewDecisionInput, NoopCompletionHook, QueueActor,
    QueueService, QueueTaskRequest, ReviewDecisionSource, ReviewDecisionVerdict,
    SetProjectLoopStateRequest,
};
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Row as _};
use time::{Duration as TimeDuration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use support::db::{TestDatabase, empty_test_db_or_skip, migrated_test_db_or_skip};

const ALL_WORKER_SCOPES: &[&str] = &[
    "worker:register",
    "worker:heartbeat",
    "worker:claim",
    "worker:lease",
    "worker:events",
    "worker:result",
];

struct TestApp {
    router: Router,
    pool: PgPool,
}

impl TestApp {
    fn new(db: &TestDatabase, expected_commit: Option<&str>) -> Self {
        Self::with_hook(db, expected_commit, Arc::new(NoopCompletionHook))
    }

    fn with_hook(
        db: &TestDatabase,
        expected_commit: Option<&str>,
        hook: Arc<dyn CommandCompletionHook>,
    ) -> Self {
        Self::with_clock(db, expected_commit, hook, Arc::new(SystemClock))
    }

    fn with_clock(
        db: &TestDatabase,
        expected_commit: Option<&str>,
        hook: Arc<dyn CommandCompletionHook>,
        clock: Arc<dyn atrium_server::auth::Clock>,
    ) -> Self {
        Self::configured(db, expected_commit, hook, clock, None)
    }

    fn configured(
        db: &TestDatabase,
        expected_commit: Option<&str>,
        hook: Arc<dyn CommandCompletionHook>,
        clock: Arc<dyn atrium_server::auth::Clock>,
        offline_ms: Option<u64>,
    ) -> Self {
        let pool = db.pool().clone();
        let expected = expected_commit.map(str::to_owned);
        let config = ServerConfig::from_lookup(|name| {
            if name == DATABASE_URL_ENV {
                Some(db.url().to_owned())
            } else if name == EXPECTED_COMMIT_ENV {
                expected.clone()
            } else if name == atrium_server::config::WORKER_OFFLINE_AFTER_MS_ENV {
                offline_ms.map(|n| n.to_string())
            } else {
                None
            }
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let state = AppState::with_auth(pool.clone(), config, auth_config, clock)
            .with_worker_completion_hook(hook);
        let router = build_router(state);
        Self { router, pool }
    }
}

struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    text: String,
}

impl TestResponse {
    fn assert_error(&self, status: StatusCode, code: &str) {
        assert_eq!(self.status, status, "body: {}", self.text);
        assert_eq!(self.body["error"]["code"], code, "body: {}", self.text);
        let message = self.body["error"]["message"]
            .as_str()
            .expect("error message");
        assert_ne!(message, "");
        let request_id = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id");
        assert_eq!(self.body["error"]["request_id"], request_id);
        assert_eq!(
            self.headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/json")
        );
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

async fn send_raw(
    app: &TestApp,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: Option<Vec<u8>>,
) -> TestResponse {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in &headers {
        builder = builder.header(name, value);
    }
    let request = builder
        .body(Body::from(body.unwrap_or_default()))
        .expect("request");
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
        .expect("body")
        .to_vec();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    TestResponse {
        status,
        headers,
        body,
        text,
    }
}

fn auth_headers(token: &str, protocol: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {token}")).expect("auth header"),
    );
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static("AtriumP202Test/1.0"),
    );
    if let Some(protocol) = protocol {
        headers.insert(
            HeaderName::from_static("x-atrium-protocol"),
            HeaderValue::from_str(protocol).expect("protocol header"),
        );
    }
    headers
}

async fn send_json(
    app: &TestApp,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: Option<&Value>,
) -> TestResponse {
    let mut headers = headers;
    let bytes = body.map(|value| serde_json::to_vec(value).expect("encode body"));
    if bytes.is_some() {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    send_raw(app, method, uri, headers, bytes).await
}

async fn seed_account(pool: &PgPool, email: &str, global_role: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, global_role, status) \
         VALUES ($1, $2, $3, $4, 'active')",
    )
    .bind(id)
    .bind(email)
    .bind(format!("User {email}"))
    .bind(global_role)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

async fn seed_project(pool: &PgPool, slug: &str, created_by: Uuid) -> Uuid {
    seed_project_with(
        pool,
        slug,
        created_by,
        "dev",
        "verify.sh",
        "human_approval",
        json!({}),
    )
    .await
}

async fn seed_project_with(
    pool: &PgPool,
    slug: &str,
    created_by: Uuid,
    default_branch: &str,
    verify_command: &str,
    review_policy: &str,
    settings: Value,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, repository_url, verify_command, \
         review_policy, settings, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(default_branch)
    .bind(format!("file:///srv/atrium/{slug}.git"))
    .bind(verify_command)
    .bind(review_policy)
    .bind(Json(settings))
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

struct SeededToken {
    id: Uuid,
    token: String,
}

async fn seed_agent_token(
    pool: &PgPool,
    account_id: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    expires_at: Option<OffsetDateTime>,
) -> SeededToken {
    let generated = generate_token(TokenKind::Agent).expect("generate token");
    let id = Uuid::now_v7();
    let record = NewAgentToken {
        id,
        name: "P2-02 Worker Token".to_owned(),
        token_hash: generated.token_hash,
        token_prefix: generated.token_prefix,
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        expires_at,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_by: account_id,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&record)
        .await
        .expect("create agent token");
    SeededToken {
        id,
        token: generated.token,
    }
}

fn capabilities() -> WorkerCapabilities {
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
        git: Some(atrium_contracts::worker::GitCapability {
            version: Some("2.43.0".to_owned()),
        }),
        shell: Some("sh".to_owned()),
    }
}

fn register_body(worker_key: &str, name: &str, build_commit: &str, slots: u32) -> Value {
    serde_json::to_value(RegisterRequest {
        protocol_version: WORKER_PROTOCOL_VERSION,
        worker_id: None,
        worker_key: Some(worker_key.to_owned()),
        name: name.to_owned(),
        version: "0.1.0".to_owned(),
        build_commit: build_commit.to_owned(),
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        capabilities: capabilities(),
        capacity: WorkerCapacity {
            slots,
            recommended_slots: None,
            build_capacity_slots: None,
            labels: vec!["wsl".to_owned()],
        },
    })
    .expect("register body")
}

async fn register_worker(app: &TestApp, token: &str, body: &Value) -> (WorkerId, RegisterResponse) {
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(token, Some("1")),
        Some(body),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: RegisterResponse =
        serde_json::from_value(response.body.clone()).expect("register response");
    (parsed.worker_id, parsed)
}

async fn create_queued_task(
    service: &QueueService,
    project_id: Uuid,
    account_id: Uuid,
    title: &str,
    description: &str,
    priority: i32,
) -> (Uuid, Uuid) {
    create_queued_task_with_role(
        service,
        project_id,
        account_id,
        title,
        description,
        priority,
        "programmer",
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn create_queued_task_with_role(
    service: &QueueService,
    project_id: Uuid,
    account_id: Uuid,
    title: &str,
    description: &str,
    priority: i32,
    role_key: &str,
) -> (Uuid, Uuid) {
    let now = OffsetDateTime::now_utc();
    let task = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id,
            parent_id: None,
            title: title.to_owned(),
            description: Some(description.to_owned()),
            kind: atrium_core::TaskKind::Implementation,
            priority,
            role_key: Some(role_key.to_owned()),
            acceptance_criteria: Some("Verify passes and acceptance criteria hold.".to_owned()),
            retry_guidance: Some("Keep changes focused.".to_owned()),
            actor: QueueActor::User(account_id),
            now,
        })
        .await
        .expect("create task");
    let queued = service
        .queue_task(&QueueTaskRequest {
            task_id: task.id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(account_id),
            now,
        })
        .await
        .expect("queue task");
    (task.id, queued.command.id)
}

#[allow(clippy::too_many_arguments)]
async fn seed_knowledge_document(
    pool: &PgPool,
    project_id: Uuid,
    account_id: Uuid,
    scope: &str,
    role_key: Option<&str>,
    status: &str,
    stable_key: Option<&str>,
    title: &str,
    body: &str,
    archived: bool,
    disabled: bool,
) -> Uuid {
    let id = Uuid::now_v7();
    let content_bytes = i32::try_from(body.len()).expect("content bytes");
    let content_hash = format!("sha256:{}", "a".repeat(64));
    let is_active = status == "active";
    let approved_at = is_active.then(OffsetDateTime::now_utc);
    let approved_by = is_active.then_some(account_id);
    let archived_at = archived.then(OffsetDateTime::now_utc);
    let disabled_at = disabled.then(OffsetDateTime::now_utc);
    sqlx::query(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, role_key, status, origin, title, body, citations, \
            content_bytes, content_hash, caps, version, created_by, approved_by, approved_at, \
            revision, archived_at, disabled_at, created_at, updated_at \
         ) VALUES ( \
            $1, $2, $3, $4, $5, $6, 'proposal', $7, $8, '[]'::jsonb, \
            $9, $10, '{}'::jsonb, 1, $11, $12, $13, \
            1, $14, $15, now(), now() \
         )",
    )
    .bind(id)
    .bind(project_id)
    .bind(stable_key)
    .bind(scope)
    .bind(role_key)
    .bind(status)
    .bind(title)
    .bind(body)
    .bind(content_bytes)
    .bind(content_hash)
    .bind(account_id)
    .bind(approved_by)
    .bind(approved_at)
    .bind(archived_at)
    .bind(disabled_at)
    .execute(pool)
    .await
    .expect("insert knowledge document");
    id
}

fn claim_body(worker_id: WorkerId, slots: u32, kinds: &[CommandKind]) -> Value {
    serde_json::to_value(ClaimRequest {
        worker_id,
        available_slots: slots,
        supported_kinds: kinds.to_vec(),
        wait_ms: 0,
    })
    .expect("claim body")
}

async fn claim_command(
    app: &TestApp,
    token: &str,
    worker_id: WorkerId,
    kinds: &[CommandKind],
) -> Option<CommandEnvelope> {
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        auth_headers(token, Some("1")),
        Some(&claim_body(worker_id, 1, kinds)),
    )
    .await;
    if response.status == StatusCode::NO_CONTENT {
        return None;
    }
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    Some(
        serde_json::from_value::<atrium_contracts::worker::ClaimResponse>(response.body)
            .expect("claim response")
            .command,
    )
}

#[tokio::test]
async fn worker_build_fields_are_redacted_before_registration_and_heartbeat_are_saved() {
    let Some(db) = migrated_test_db_or_skip("p202_worker_safe_identity").await else {
        return;
    };
    let app = TestApp::new(&db, Some("abc1234def"));
    let account = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "registration", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let marker = "synthetic-p202-marker";
    let mut body = register_body(
        "safe-identity",
        &format!("token={marker}"),
        &format!("password={marker}"),
        1,
    );
    body["version"] = json!(format!("Bearer {marker}"));
    body["capabilities"]["opencode"]["version"] = json!(format!("password={marker}"));
    let (worker, receipt) = register_worker(&app, &token.token, &body).await;
    assert!(receipt.stale_build);
    let persisted = async || {
        sqlx::query_scalar::<_, bool>(
            "SELECT w.stale_build AND b.stale_build AND NOT b.design_render_allowed
            AND to_jsonb(w)::text NOT LIKE $2 AND to_jsonb(b)::text NOT LIKE $2
            AND NOT EXISTS(SELECT FROM events WHERE worker_id=$1 AND payload::text LIKE $2)
            AND NOT EXISTS(SELECT FROM audit_events WHERE target_id=$1 AND metadata::text LIKE $2)
         FROM workers w JOIN worker_build_status b ON b.worker_id=w.id WHERE w.id=$1",
        )
        .bind(worker.as_uuid())
        .bind(format!("%{marker}%"))
        .fetch_one(&app.pool)
        .await
        .unwrap()
    };
    assert!(persisted().await);
    let heartbeat = json!({"worker_id":worker,"status":"busy","load":{"used_slots":0,"capacity_slots":1},
        "version":format!("password={marker}"),"build_commit":format!("Bearer {marker}"),
        "capabilities_digest":"sha256:fixture","capabilities":body["capabilities"]});
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        auth_headers(&token.token, Some("1")),
        Some(&heartbeat),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["stale_build"], true);
    assert!(persisted().await);
    let (again, _) = register_worker(&app, &token.token, &body).await;
    assert_eq!(worker, again);
    assert!(persisted().await);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn register_is_idempotent_persists_fields_binds_token_and_checks_protocol() {
    let Some(db) = migrated_test_db_or_skip("p202_register_idempotent").await else {
        return;
    };
    let app = TestApp::new(&db, Some("abc1234def"));
    let account = seed_account(&app.pool, "owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "register-project", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;

    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token.token, Some("1")),
        Some(&register_body(
            "wk_p202_register",
            "wsl-worker-1",
            "abc1234def",
            2,
        )),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: RegisterResponse =
        serde_json::from_value(response.body.clone()).expect("register response");
    assert_eq!(parsed.protocol_version, 1);
    assert!(parsed.heartbeat_interval_ms > 0);
    assert!(parsed.lease_ttl_ms > 0);
    assert!(parsed.claim_wait_max_ms > 0);
    assert_eq!(parsed.desired_state, WorkerDesiredState::Run);
    assert!(!parsed.stale_build);
    let worker_id = parsed.worker_id;
    assert!(!response.text.contains(&token.token));

    let row = sqlx::query(
        "SELECT name, version, build_commit, opencode_version, platform, arch, protocol_version, \
         capabilities, toolchains, capacity_slots, status, last_heartbeat_at, stale_build \
         FROM workers WHERE id = $1",
    )
    .bind(worker_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("worker row");
    assert_eq!(row.get::<String, _>("name"), "wsl-worker-1");
    assert_eq!(row.get::<String, _>("version"), "0.1.0");
    assert_eq!(row.get::<String, _>("build_commit"), "abc1234def");
    assert_eq!(row.get::<String, _>("opencode_version"), "0.15.2");
    assert_eq!(row.get::<String, _>("platform"), "linux");
    assert_eq!(row.get::<String, _>("arch"), "x86_64");
    assert_eq!(row.get::<i32, _>("protocol_version"), 1);
    assert_eq!(row.get::<i32, _>("capacity_slots"), 2);
    assert_eq!(row.get::<String, _>("status"), "idle");
    assert!(
        row.get::<Option<OffsetDateTime>, _>("last_heartbeat_at")
            .is_some()
    );
    assert!(!row.get::<bool, _>("stale_build"));
    let capabilities: Json<Value> = row.get("capabilities");
    assert_eq!(
        capabilities.0["command_kinds"],
        json!(["run_task", "merge_run"])
    );
    let toolchains: Json<Value> = row.get("toolchains");
    assert_eq!(toolchains.0.as_array().expect("toolchains").len(), 1);

    let bound_worker: Option<Uuid> =
        sqlx::query_scalar("SELECT worker_id FROM agent_tokens WHERE id = $1")
            .bind(token.id)
            .fetch_one(&app.pool)
            .await
            .expect("token binding");
    assert_eq!(bound_worker, Some(worker_id.as_uuid()));
    let events = QueueService::new(app.pool.clone())
        .fetch_events(&atrium_server::queue::EventQuery {
            worker_id: Some(worker_id.as_uuid()),
            ..Default::default()
        })
        .await
        .expect("events");
    assert!(
        events
            .iter()
            .any(|event| event.event_type == "worker.registered")
    );
    assert!(
        events
            .iter()
            .all(|event| !event.payload.to_string().contains(&token.token))
    );
    let audits: Vec<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE action = 'worker.registered'",
    )
    .fetch_all(&app.pool)
    .await
    .expect("audit rows");
    assert!(!audits.is_empty(), "expected worker.registered audit rows");
    assert!(audits.iter().all(|row| !row.contains(&token.token)));

    // Re-registration with the same token+worker_key is idempotent and returns the same worker id.
    let mut second = register_body("wk_p202_register", "wsl-worker-renamed", "abc1234def", 3);
    second["worker_id"] = json!(worker_id.to_string());
    let (second_id, _) = register_worker(&app, &token.token, &second).await;
    assert_eq!(second_id, worker_id);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM workers WHERE worker_key = $1")
        .bind("wk_p202_register")
        .fetch_one(&app.pool)
        .await
        .expect("worker count");
    assert_eq!(count, 1);
    let renamed: String = sqlx::query_scalar("SELECT name FROM workers WHERE id = $1")
        .bind(worker_id.as_uuid())
        .fetch_one(&app.pool)
        .await
        .expect("renamed");
    assert_eq!(renamed, "wsl-worker-renamed");

    // Protocol mismatch in header or body is a typed 426.
    let mut wrong_body = register_body("wk_p202_other", "bad-proto", "abc1234def", 1);
    wrong_body["protocol_version"] = json!(2);
    let wrong_body_response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token.token, Some("1")),
        Some(&wrong_body),
    )
    .await;
    wrong_body_response.assert_error(StatusCode::UPGRADE_REQUIRED, "protocol_unsupported");
    let wrong_header_response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token.token, Some("9")),
        Some(&register_body(
            "wk_p202_other",
            "bad-proto",
            "abc1234def",
            1,
        )),
    )
    .await;
    wrong_header_response.assert_error(StatusCode::UPGRADE_REQUIRED, "protocol_unsupported");

    // A different token cannot claim the same worker_key.
    let token_b = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let conflict = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token_b.token, Some("1")),
        Some(&register_body(
            "wk_p202_register",
            "other-worker",
            "abc1234def",
            1,
        )),
    )
    .await;
    conflict.assert_error(StatusCode::CONFLICT, "conflict");

    // Validation error is a 422 envelope.
    let invalid = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token_b.token, Some("1")),
        Some(&register_body(
            "wk_p202_invalid",
            "invalid",
            "abc1234def",
            0,
        )),
    )
    .await;
    invalid.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        invalid.body["error"]["details"]["issues"][0]["path"],
        "/capacity/slots"
    );

    // Route restrictions: PAT/session denied on worker routes, agent token denied elsewhere,
    // missing/wrong scopes denied, revoked/expired tokens rejected with 401 invalid_token.
    let pat = atrium_server::tokens::generate_token(TokenKind::Pat).expect("pat");
    let _ = pat;
    let unauthenticated = send_raw(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        HeaderMap::from_iter([(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )]),
        Some(serde_json::to_vec(&register_body("wk_x", "x", "abc", 1)).unwrap()),
    )
    .await;
    unauthenticated.assert_error(StatusCode::UNAUTHORIZED, "auth_required");

    let non_worker = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        auth_headers(&token.token, Some("1")),
        None,
    )
    .await;
    non_worker.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let wrong_scope_token =
        seed_agent_token(&app.pool, account, &[project], &["worker:register"], None).await;
    let wrong_scope = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        auth_headers(&wrong_scope_token.token, Some("1")),
        Some(&json!({})),
    )
    .await;
    wrong_scope.assert_error(StatusCode::FORBIDDEN, "insufficient_scope");

    let expired_token = seed_agent_token(
        &app.pool,
        account,
        &[project],
        ALL_WORKER_SCOPES,
        Some(OffsetDateTime::now_utc() - TimeDuration::hours(1)),
    )
    .await;
    let expired = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&expired_token.token, Some("1")),
        Some(&register_body("wk_expired", "expired", "abc", 1)),
    )
    .await;
    expired.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");

    sqlx::query("UPDATE agent_tokens SET revoked_at = now() WHERE id = $1")
        .bind(token_b.id)
        .execute(&app.pool)
        .await
        .expect("revoke token");
    let revoked = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token_b.token, Some("1")),
        Some(&register_body("wk_revoked", "revoked", "abc", 1)),
    )
    .await;
    revoked.assert_error(StatusCode::UNAUTHORIZED, "invalid_token");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn heartbeat_updates_fields_stale_build_events_cancel_and_revocation_signals() {
    let Some(db) = migrated_test_db_or_skip("p202_heartbeat").await else {
        return;
    };
    let app = TestApp::new(&db, Some("abc123def"));
    let account = seed_account(&app.pool, "hb@example.test", "owner").await;
    let project = seed_project(&app.pool, "hb-project", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker_id, registered) = register_worker(
        &app,
        &token.token,
        &register_body("wk_hb", "hb-worker", "oldsha000", 2),
    )
    .await;
    assert!(registered.stale_build);
    let stale_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'worker.stale_build' AND worker_id = $1",
    )
    .bind(worker_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("stale events");
    assert_eq!(stale_rows, 1);

    let heartbeat = HeartbeatRequest {
        disk: None,
        opencode_live: Some(atrium_contracts::worker::WorkerOpenCodeLive {
            online: true,
            version: Some("v2.5.1".to_owned()),
            message: "Managed runtime active.".to_owned(),
            sessions: Vec::new(),
            probed_at: atrium_contracts::time::Timestamp::from_unix_millis(1_750_000_000_000)
                .unwrap(),
        }),
        worker_id,
        status: WorkerRuntimeStatus::Busy,
        active_leases: Vec::new(),
        load: WorkerLoad {
            used_slots: 0,
            capacity_slots: 2,
            recommended_capacity_slots: None,
            build_capacity_slots: None,
        },
        version: "0.2.0".to_owned(),
        build_commit: "abc123def".to_owned(),
        capabilities_digest: "sha256:fixture".to_owned(),
        capabilities: None,
    };
    let heartbeat_value = serde_json::to_value(&heartbeat).expect("heartbeat");
    let response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        auth_headers(&token.token, Some("1")),
        Some(&heartbeat_value),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    let parsed: HeartbeatResponse =
        serde_json::from_value(response.body.clone()).expect("heartbeat response");
    assert!(!parsed.stale_build);
    assert!(!parsed.revoked);
    assert_eq!(parsed.desired_state, WorkerDesiredState::Run);
    assert!(parsed.heartbeat_interval_ms > 0);
    assert!(parsed.claim_wait_max_ms > 0);
    assert!(parsed.lease_ttl_ms > 0);
    let row = sqlx::query(
        "SELECT status, version, build_commit, last_heartbeat_at, stale_build, \
         capabilities #>> '{opencode_live,online}' AS live FROM workers WHERE id = $1",
    )
    .bind(worker_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("worker row");
    assert_eq!(row.get::<String, _>("status"), "busy");
    assert_eq!(row.get::<String, _>("live"), "true");
    assert_eq!(row.get::<String, _>("version"), "0.2.0");
    assert_eq!(row.get::<String, _>("build_commit"), "abc123def");
    assert!(
        row.get::<Option<OffsetDateTime>, _>("last_heartbeat_at")
            .is_some()
    );
    assert!(!row.get::<bool, _>("stale_build"));
    let status_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'worker.status_changed' AND worker_id = $1",
    )
    .bind(worker_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("status events");
    assert_eq!(status_events, 1);

    // Transition to stale emits worker.stale_build once.
    let stale_heartbeat = HeartbeatRequest {
        disk: None,
        opencode_live: None,
        worker_id,
        status: WorkerRuntimeStatus::Idle,
        active_leases: Vec::new(),
        load: WorkerLoad {
            used_slots: 0,
            capacity_slots: 2,
            recommended_capacity_slots: None,
            build_capacity_slots: None,
        },
        version: "0.2.0".to_owned(),
        build_commit: "oldsha000".to_owned(),
        capabilities_digest: "sha256:fixture".to_owned(),
        capabilities: None,
    };
    let stale_value = serde_json::to_value(&stale_heartbeat).expect("stale heartbeat");
    let stale_response = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        auth_headers(&token.token, Some("1")),
        Some(&stale_value),
    )
    .await;
    assert_eq!(
        stale_response.status,
        StatusCode::OK,
        "{}",
        stale_response.text
    );
    let parsed: HeartbeatResponse =
        serde_json::from_value(stale_response.body.clone()).expect("stale response");
    assert!(parsed.stale_build);
    let has_probe: bool =
        sqlx::query_scalar("SELECT capabilities ? 'opencode_live' FROM workers WHERE id = $1")
            .bind(worker_id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert!(
        !has_probe,
        "retired runtime must not appear in the idle worker snapshot"
    );
    let stale_events: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE type = 'worker.stale_build' AND worker_id = $1",
    )
    .bind(worker_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("stale events");
    assert_eq!(stale_events, 2);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_events WHERE action = 'worker.stale_build' AND target_id = $1",
    )
    .bind(worker_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("stale audits");
    assert!(audits >= 2);

    // Claim a command, cancel it server-side and observe cancel_requested in heartbeat.
    let service = QueueService::new(app.pool.clone());
    let (task_id, _) =
        create_queued_task(&service, project, account, "heartbeat task", "desc", 0).await;
    let _ = task_id;
    let command = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("claimed command");
    let cancel_heartbeat = HeartbeatRequest {
        disk: None,
        opencode_live: None,
        worker_id,
        status: WorkerRuntimeStatus::Busy,
        active_leases: vec![atrium_contracts::worker::ActiveLease {
            command_id: command.command_id,
            lease_id: command.lease_id,
            progress: 0.5,
            started_at: command.issued_at,
        }],
        load: WorkerLoad {
            used_slots: 1,
            capacity_slots: 2,
            recommended_capacity_slots: None,
            build_capacity_slots: None,
        },
        version: "0.2.0".to_owned(),
        build_commit: "abc123def".to_owned(),
        capabilities_digest: "sha256:fixture".to_owned(),
        capabilities: None,
    };
    let report_lease = || async {
        let cancel_response = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/heartbeat",
            auth_headers(&token.token, Some("1")),
            Some(&serde_json::to_value(&cancel_heartbeat).expect("cancel heartbeat")),
        )
        .await;
        assert_eq!(
            cancel_response.status,
            StatusCode::OK,
            "{}",
            cancel_response.text
        );
        let parsed: HeartbeatResponse =
            serde_json::from_value(cancel_response.body.clone()).expect("cancel response");
        parsed.cancel_requested
    };
    assert_eq!(report_lease().await, vec![]);
    // A live worker must stop a stale command even before the next sweep.
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() + interval '90 minutes', \
                 updated_at = now() - interval '3 minutes' WHERE id = $1",
    )
    .bind(command.command_id.as_uuid())
    .execute(&app.pool)
    .await
    .unwrap();
    assert_eq!(report_lease().await, vec![command.command_id]);
    sqlx::query("UPDATE worker_commands SET lease_expires_at = lease_expires_at, updated_at = now() WHERE id = $1")
        .bind(command.command_id.as_uuid())
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(report_lease().await, vec![]);
    service
        .cancel_command(&atrium_server::queue::CancelCommandRequest {
            command_id: command.command_id.as_uuid(),
            reason: Some("test cancel".to_owned()),
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("cancel command");
    assert_eq!(report_lease().await, vec![command.command_id]);

    // Revoked worker registration yields revoked=true heartbeat and forbidden claim.
    sqlx::query("UPDATE workers SET revoked_at = now() WHERE id = $1")
        .bind(worker_id.as_uuid())
        .execute(&app.pool)
        .await
        .expect("revoke worker");
    let revoked_heartbeat = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&stale_heartbeat).expect("heartbeat")),
    )
    .await;
    assert_eq!(
        revoked_heartbeat.status,
        StatusCode::OK,
        "{}",
        revoked_heartbeat.text
    );
    let parsed: HeartbeatResponse =
        serde_json::from_value(revoked_heartbeat.body.clone()).expect("revoked heartbeat");
    assert!(parsed.revoked);
    assert_eq!(parsed.desired_state, WorkerDesiredState::Drain);
    let revoked_claim = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        auth_headers(&token.token, Some("1")),
        Some(&claim_body(worker_id, 1, &[CommandKind::RunTask])),
    )
    .await;
    revoked_claim.assert_error(StatusCode::FORBIDDEN, "forbidden");

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn worker_reregistration_must_not_hold_the_secret_while_waiting_for_revocation() {
    let Some(db) = migrated_test_db_or_skip("worker_reregistration").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let owner = seed_account(&app.pool, "reregister@example.test", "owner").await;
    let project = seed_project(&app.pool, "reregister", owner).await;
    let token = seed_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker, _) = register_worker(
        &app,
        &token.token,
        &register_body("deliver", "worker", "abc", 1),
    )
    .await;
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM workers WHERE id=$1 FOR UPDATE")
        .bind(worker.as_uuid())
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let body = register_body("deliver", "replacement", "def", 5);
    let pending = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/register",
        auth_headers(&token.token, Some("1")),
        Some(&body),
    );
    tokio::pin!(pending);
    tokio::select! {
        reply=&mut pending => panic!("worker lock not checked: {}",reply.status),
        ()=support::db::wait_for_lock_wait(&app.pool,"FROM workers",Some(false),"reregistration") => {}
    }
    sqlx::query("SELECT id FROM agent_tokens WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(token.id)
        .fetch_one(editing.as_mut())
        .await
        .expect("registration inverted worker revocation locks");
    let fresh = generate_token(TokenKind::Agent).unwrap();
    TokenRepository::replace_agent_token_secret_in_tx(
        &mut editing,
        token.id,
        &fresh.token_hash,
        &fresh.token_prefix,
        OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    editing.commit().await.unwrap();
    assert_eq!(pending.await.status, StatusCode::UNAUTHORIZED);
    let saved: (String, i32) =
        sqlx::query_as("SELECT name,capacity_slots FROM workers WHERE id=$1")
            .bind(worker.as_uuid())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(saved, ("worker".to_owned(), 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_registration_rejects_a_replaced_or_expired_credential() {
    let Some(db) = migrated_test_db_or_skip("delayed_registration").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, None, Arc::new(NoopCompletionHook), clock.clone());
    let owner = seed_account(&app.pool, "register@example.test", "owner").await;
    let project = seed_project(&app.pool, "register-worker", owner).await;
    for edit in ["expire", "rotate", "scope"] {
        let expires = clock.current() + TimeDuration::seconds(10);
        let token = seed_agent_token(
            &app.pool,
            owner,
            &[project],
            ALL_WORKER_SCOPES,
            Some(expires),
        )
        .await;
        let mut editing = app.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM agent_tokens WHERE id=$1 FOR UPDATE")
            .bind(token.id)
            .fetch_one(editing.as_mut())
            .await
            .unwrap();
        let body = register_body("pending-registration", "registration", "abc", 1);
        let request = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/register",
            auth_headers(&token.token, Some("1")),
            Some(&body),
        );
        tokio::pin!(request);
        tokio::select! {
            done=&mut request => panic!("missing agent authentication write: {}",done.status),
            ()=support::db::wait_for_lock_wait(&app.pool,"UPDATE agent_tokens SET last_used_at",Some(false),"worker authentication") => {}
        }
        match edit {
            "rotate" => {
                let fresh = generate_token(TokenKind::Agent).unwrap();
                TokenRepository::replace_agent_token_secret_in_tx(
                    &mut editing,
                    token.id,
                    &fresh.token_hash,
                    &fresh.token_prefix,
                    clock.current(),
                )
                .await
                .unwrap();
            }
            "expire" => clock.advance(TimeDuration::seconds(10)),
            _ => {
                sqlx::query("UPDATE agent_tokens SET scopes=ARRAY['worker:claim'] WHERE id=$1")
                    .bind(token.id)
                    .execute(editing.as_mut())
                    .await
                    .unwrap();
            }
        }
        editing.commit().await.unwrap();
        let response = request.await;
        assert_eq!(
            response.status,
            if edit == "scope" {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::UNAUTHORIZED
            },
            "worker registered after {edit}"
        );
        let clean: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS(SELECT FROM workers)
            AND NOT EXISTS(SELECT FROM agent_tokens WHERE worker_id IS NOT NULL)
            AND NOT EXISTS(SELECT FROM audit_events WHERE action='worker.registered')",
        )
        .fetch_one(&app.pool)
        .await
        .unwrap();
        assert!(clean, "rejected registration created a worker");
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_heartbeat_cannot_update_capacity_after_token_loss() {
    let Some(db) = migrated_test_db_or_skip("delayed_worker_capacity").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, None, Arc::new(NoopCompletionHook), clock.clone());
    let owner = seed_account(&app.pool, "capacity@example.test", "owner").await;
    let project = seed_project(&app.pool, "capacity-worker", owner).await;
    for edit in ["scope", "expire", "rotate"] {
        let expires = clock.current() + TimeDuration::seconds(30);
        let token = seed_agent_token(
            &app.pool,
            owner,
            &[project],
            ALL_WORKER_SCOPES,
            Some(expires),
        )
        .await;
        let (worker, _) = register_worker(
            &app,
            &token.token,
            &register_body(&format!("delayed-{edit}"), "capacity-worker", "abc", 1),
        )
        .await;
        let mut editing = app.pool.begin().await.unwrap();
        let before: String =
            sqlx::query_scalar("SELECT xmin::text FROM workers WHERE id=$1 FOR NO KEY UPDATE")
                .bind(worker.as_uuid())
                .fetch_one(editing.as_mut())
                .await
                .unwrap();
        let body = json!({"worker_id":worker,"status":"busy","version":"0.2.0",
            "build_commit":"updated","capabilities_digest":"sha256:fixture","active_leases":[],
            "load":{"used_slots":0,"capacity_slots":8}});
        let pending = send_json(
            &app,
            Method::POST,
            "/api/v1/worker/heartbeat",
            auth_headers(&token.token, Some("1")),
            Some(&body),
        );
        tokio::pin!(pending);
        tokio::select! {
            reply=&mut pending => panic!("heartbeat skipped worker lock: {}",reply.status),
            ()=support::db::wait_for_lock_wait(&app.pool,"FROM workers",Some(false),"worker capacity heartbeat") => {}
        }
        match edit {
            "rotate" => {
                let fresh = generate_token(TokenKind::Agent).unwrap();
                TokenRepository::replace_agent_token_secret_in_tx(
                    &mut editing,
                    token.id,
                    &fresh.token_hash,
                    &fresh.token_prefix,
                    clock.current(),
                )
                .await
                .unwrap();
            }
            "expire" => clock.advance(TimeDuration::seconds(30)),
            _ => {
                sqlx::query("UPDATE agent_tokens SET scopes=ARRAY['worker:claim'] WHERE id=$1")
                    .bind(token.id)
                    .execute(editing.as_mut())
                    .await
                    .unwrap();
            }
        }
        editing.commit().await.unwrap();
        let response = pending.await;
        assert_eq!(
            response.status,
            if edit == "scope" {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::UNAUTHORIZED
            },
            "worker heartbeat accepted after {edit}"
        );
        let persisted: (String, i32) =
            sqlx::query_as("SELECT xmin::text,capacity_slots FROM workers WHERE id=$1")
                .bind(worker.as_uuid())
                .fetch_one(&app.pool)
                .await
                .unwrap();
        assert_eq!(persisted, (before, 1));
    }
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_worker_heartbeat_requests_cancellation_when_access_changes() {
    delayed_delivery(worker_claim::Delivery::Heartbeat).await;
}

#[tokio::test]
async fn delayed_worker_renewal_must_not_revive_a_lapsed_reservation() {
    delayed_delivery(worker_claim::Delivery::ExpiringHold).await;
}

#[tokio::test]
async fn delayed_worker_completion_expiring_during_settlement_only_accounts_once() {
    delayed_delivery(worker_claim::Delivery::PaidResult).await;
}

#[tokio::test]
async fn delayed_worker_settlement_requires_the_original_grant_even_after_lease_loss() {
    delayed_delivery(worker_claim::Delivery::PaidGrant).await;
}

#[tokio::test]
async fn delayed_worker_renewal_needs_current_project_and_lease() {
    delayed_delivery(worker_claim::Delivery::Renewal).await;
}

#[tokio::test]
async fn delayed_worker_events_need_current_project_and_lease() {
    delayed_delivery(worker_claim::Delivery::Events).await;
}

#[tokio::test]
async fn delayed_worker_result_needs_current_project_and_lease() {
    delayed_delivery(worker_claim::Delivery::Result).await;
}

#[tokio::test]
async fn delayed_merge_deliveries_need_current_project_and_lease() {
    for delivery in [
        worker_claim::Delivery::Renewal,
        worker_claim::Delivery::Events,
        worker_claim::Delivery::Result,
    ] {
        delayed_delivery_for(delivery, CommandKind::MergeRun).await;
    }
}

async fn delayed_delivery(delivery: worker_claim::Delivery) {
    delayed_delivery_for(delivery, CommandKind::RunTask).await;
}

async fn delayed_delivery_for(delivery: worker_claim::Delivery, kind: CommandKind) {
    let Some(db) = migrated_test_db_or_skip("delayed_task_delivery").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(
        &db,
        None,
        Arc::new(atrium_server::budgets::BudgetSpendCompletionHook::new()),
        clock.clone(),
    );
    let owner = seed_account(&app.pool, "lease@example.test", "owner").await;
    let project = seed_project(&app.pool, "lease-worker", owner).await;
    let token = seed_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker, _) = register_worker(
        &app,
        &token.token,
        &register_body("deliver", "delivery-worker", "abc", 1),
    )
    .await;
    queue_for_worker(&app, worker, project, owner, kind).await;
    let command = claim_command(&app, &token.token, worker, &[kind])
        .await
        .unwrap();
    worker_claim::delayed_delivery(
        &app.pool,
        &clock,
        worker.as_uuid(),
        &json!(command),
        delivery,
        async |path, body| {
            let response = send_json(
                &app,
                Method::POST,
                path,
                auth_headers(&token.token, Some("1")),
                Some(body),
            )
            .await;
            (response.status, response.body)
        },
    )
    .await;
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_task_claim_cannot_revive_a_hold_that_expired_while_waiting() {
    let Some(db) = migrated_test_db_or_skip("delayed_task_hold").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, None, Arc::new(NoopCompletionHook), clock.clone());
    let owner = seed_account(&app.pool, "hold@example.test", "owner").await;
    let project = seed_project(&app.pool, "delayed-hold", owner).await;
    let token = seed_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker, _) = register_worker(
        &app,
        &token.token,
        &register_body("delayed", "claim-worker", "abc", 1),
    )
    .await;
    let queue = QueueService::new(app.pool.clone());
    let (task, command) = create_queued_task(
        &queue,
        project,
        owner,
        "Delayed task",
        "Project-only details",
        0,
    )
    .await;
    clock.set(OffsetDateTime::now_utc());
    let expires = clock.current() + TimeDuration::seconds(5);
    let reservation: Uuid = sqlx::query_scalar(
        "UPDATE budget_reservations SET expires_at=$2 WHERE task_id=$1 RETURNING id",
    )
    .bind(task)
    .bind(expires)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let mut editing = app.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM budget_reservations WHERE id=$1 FOR UPDATE")
        .bind(reservation)
        .fetch_one(editing.as_mut())
        .await
        .unwrap();
    let claim = async || claim_command(&app, &token.token, worker, &[CommandKind::RunTask]).await;
    let pending = claim();
    tokio::pin!(pending);
    tokio::select! {
        _=&mut pending => panic!("worker skipped the reservation lock"),
        ()=support::db::wait_for_lock_wait(&app.pool,"FROM budget_reservations",Some(false),"run hold") => {}
    }
    clock.advance(TimeDuration::seconds(6));
    editing.rollback().await.unwrap();
    assert!(pending.await.is_none(), "worker renewed a lapsed hold");
    assert!(claim().await.is_none());
    let closed: bool = sqlx::query_scalar(
        "SELECT c.attempt=0 AND c.status='cancelled' AND b.status='released'
           AND b.released_reason='expired' AND b.expires_at=$2 AND b.run_id IS NULL
           AND t.status='ready' AND t.attempts_used=0 AND NOT EXISTS(SELECT FROM runs)
          FROM worker_commands c JOIN budget_reservations b ON b.task_id=c.task_id
          JOIN tasks t ON t.id=c.task_id WHERE c.id=$1 AND b.id=$3",
    )
    .bind(command)
    .bind(expires)
    .bind(reservation)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert!(closed);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_prompt_assembly_cannot_publish_an_unfunded_or_unauthorized_claim() {
    let Some(db) = migrated_test_db_or_skip("delayed_prompt_grant").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, None, Arc::new(NoopCompletionHook), clock.clone());
    let pool = &app.pool;
    let owner = seed_account(pool, "assembly@example.test", "owner").await;
    let project = seed_project(pool, "prompt-assembly", owner).await;
    let token = seed_agent_token(pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker, _) = register_worker(
        &app,
        &token.token,
        &register_body("prompt", "prompt-worker", "abc", 1),
    )
    .await;
    let id = queue_for_worker(&app, worker, project, owner, CommandKind::RunTask).await;
    clock.set(OffsetDateTime::now_utc());
    let snapshot = async || {
        sqlx::query_scalar::<_,Value>(
        "SELECT jsonb_build_array(t.status,t.attempts_used,t.infra_attempts,c.status,c.attempt,c.lease_id,
                (SELECT count(*) FROM runs),b.id,b.status,b.run_id,b.expires_at,
                (SELECT count(*) FROM audit_events WHERE action='queue.command_claimed'),
                (SELECT count(*) FROM events WHERE task_id=t.id))
           FROM worker_commands c JOIN tasks t ON t.id=c.task_id JOIN budget_reservations b ON b.task_id=t.id
          WHERE c.id=$1"
    ).bind(id).fetch_one(pool).await.unwrap()
    };
    let before = snapshot().await;
    let claim = || claim_command(&app, &token.token, worker, &[CommandKind::RunTask]);
    for edit in ["remove access", "expire lease"] {
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE knowledge_documents IN ACCESS EXCLUSIVE MODE")
            .execute(writer.as_mut())
            .await
            .unwrap();
        let pending = claim();
        tokio::pin!(pending);
        tokio::select! {
            _=&mut pending => panic!("worker skipped knowledge lookup"),
            ()=support::db::wait_for_lock_wait(pool,"FROM knowledge_documents",Some(false),"assemble prompts") => {}
        }
        if edit == "remove access" {
            sqlx::query("DELETE FROM agent_token_projects WHERE token_id=$1")
                .bind(token.id)
                .execute(writer.as_mut())
                .await
                .unwrap();
        } else {
            clock.advance(TimeDuration::minutes(3));
        }
        writer.commit().await.unwrap();
        assert!(
            pending.await.is_none(),
            "returned a private prompt after {edit}"
        );
        assert_eq!(
            snapshot().await,
            before,
            "persisted a partial claim after {edit}"
        );
        if edit == "remove access" {
            sqlx::query("INSERT INTO agent_token_projects(token_id,project_id) VALUES($1,$2)")
                .bind(token.id)
                .bind(project)
                .execute(pool)
                .await
                .unwrap();
        }
    }
    let restored = claim().await.unwrap();
    assert_eq!(restored.command_id.as_uuid(), id);
    assert_eq!(restored.attempt, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn both_prompt_receipts_are_required_before_sending_a_claim() {
    let Some(db) = migrated_test_db_or_skip("prompt_receipts").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let pool = &app.pool;
    let owner = seed_account(pool, "receipt@example.test", "owner").await;
    let project = seed_project(pool, "prompt-receipts", owner).await;
    let token = seed_agent_token(pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker, _) = register_worker(
        &app,
        &token.token,
        &register_body("receipt", "worker", "abc", 1),
    )
    .await;
    let id = queue_for_worker(&app, worker, project, owner, CommandKind::RunTask).await;
    let claim = async || {
        send_json(
            &app,
            Method::POST,
            "/api/v1/worker/commands/claim",
            auth_headers(&token.token, Some("1")),
            Some(&claim_body(worker, 1, &[CommandKind::RunTask])),
        )
        .await
    };
    for constraint in [
        "ALTER TABLE runs ADD CONSTRAINT unavailable_receipt CHECK (agent_prompt_sha256 IS NULL)",
        "ALTER TABLE runs ADD CONSTRAINT unavailable_receipt CHECK (reviewer_prompt_sha256 IS NULL)",
    ] {
        sqlx::query(constraint).execute(pool).await.unwrap();
        let failed = claim().await;
        assert_eq!(
            failed.status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "claim delivered without both receipts"
        );
        assert!(failed.body.get("command").is_none());
        let untouched: bool = sqlx::query_scalar(
            "SELECT c.status='queued' AND c.attempt=0 AND c.lease_id IS NULL AND c.run_id IS NULL
                    AND t.status='ready' AND t.attempts_used=0 AND t.infra_attempts=0 AND NOT EXISTS(SELECT FROM runs)
                    AND b.status='active' AND b.run_id IS NULL
                    AND NOT EXISTS(SELECT FROM audit_events WHERE action='queue.command_claimed')
             FROM worker_commands c JOIN tasks t ON t.id=c.task_id JOIN budget_reservations b ON b.task_id=t.id
             WHERE c.id=$1"
        ).bind(id).fetch_one(pool).await.unwrap();
        assert!(untouched, "partial assignment survived receipt failure");
        sqlx::query("ALTER TABLE runs DROP CONSTRAINT unavailable_receipt")
            .execute(pool)
            .await
            .unwrap();
    }
    assert_eq!(claim().await.status, StatusCode::OK);
    let published: bool = sqlx::query_scalar(
        "SELECT c.attempt=1 AND c.status='running' AND r.agent_prompt_sha256 IS NOT NULL
            AND r.reviewer_prompt_sha256 IS NOT NULL AND t.attempts_used=1 AND t.infra_attempts=0
         FROM worker_commands c JOIN tasks t ON t.id=c.task_id JOIN runs r ON r.id=c.run_id WHERE c.id=$1"
    ).bind(id).fetch_one(pool).await.unwrap();
    assert!(published);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn claim_and_recovery_use_the_configured_heartbeat_cutoff() {
    let Some(db) = migrated_test_db_or_skip("p202_worker_cutoff").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let pool = db.pool();
    let owner = seed_account(pool, "cutoff@example.test", "owner").await;
    let project = seed_project(pool, "cutoff", owner).await;
    let token = seed_agent_token(pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let worker_body = register_body("cutoff", "cutoff-worker", "abc", 1);
    let configured = |ms| {
        TestApp::configured(
            &db,
            None,
            Arc::new(NoopCompletionHook),
            clock.clone(),
            Some(ms),
        )
    };
    let app = configured(30_000);
    let (worker, _) = register_worker(&app, &token.token, &worker_body).await;
    let command = queue_for_worker(&app, worker, project, owner, CommandKind::RunTask).await;
    let state = async || {
        sqlx::query_as::<_,(String,String,i32,i64)>(
        "SELECT w.status,c.status,c.attempt,(SELECT count(*) FROM audit_events WHERE action='worker.offline')
         FROM workers w,worker_commands c WHERE w.id=$1 AND c.id=$2"
    ).bind(worker.as_uuid()).bind(command).fetch_one(pool).await.unwrap()
    };
    clock.advance(TimeDuration::seconds(30));
    for _ in 0..2 {
        assert!(
            claim_command(&app, &token.token, worker, &[CommandKind::RunTask])
                .await
                .is_none()
        );
        assert_eq!(state().await, ("offline".into(), "queued".into(), 0, 1));
    }

    // A longer configured window must survive the default five-minute sweep.
    let app = configured(600_000);
    assert_eq!(
        register_worker(&app, &token.token, &worker_body).await.0,
        worker
    );
    clock.advance(TimeDuration::seconds(301));
    let claimed = claim_command(&app, &token.token, worker, &[CommandKind::RunTask])
        .await
        .unwrap();
    assert_eq!(claimed.command_id.as_uuid(), command);
    assert_eq!(state().await, ("idle".into(), "running".into(), 1, 1));
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn delayed_task_claim_rechecks_the_current_worker_grant_and_drain() {
    delayed_claim(CommandKind::RunTask).await;
}

#[tokio::test]
async fn delayed_merge_claim_rechecks_the_current_worker_grant_and_drain() {
    delayed_claim(CommandKind::MergeRun).await;
}

async fn delayed_claim(kind: CommandKind) {
    let Some(db) = migrated_test_db_or_skip("delayed_task_grant").await else {
        return;
    };
    let clock = Arc::new(atrium_server::auth::ManualClock::new(
        OffsetDateTime::now_utc(),
    ));
    let app = TestApp::with_clock(&db, None, Arc::new(NoopCompletionHook), clock.clone());
    let owner = seed_account(&app.pool, "claim@example.test", "owner").await;
    let project = seed_project(&app.pool, "delayed-task", owner).await;
    let token = seed_agent_token(&app.pool, owner, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker, _) = register_worker(
        &app,
        &token.token,
        &register_body("delayed", "claim-worker", "abc", 1),
    )
    .await;
    let command = queue_for_worker(&app, worker, project, owner, kind).await;
    worker_claim::check(
        &app.pool,
        &clock,
        project,
        worker.as_uuid(),
        command,
        async || {
            claim_command(&app, &token.token, worker, &[kind])
                .await
                .is_some()
        },
    )
    .await;
    db.cleanup().await.unwrap();
}

async fn queue_for_worker(
    app: &TestApp,
    worker: WorkerId,
    project: Uuid,
    owner: Uuid,
    kind: CommandKind,
) -> Uuid {
    let queue = QueueService::new(app.pool.clone());
    let (task, run_command) = create_queued_task(
        &queue,
        project,
        owner,
        "Delayed task",
        "Project-only details",
        0,
    )
    .await;
    if kind == CommandKind::MergeRun {
        let run_id = Uuid::now_v7();
        // A terminal run or a Ready task rejects the merge before the
        // completion hook reaches the final authorization check.
        sqlx::query("UPDATE tasks SET status='review',attempts_used=1 WHERE id=$1")
            .bind(task)
            .execute(&app.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO runs (id, task_id, attempt_number, worker_id, status, branch_name,
             base_branch, base_commit, head_commit)
             VALUES ($1, $2, 1, $3, 'waiting_for_approval', $4, 'dev', 'base111', 'head222')",
        )
        .bind(run_id)
        .bind(task)
        .bind(worker.as_uuid())
        .bind(format!("atrium/task-{task}"))
        .execute(&app.pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE worker_commands SET status='completed',run_id=$2,finished_at=now() WHERE id=$1",
        )
        .bind(run_command)
        .bind(run_id)
        .execute(&app.pool)
        .await
        .unwrap();
        queue
            .enqueue_merge_run(&EnqueueMergeRunRequest {
                run_id,
                idempotency_key: None,
                payload: json!({}),
                priority: None,
                actor: QueueActor::System,
                now: OffsetDateTime::now_utc(),
            })
            .await
            .unwrap()
            .command
            .id
    } else {
        run_command
    }
}

#[tokio::test]
async fn claim_respects_allowlist_capacity_loop_kinds_and_builds_run_merge_payloads() {
    let Some(db) = migrated_test_db_or_skip("p202_claim").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let account = seed_account(&app.pool, "claim@example.test", "owner").await;
    let project_a = seed_project_with(
        &app.pool,
        "project-a",
        account,
        "dev",
        "dotnet test",
        "human_approval",
        json!({"password": "TEST_secret_setting_value", "agent_timeout_ms": 900_000}),
    )
    .await;
    let project_b = seed_project_with(
        &app.pool,
        "project-b",
        account,
        "dev",
        "cargo test",
        "full_autonomy",
        json!({}),
    )
    .await;
    let token = seed_agent_token(&app.pool, account, &[project_a], ALL_WORKER_SCOPES, None).await;
    // Older project records could include arbitrary signed links. The query
    // name need not be known to the free-text log redactor.
    sqlx::query("UPDATE projects SET repository_url=$2 WHERE id=$1")
        .bind(project_a)
        .bind("https://git.example.test/org/repo.git?ticket=PRIVATE_SENTINEL")
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE roles SET model = CASE key WHEN 'reviewer' THEN 'review/strong#high' ELSE 'build/standard' END WHERE project_id = $1")
        .bind(project_a)
        .execute(&app.pool)
        .await
        .expect("set distinct role models");
    sqlx::query("UPDATE agent_instances SET model = 'build/override#low' WHERE project_id = $1 AND role_key = 'programmer'")
        .bind(project_a)
        .execute(&app.pool)
        .await
        .expect("set builder override");
    let (worker_id, _) = register_worker(
        &app,
        &token.token,
        &register_body("wk_claim", "claim-worker", "abc", 1),
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    let now = OffsetDateTime::now_utc();

    let (task_a, _) = create_queued_task(
        &service,
        project_a,
        account,
        "Fix checkout footer",
        "Description contains secret atr_pat_TEST_task_secret and layout details.",
        7,
    )
    .await;
    // Previous run failure + review feedback context is carried into the next payload.
    let previous_run = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, status, failure_class, failure_reason) \
         VALUES ($1, $2, 1, 'failed', 'task_attributable', 'verify_failed')",
    )
    .bind(previous_run)
    .bind(task_a)
    .execute(&app.pool)
    .await
    .expect("previous run");
    service
        .insert_review_decision(&InsertReviewDecisionInput {
            run_id: previous_run,
            task_id: task_a,
            source: ReviewDecisionSource::ReviewerAgent,
            actor_account_id: None,
            verdict: ReviewDecisionVerdict::Reject,
            feedback: Some(
                "Fix the footer overlap; secret atr_agt_TEST_feedback_secret".to_owned(),
            ),
            feedback_signature: Some("sig_prev_1".to_owned()),
            findings: json!([]),
            policy_snapshot: json!({}),
            actor: QueueActor::System,
            now,
        })
        .await
        .expect("insert review decision");
    let (_task_b, _) = create_queued_task(
        &service,
        project_b,
        account,
        "Project B task",
        "B description",
        99,
    )
    .await;

    // Supported kinds filter: legacy/unsupported kinds do not claim P2 commands.
    let none = claim_command(&app, &token.token, worker_id, &[CommandKind::Opencode]).await;
    assert!(none.is_none());

    let envelope = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("run_task envelope");
    assert_eq!(envelope.kind, CommandKind::RunTask);
    assert_eq!(envelope.protocol_version, WORKER_PROTOCOL_VERSION);
    assert_eq!(envelope.project_id.as_uuid(), project_a);
    assert_eq!(envelope.task_id.expect("task id").as_uuid(), task_a);
    assert!(envelope.run_id.is_some());
    assert_ne!(envelope.lease_token, "");
    assert!(envelope.expires_at.unix_millis() > envelope.issued_at.unix_millis());
    assert_eq!(envelope.attempt, 1);
    assert!(envelope.validate().is_ok());
    let CommandPayload::RunTask(payload) = envelope.payload.clone() else {
        panic!("expected run_task payload");
    };
    assert_eq!(payload.task.title, "Fix checkout footer");
    let wire = serde_json::to_value(&payload).expect("serialize run_task");
    assert!(!wire.to_string().contains("PRIVATE_SENTINEL"));
    assert_eq!(
        payload.project.repository_url.as_deref(),
        Some("[REDACTED]")
    );
    assert_eq!(wire["model"], "build/override#low");
    assert_eq!(wire["reviewer_model"], "review/strong#high");
    let dispatched: Option<String> =
        sqlx::query_scalar("SELECT dispatched_model FROM runs WHERE id=$1")
            .bind(envelope.run_id.unwrap().as_uuid())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(dispatched.as_deref(), Some("build/override#low"));
    let reviewer: Option<String> =
        sqlx::query_scalar("SELECT dispatched_reviewer_model FROM runs WHERE id=$1")
            .bind(envelope.run_id.unwrap().as_uuid())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(reviewer.as_deref(), Some("review/strong#high"));
    assert_eq!(
        payload.task.kind,
        atrium_contracts::domain::TaskKind::Implementation
    );
    assert_eq!(payload.task.priority, 7);
    assert_eq!(payload.task.run_attempt, 2);
    assert_eq!(payload.task.role_key.as_deref(), Some("programmer"));
    assert_eq!(
        payload.task.retry_guidance.as_deref(),
        Some("Keep changes focused.")
    );
    assert_eq!(payload.project.default_branch, "dev");
    assert_eq!(
        payload.project.verify_command.as_deref(),
        Some("dotnet test")
    );
    assert_eq!(
        payload.project.review_policy,
        atrium_contracts::domain::MergePolicy::HumanApproval
    );
    assert_eq!(payload.project.settings["password"], json!("[REDACTED]"));
    assert!(!format!("{payload:?}").contains("TEST_secret_setting_value"));
    assert_eq!(payload.worktree.base_ref, "dev");
    assert!(payload.worktree.branch.contains(&task_a.to_string()));
    assert!(
        payload
            .worktree
            .worktree_key
            .contains(&project_a.to_string())
    );
    assert!(
        payload
            .agent_prompt
            .text
            .starts_with("<<<ATRIUM_PROMPT_V1>>>")
    );
    assert!(payload.agent_prompt.text.contains("Fix checkout footer"));
    assert!(payload.agent_prompt.text.contains("dotnet test"));
    assert!(
        payload
            .agent_prompt
            .text
            .contains("=== PREVIOUS ATTEMPT ===")
    );
    assert!(payload.agent_prompt.text.contains("verify_failed"));
    assert!(payload.agent_prompt.text.contains("Fix the footer overlap"));
    assert!(
        !payload
            .agent_prompt
            .text
            .contains("atr_pat_TEST_task_secret")
    );
    assert!(
        !payload
            .agent_prompt
            .text
            .contains("atr_agt_TEST_feedback_secret")
    );
    assert!(
        !payload
            .agent_prompt
            .text
            .to_ascii_lowercase()
            .contains("keep going")
    );
    assert_eq!(
        usize::try_from(payload.agent_prompt.bytes).expect("bytes"),
        payload.agent_prompt.text.len()
    );
    assert!(
        payload
            .reviewer_template
            .prompt
            .text
            .contains("=== VERDICT CONTRACT ===")
    );
    assert!(
        !payload
            .reviewer_template
            .prompt
            .text
            .contains("TEST_secret_setting_value")
    );
    assert_eq!(
        payload.feedback.failure_reason,
        Some(FailureReason::VerifyFailed)
    );
    assert_eq!(
        payload.feedback.feedback_signature.as_deref(),
        Some("sig_prev_1")
    );
    assert!(payload.feedback.previous_feedback.is_some());
    assert_eq!(payload.limits.agent_timeout_ms, 900_000);
    assert!(payload.limits.verify_timeout_ms > 0);
    assert!(payload.limits.max_output_bytes > 0);

    // Capacity is saturated at 1: no second claim while the first lease is active.
    let saturated = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        auth_headers(&token.token, Some("1")),
        Some(&claim_body(worker_id, 1, &[CommandKind::RunTask])),
    )
    .await;
    assert_eq!(
        saturated.status,
        StatusCode::NO_CONTENT,
        "{}",
        saturated.text
    );
    assert!(saturated.body.is_null());

    // Wrong worker_id in the body is rejected with 403.
    let other_worker = WorkerId::from_uuid(Uuid::now_v7());
    let wrong_worker = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/commands/claim",
        auth_headers(&token.token, Some("1")),
        Some(&claim_body(other_worker, 1, &[CommandKind::RunTask])),
    )
    .await;
    wrong_worker.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Release both the worker slot and the agent assigned to the active run.
    service
        .cancel_task(&atrium_server::queue::CancelTaskRequest {
            task_id: task_a,
            expected_revision: None,
            reason: Some("free slot".to_owned()),
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("cancel active");
    let (task_a2, _) = create_queued_task(
        &service,
        project_a,
        account,
        "Second A task",
        "Second description",
        0,
    )
    .await;
    service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project_a,
            state: atrium_server::queue::ProjectLoopState::Paused,
            expected_revision: None,
            actor_account_id: Some(account),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("pause loop");
    let paused = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask]).await;
    assert!(paused.is_none());
    service
        .set_project_loop_state(&SetProjectLoopStateRequest {
            project_id: project_a,
            state: atrium_server::queue::ProjectLoopState::Active,
            expected_revision: None,
            actor_account_id: Some(account),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("resume loop");
    let alias = send_json(
        &app,
        Method::POST,
        "/api/v1/worker/claim",
        auth_headers(&token.token, Some("1")),
        Some(&claim_body(worker_id, 1, &[CommandKind::RunTask])),
    )
    .await;
    assert_eq!(alias.status, StatusCode::OK, "{}", alias.text);
    let alias_envelope: CommandEnvelope =
        serde_json::from_value(alias.body["command"].clone()).expect("alias envelope");
    assert_eq!(alias_envelope.kind, CommandKind::RunTask);
    assert_eq!(alias_envelope.task_id.expect("task").as_uuid(), task_a2);
    // Project B is outside the token allowlist even though it has a queued command.
    service
        .cancel_task(&atrium_server::queue::CancelTaskRequest {
            task_id: task_a2,
            expected_revision: None,
            reason: Some("free slot".to_owned()),
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("cancel alias");
    let other_project = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask]).await;
    assert!(other_project.is_none());

    // MergeRunPayload is built from run evidence with the default branch as target.
    let (task_merge, _) = create_queued_task(
        &service,
        project_a,
        account,
        "Merge task",
        "Merge description",
        0,
    )
    .await;
    let merge_run_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, worker_id, status, branch_name, \
         base_branch, base_commit, head_commit) \
         VALUES ($1, $2, 1, $3, 'succeeded', $4, 'dev', 'base111', 'head222')",
    )
    .bind(merge_run_id)
    .bind(task_merge)
    .bind(worker_id.as_uuid())
    .bind(format!("atrium/task-{task_merge}"))
    .execute(&app.pool)
    .await
    .expect("merge run");
    service
        .enqueue_merge_run(&EnqueueMergeRunRequest {
            run_id: merge_run_id,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::System,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("enqueue merge");
    let merge_envelope = claim_command(&app, &token.token, worker_id, &[CommandKind::MergeRun])
        .await
        .expect("merge envelope");
    assert_eq!(merge_envelope.kind, CommandKind::MergeRun);
    assert_eq!(merge_envelope.run_id.expect("run").as_uuid(), merge_run_id);
    let CommandPayload::MergeRun(merge_payload) = merge_envelope.payload.clone() else {
        panic!("expected merge_run payload");
    };
    assert_eq!(merge_payload.target_branch, "dev");
    assert_eq!(merge_payload.project.default_branch, "dev");
    assert_eq!(
        merge_payload.task_branch,
        format!("atrium/task-{task_merge}")
    );
    assert_eq!(
        merge_payload.expected_base_commit.as_deref(),
        Some("base111")
    );
    assert_eq!(
        merge_payload.expected_head_commit.as_deref(),
        Some("head222")
    );
    assert!(merge_envelope.validate().is_ok());

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_task_payload_embeds_active_project_and_role_knowledge_for_agent_and_reviewer() {
    let Some(db) = migrated_test_db_or_skip("p202_claim_knowledge_prompt").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let account = seed_account(&app.pool, "knowledge-claim@example.test", "owner").await;
    let project = seed_project(&app.pool, "knowledge-claim", account).await;
    let other_project = seed_project(&app.pool, "knowledge-claim-other", account).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker_id, _) = register_worker(
        &app,
        &token.token,
        &register_body("wk_knowledge_claim", "knowledge-worker", "abc", 1),
    )
    .await;
    let service = QueueService::new(app.pool.clone());

    let project_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "project",
        None,
        "active",
        Some("project-guidelines"),
        "Project Guidelines",
        "ACTIVE_PROJECT_GUIDELINE_MARKER: run the full test suite.",
        false,
        false,
    )
    .await;
    let programmer_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "role",
        Some("programmer"),
        "active",
        Some("role-guidelines-programmer"),
        "Programmer Role Guidelines",
        "ACTIVE_PROGRAMMER_GUIDELINE_MARKER: keep changes small and tested.",
        false,
        false,
    )
    .await;
    let reviewer_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "role",
        Some("reviewer"),
        "active",
        Some("role-guidelines-reviewer"),
        "Reviewer Role Guidelines",
        "ACTIVE_REVIEWER_GUIDELINE_MARKER: reject unverified changes.",
        false,
        false,
    )
    .await;
    let _unrelated_role_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "role",
        Some("orchestrator"),
        "active",
        Some("role-guidelines-orchestrator"),
        "Orchestrator Role Guidelines",
        "UNRELATED_ROLE_MARKER: orchestrator-only guidance.",
        false,
        false,
    )
    .await;
    let _proposed_project_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "project",
        None,
        "proposed",
        None,
        "Proposed Project Guidance",
        "PROPOSED_PROJECT_MARKER: must never reach a prompt.",
        false,
        false,
    )
    .await;
    let _proposed_role_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "role",
        Some("programmer"),
        "proposed",
        None,
        "Proposed Programmer Guidance",
        "PROPOSED_ROLE_MARKER: must never reach a prompt.",
        false,
        false,
    )
    .await;
    let _archived_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "project",
        None,
        "active",
        None,
        "Archived Guidance",
        "ARCHIVED_ACTIVE_MARKER: archived guidance must be excluded.",
        true,
        false,
    )
    .await;
    let _disabled_doc = seed_knowledge_document(
        &app.pool,
        project,
        account,
        "role",
        Some("reviewer"),
        "active",
        None,
        "Disabled Guidance",
        "DISABLED_ACTIVE_MARKER: disabled guidance must be excluded.",
        false,
        true,
    )
    .await;
    let _other_project_doc = seed_knowledge_document(
        &app.pool,
        other_project,
        account,
        "project",
        None,
        "active",
        Some("project-guidelines"),
        "Other Project Guidelines",
        "OTHER_PROJECT_MARKER: must not cross project scope.",
        false,
        false,
    )
    .await;
    let _other_project_role_doc = seed_knowledge_document(
        &app.pool,
        other_project,
        account,
        "role",
        Some("reviewer"),
        "active",
        Some("role-guidelines-reviewer"),
        "Other Project Reviewer Guidelines",
        "OTHER_PROJECT_ROLE_MARKER: must not cross project scope.",
        false,
        false,
    )
    .await;

    let (_task_id, _) = create_queued_task(
        &service,
        project,
        account,
        "Inject active knowledge",
        "Agent and reviewer prompts must include active knowledge.",
        0,
    )
    .await;
    let envelope = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("claimed run_task");
    let CommandPayload::RunTask(payload) = envelope.payload else {
        panic!("expected run_task payload");
    };

    let agent_prompt = &payload.agent_prompt.text;
    assert!(agent_prompt.contains("=== KNOWLEDGE ==="));
    assert!(agent_prompt.contains("ACTIVE_PROJECT_GUIDELINE_MARKER"));
    assert!(agent_prompt.contains("Project Guidelines"));
    assert!(agent_prompt.contains("ACTIVE_PROGRAMMER_GUIDELINE_MARKER"));
    assert!(agent_prompt.contains("Programmer Role Guidelines"));
    assert!(
        agent_prompt.find("ACTIVE_PROGRAMMER_GUIDELINE_MARKER")
            < agent_prompt.find("ACTIVE_PROJECT_GUIDELINE_MARKER"),
        "knowledge ordering must remain deterministic (role before project)"
    );
    for absent in [
        "ACTIVE_REVIEWER_GUIDELINE_MARKER",
        "UNRELATED_ROLE_MARKER",
        "PROPOSED_PROJECT_MARKER",
        "PROPOSED_ROLE_MARKER",
        "ARCHIVED_ACTIVE_MARKER",
        "DISABLED_ACTIVE_MARKER",
        "OTHER_PROJECT_MARKER",
        "OTHER_PROJECT_ROLE_MARKER",
    ] {
        assert!(
            !agent_prompt.contains(absent),
            "agent prompt leaked {absent}"
        );
    }
    let caps = atrium_core::prompt::PromptCaps::default();
    assert!(
        usize::try_from(payload.agent_prompt.bytes).expect("bytes") <= caps.total_bytes,
        "agent prompt exceeded default caps"
    );
    assert_eq!(
        usize::try_from(payload.agent_prompt.bytes).expect("bytes"),
        agent_prompt.len()
    );

    let reviewer_template = &payload.reviewer_template;
    let reviewer_prompt = &reviewer_template.prompt.text;
    assert!(reviewer_prompt.contains("=== KNOWLEDGE ==="));
    assert!(reviewer_prompt.contains("ACTIVE_PROJECT_GUIDELINE_MARKER"));
    assert!(reviewer_prompt.contains("Project Guidelines"));
    assert!(reviewer_prompt.contains("ACTIVE_REVIEWER_GUIDELINE_MARKER"));
    assert!(reviewer_prompt.contains("Reviewer Role Guidelines"));
    assert!(
        reviewer_prompt.find("ACTIVE_REVIEWER_GUIDELINE_MARKER")
            < reviewer_prompt.find("ACTIVE_PROJECT_GUIDELINE_MARKER"),
        "knowledge ordering must remain deterministic (role before project)"
    );
    for absent in [
        "ACTIVE_PROGRAMMER_GUIDELINE_MARKER",
        "UNRELATED_ROLE_MARKER",
        "PROPOSED_PROJECT_MARKER",
        "PROPOSED_ROLE_MARKER",
        "ARCHIVED_ACTIVE_MARKER",
        "DISABLED_ACTIVE_MARKER",
        "OTHER_PROJECT_MARKER",
        "OTHER_PROJECT_ROLE_MARKER",
    ] {
        assert!(
            !reviewer_prompt.contains(absent),
            "reviewer prompt leaked {absent}"
        );
    }
    assert!(
        usize::try_from(reviewer_template.prompt.bytes).expect("bytes") <= caps.total_bytes,
        "reviewer prompt exceeded default caps"
    );
    assert_eq!(
        usize::try_from(reviewer_template.prompt.bytes).expect("bytes"),
        reviewer_prompt.len()
    );
    assert!(!reviewer_template.truncated);
    assert_eq!(reviewer_template.citations.len(), 2);
    assert_eq!(reviewer_template.citations[0].marker, "[K1]");
    assert_eq!(
        reviewer_template.citations[0].document_id,
        reviewer_doc.to_string()
    );
    assert_eq!(
        reviewer_template.citations[0].scope,
        atrium_contracts::worker::PromptCitationScope::Role
    );
    assert_eq!(reviewer_template.citations[1].marker, "[K2]");
    assert_eq!(
        reviewer_template.citations[1].document_id,
        project_doc.to_string()
    );
    assert_eq!(
        reviewer_template.citations[1].scope,
        atrium_contracts::worker::PromptCitationScope::Project
    );
    assert_ne!(reviewer_doc, project_doc);
    assert_ne!(programmer_doc, reviewer_doc);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn lease_ownership_events_dedupe_and_idempotent_results() {
    let Some(db) = migrated_test_db_or_skip("p202_lease_events_result").await else {
        return;
    };
    let hook_calls = Arc::new(AtomicUsize::new(0));
    let app = TestApp::with_hook(&db, None, Arc::new(CountingHook(hook_calls.clone())));
    let account = seed_account(&app.pool, "lease@example.test", "owner").await;
    let project = seed_project(&app.pool, "lease-project", account).await;
    // CountingHook records callbacks without applying the domain transition that releases
    // the first agent. The second claim tests ownership and validation on a distinct run.
    support::provision_programmers(&app.pool, project, 2).await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker_id, _) = register_worker(
        &app,
        &token.token,
        &register_body("wk_lease", "lease-worker", "abc", 1),
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    let (_task_id, command_id) =
        create_queued_task(&service, project, account, "Lease task", "desc", 0).await;
    let envelope = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("claimed");
    assert_eq!(envelope.command_id.as_uuid(), command_id);

    // Lease renewal succeeds for owner and alias /extend.
    let lease_request = LeaseExtendRequest {
        worker_id,
        lease_token: envelope.lease_token.clone(),
        extend_ms: 60_000,
    };
    let extend_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/heartbeat", envelope.lease_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&lease_request).expect("lease request")),
    )
    .await;
    assert_eq!(
        extend_response.status,
        StatusCode::OK,
        "{}",
        extend_response.text
    );
    let parsed: LeaseExtendResponse =
        serde_json::from_value(extend_response.body.clone()).expect("lease response");
    assert_eq!(parsed.lease_id, envelope.lease_id);
    assert!(parsed.expires_at.unix_millis() > envelope.issued_at.unix_millis());
    let alias_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/extend", envelope.lease_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&lease_request).expect("lease request")),
    )
    .await;
    assert_eq!(
        alias_response.status,
        StatusCode::OK,
        "{}",
        alias_response.text
    );

    // Wrong lease token and unknown lease are 409 lease_lost; wrong worker id is 403.
    let wrong_token = LeaseExtendRequest {
        worker_id,
        lease_token: "TEST_wrong_lease_token".to_owned(),
        extend_ms: 60_000,
    };
    let wrong_token_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/heartbeat", envelope.lease_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&wrong_token).expect("lease")),
    )
    .await;
    wrong_token_response.assert_error(StatusCode::CONFLICT, "lease_lost");
    let unknown_lease = LeaseId::from_uuid(Uuid::now_v7());
    let unknown_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{unknown_lease}/heartbeat"),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&lease_request).expect("lease")),
    )
    .await;
    unknown_response.assert_error(StatusCode::CONFLICT, "lease_lost");
    let mut wrong_worker = lease_request.clone();
    wrong_worker.worker_id = WorkerId::from_uuid(Uuid::now_v7());
    let wrong_worker_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/heartbeat", envelope.lease_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&wrong_worker).expect("lease")),
    )
    .await;
    wrong_worker_response.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Second worker token cannot renew/use the first worker's lease.
    let token2 = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker2, _) = register_worker(
        &app,
        &token2.token,
        &register_body("wk_lease_2", "lease-worker-2", "abc", 1),
    )
    .await;
    let stolen_lease = LeaseExtendRequest {
        worker_id: worker2,
        lease_token: envelope.lease_token.clone(),
        extend_ms: 60_000,
    };
    let stolen_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/leases/{}/heartbeat", envelope.lease_id),
        auth_headers(&token2.token, Some("1")),
        Some(&serde_json::to_value(&stolen_lease).expect("lease")),
    )
    .await;
    stolen_response.assert_error(StatusCode::CONFLICT, "lease_lost");

    // Event batch ingestion: monotonic seq, idempotent replay, redaction, conflicts, bounds.
    let event_batch = WorkerEventBatchRequest {
        worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        events: vec![
            WorkerRunEvent {
                worker_seq: 1,
                event_type: WorkerRunEventType::RunStarted,
                occurred_at: envelope.issued_at,
                payload: json!({"message": "started"}),
            },
            WorkerRunEvent {
                worker_seq: 2,
                event_type: WorkerRunEventType::RunLog,
                occurred_at: envelope.issued_at,
                payload: json!({
                    "level": "info",
                    "message": "log includes atr_pat_TEST_event_secret and Bearer token",
                    "detail": "pwd=\rTEST_ControlValue keep"
                }),
            },
        ],
    };
    let events_uri = format!("/api/v1/worker/commands/{}/events", envelope.command_id);
    let events_response = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&event_batch).expect("events")),
    )
    .await;
    assert_eq!(
        events_response.status,
        StatusCode::OK,
        "{}",
        events_response.text
    );
    assert_eq!(events_response.body["accepted_up_to"], 2);
    let stored_events = service
        .fetch_events(&atrium_server::queue::EventQuery {
            run_id: envelope.run_id.map(atrium_contracts::RunId::as_uuid),
            ..Default::default()
        })
        .await
        .expect("fetch events");
    let worker_events: Vec<_> = stored_events
        .iter()
        .filter(|event| event.command_id == Some(envelope.command_id.as_uuid()))
        .collect();
    assert_eq!(worker_events.len(), 2);
    assert!(
        worker_events
            .iter()
            .all(|event| !event.payload.to_string().contains("TEST_event_secret"))
    );
    assert_eq!(worker_events[0].worker_seq, Some(1));
    assert_eq!(worker_events[1].worker_seq, Some(2));
    assert_eq!(worker_events[1].payload["detail"], "pwd=[REDACTED] keep");
    let replay_response = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&event_batch).expect("events")),
    )
    .await;
    assert_eq!(
        replay_response.status,
        StatusCode::OK,
        "{}",
        replay_response.text
    );
    assert_eq!(replay_response.body["accepted_up_to"], 2);
    let count_after_replay: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events WHERE command_id = $1 AND worker_seq IS NOT NULL",
    )
    .bind(envelope.command_id.as_uuid())
    .fetch_one(&app.pool)
    .await
    .expect("event count");
    assert_eq!(count_after_replay, 2);
    let mut conflict_batch = event_batch.clone();
    conflict_batch.events[0].payload = json!({"message": "changed"});
    let conflict_response = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&conflict_batch).expect("conflict batch")),
    )
    .await;
    conflict_response.assert_error(StatusCode::CONFLICT, "idempotency_conflict");
    let gap_batch = WorkerEventBatchRequest {
        worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        events: vec![WorkerRunEvent {
            worker_seq: 4,
            event_type: WorkerRunEventType::RunLog,
            occurred_at: envelope.issued_at,
            payload: json!({"message": "gap"}),
        }],
    };
    let gap_response = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&gap_batch).expect("gap batch")),
    )
    .await;
    gap_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let mut non_monotonic = event_batch.clone();
    non_monotonic.events[1].worker_seq = 1;
    let non_monotonic_response = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&non_monotonic).expect("batch")),
    )
    .await;
    non_monotonic_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let mut stale_lease_batch = event_batch.clone();
    stale_lease_batch.lease_token = "TEST_stale".to_owned();
    let stale_events = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&stale_lease_batch).expect("batch")),
    )
    .await;
    stale_events.assert_error(StatusCode::CONFLICT, "lease_lost");
    let mut wrong_worker_events = event_batch.clone();
    wrong_worker_events.worker_id = WorkerId::from_uuid(Uuid::now_v7());
    let wrong_worker_events = send_json(
        &app,
        Method::POST,
        &events_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&wrong_worker_events).expect("batch")),
    )
    .await;
    wrong_worker_events.assert_error(StatusCode::FORBIDDEN, "forbidden");

    // Result submission: idempotent replay, hook once, conflicting payload rejected, redaction.
    let run_result = RunTaskResult {
        branch_name: Some(format!("atrium/task-{}", envelope.task_id.expect("task"))),
        base_branch: Some("dev".to_owned()),
        base_commit: Some("base111".to_owned()),
        head_commit: Some("head222".to_owned()),
        commits: vec![CommitSummary {
            sha: "head222".to_owned(),
            subject: "Implement task".to_owned(),
        }],
        changed_files: vec!["src/lib.rs".to_owned()],
        diff_stat: Some("1 file changed".to_owned()),
        diff_summary: Some("Summary with atr_pat_TEST_result_secret".to_owned()),
        verify: Some(VerifyEvidence {
            command: "verify.sh".to_owned(),
            exit_code: Some(0),
            timed_out: false,
            duration_ms: 42,
            output: "ok".to_owned(),
            output_truncated: false,
        }),
        agent: Some(atrium_contracts::worker::AgentRunStats {
            session_id: Some("ses_1".to_owned()),
            model: Some("fixture/model".to_owned()),
            duration_ms: Some(100),
            usage: TokenUsage {
                input_tokens: 10,
                output_tokens: 5,
                cost_micros: 100,
            },
            stats: serde_json::Map::new(),
        }),
        reviewer: Some(atrium_contracts::worker::ReviewerOutcome {
            verdict: Some(ReviewVerdict::Approve),
            findings: vec![ReviewFinding {
                file: "src/lib.rs".to_owned(),
                line: Some(1),
                severity: ReviewFindingSeverity::Minor,
                message: "Looks fine.".to_owned(),
            }],
            feedback: Some("Approved".to_owned()),
            summary: Some("Approved".to_owned()),
            failure: None,
            session_id: Some("rev_1".to_owned()),
            model: None,
        }),
        failure: None,
        dirty_tree: false,
        summary: Some("Completed task".to_owned()),
        artifacts: Vec::new(),
        audit_report: None,
        orchestrator_plan: None,
    };
    let result_request = CommandResultRequest {
        worker_id,
        lease_id: envelope.lease_id,
        lease_token: envelope.lease_token.clone(),
        idempotency_key: envelope.idempotency_key.clone(),
        status: CommandResultStatus::Succeeded,
        started_at: envelope.issued_at,
        finished_at: envelope.expires_at,
        result: Some(CommandResultPayload::RunTask(run_result)),
        usage: Some(TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            cost_micros: 100,
        }),
        artifacts: Vec::new(),
        error: None,
    };
    let result_uri = format!("/api/v1/worker/commands/{}/result", envelope.command_id);
    let result_value = serde_json::to_value(&result_request).expect("result");
    let result_response = send_json(
        &app,
        Method::POST,
        &result_uri,
        auth_headers(&token.token, Some("1")),
        Some(&result_value),
    )
    .await;
    assert_eq!(
        result_response.status,
        StatusCode::OK,
        "{}",
        result_response.text
    );
    let parsed: CommandResultResponse =
        serde_json::from_value(result_response.body.clone()).expect("result response");
    assert_eq!(parsed.command_id, envelope.command_id);
    assert_eq!(parsed.status, CommandResultStatus::Succeeded);
    assert!(
        result_response
            .header("x-atrium-idempotent-replay")
            .is_none()
    );
    assert_eq!(hook_calls.load(Ordering::SeqCst), 1);
    let (status, stored_result): (String, Option<Json<Value>>) =
        sqlx::query_as("SELECT status, result FROM worker_commands WHERE id = $1")
            .bind(envelope.command_id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("command row");
    assert_eq!(status, "completed");
    let stored = stored_result.expect("stored result").0;
    assert!(!stored.to_string().contains("TEST_result_secret"));
    assert_eq!(stored["result"]["summary"], "Completed task");

    let replay_response = send_json(
        &app,
        Method::POST,
        &result_uri,
        auth_headers(&token.token, Some("1")),
        Some(&result_value),
    )
    .await;
    assert_eq!(
        replay_response.status,
        StatusCode::OK,
        "{}",
        replay_response.text
    );
    assert_eq!(
        replay_response.header("x-atrium-idempotent-replay"),
        Some("true")
    );
    let replay_parsed: CommandResultResponse =
        serde_json::from_value(replay_response.body.clone()).expect("replay response");
    assert_eq!(replay_parsed.recorded_at, parsed.recorded_at);
    assert_eq!(hook_calls.load(Ordering::SeqCst), 1);

    let mut conflicting = result_request.clone();
    if let Some(CommandResultPayload::RunTask(result)) = conflicting.result.as_mut() {
        result.summary = Some("Different result".to_owned());
    }
    let conflict_result = send_json(
        &app,
        Method::POST,
        &result_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&conflicting).expect("conflict result")),
    )
    .await;
    conflict_result.assert_error(StatusCode::CONFLICT, "conflict");

    let mut stale_token_result = result_request.clone();
    stale_token_result.lease_token = "TEST_stale_result".to_owned();
    let stale_result = send_json(
        &app,
        Method::POST,
        &result_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&stale_token_result).expect("stale result")),
    )
    .await;
    stale_result.assert_error(StatusCode::CONFLICT, "lease_lost");

    let mut wrong_worker_result = result_request.clone();
    wrong_worker_result.worker_id = WorkerId::from_uuid(Uuid::now_v7());
    let wrong_worker_result = send_json(
        &app,
        Method::POST,
        &result_uri,
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&wrong_worker_result).expect("wrong worker result")),
    )
    .await;
    wrong_worker_result.assert_error(StatusCode::FORBIDDEN, "forbidden");

    let unknown_command = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/result", Uuid::now_v7()),
        auth_headers(&token.token, Some("1")),
        Some(&result_value),
    )
    .await;
    unknown_command.assert_error(StatusCode::NOT_FOUND, "not_found");

    // A different worker token cannot complete the first worker's command.
    let mut stolen_request = result_request.clone();
    stolen_request.worker_id = worker2;
    let stolen_result = send_json(
        &app,
        Method::POST,
        &result_uri,
        auth_headers(&token2.token, Some("1")),
        Some(&serde_json::to_value(&stolen_request).expect("stolen result")),
    )
    .await;
    stolen_result.assert_error(StatusCode::CONFLICT, "lease_lost");

    // Fresh task: wrong result variant for kind, failed-without-error, and expired-lease denial.
    let (task2, _) = create_queued_task(
        &service,
        project,
        account,
        "Result validation task",
        "desc",
        0,
    )
    .await;
    let envelope2 = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("second command");
    assert_eq!(envelope2.task_id.expect("task").as_uuid(), task2);
    let mismatch = CommandResultRequest {
        worker_id,
        lease_id: envelope2.lease_id,
        lease_token: envelope2.lease_token.clone(),
        idempotency_key: envelope2.idempotency_key.clone(),
        status: CommandResultStatus::Succeeded,
        started_at: envelope2.issued_at,
        finished_at: envelope2.expires_at,
        result: Some(CommandResultPayload::MergeRun(MergeRunResult {
            target_branch: "dev".to_owned(),
            task_branch: Some(format!("atrium/task-{task2}")),
            merge_commit: Some("merge111".to_owned()),
            target_head: Some("merge111".to_owned()),
            merged: true,
            conflict: None,
            failure_reason: None,
            failure: None,
            post_merge_status: Some("merged".to_owned()),
        })),
        usage: None,
        artifacts: Vec::new(),
        error: None,
    };
    let mismatch_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/result", envelope2.command_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&mismatch).expect("mismatch")),
    )
    .await;
    mismatch_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let failed_without_error = CommandResultRequest {
        status: CommandResultStatus::Failed,
        result: None,
        error: None,
        ..mismatch.clone()
    };
    let failed_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/result", envelope2.command_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&failed_without_error).expect("failed")),
    )
    .await;
    failed_response.assert_error(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(envelope2.command_id.as_uuid())
    .execute(&app.pool)
    .await
    .expect("expire lease");
    let expired_result = CommandResultRequest {
        worker_id,
        lease_id: envelope2.lease_id,
        lease_token: envelope2.lease_token.clone(),
        idempotency_key: envelope2.idempotency_key.clone(),
        status: CommandResultStatus::Failed,
        started_at: envelope2.issued_at,
        finished_at: envelope2.expires_at,
        result: None,
        usage: None,
        artifacts: Vec::new(),
        error: Some(atrium_contracts::worker::CommandError::new(
            "verify_failed",
            ProtocolFailureClass::Task,
            false,
            "Verify failed.",
        )),
    };
    let expired_response = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/worker/commands/{}/result", envelope2.command_id),
        auth_headers(&token.token, Some("1")),
        Some(&serde_json::to_value(&expired_result).expect("expired result")),
    )
    .await;
    expired_response.assert_error(StatusCode::CONFLICT, "lease_lost");
    let status_after_stale: String =
        sqlx::query_scalar("SELECT status FROM worker_commands WHERE id = $1")
            .bind(envelope2.command_id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("status");
    assert_eq!(status_after_stale, "running");

    db.cleanup().await.expect("cleanup");
}

struct CountingHook(Arc<AtomicUsize>);

impl CommandCompletionHook for CountingHook {
    fn on_completed<'a>(
        &'a self,
        _context: &'a CompletionContext,
        _tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> CompletionHookFuture<'a> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }
}

#[tokio::test]
async fn worker_protocol_migration_adds_binding_and_stale_build_from_0003() {
    let Some(db) = empty_test_db_or_skip("p202_migration").await else {
        return;
    };
    let pool = db.pool();
    sqlx::raw_sql(include_str!("../migrations/0001_baseline.sql"))
        .execute(pool)
        .await
        .expect("baseline");
    sqlx::raw_sql(include_str!("../migrations/0002_runtime.sql"))
        .execute(pool)
        .await
        .expect("runtime");
    sqlx::raw_sql(include_str!("../migrations/0003_artifacts.sql"))
        .execute(pool)
        .await
        .expect("artifacts");
    let account = seed_account(pool, "migrate@example.test", "owner").await;
    let project = seed_project(pool, "migrate-project", account).await;
    let worker_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name) VALUES ($1, 'existing-key', 'Existing')",
    )
    .bind(worker_id)
    .execute(pool)
    .await
    .expect("worker");
    let token = seed_agent_token(pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    sqlx::raw_sql(include_str!("../migrations/0004_worker_protocol.sql"))
        .execute(pool)
        .await
        .expect("worker protocol migration");
    let worker_row = sqlx::query("SELECT stale_build FROM workers WHERE id = $1")
        .bind(worker_id)
        .fetch_one(pool)
        .await
        .expect("worker row");
    assert!(!worker_row.get::<bool, _>("stale_build"));
    let token_worker: Option<Uuid> =
        sqlx::query_scalar("SELECT worker_id FROM agent_tokens WHERE id = $1")
            .bind(token.id)
            .fetch_one(pool)
            .await
            .expect("token row");
    assert!(token_worker.is_none());
    let index_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM pg_indexes WHERE schemaname = 'public' \
         AND indexname = 'agent_tokens_worker_id_key')",
    )
    .fetch_one(pool)
    .await
    .expect("index");
    assert!(index_exists);
    sqlx::query("UPDATE agent_tokens SET worker_id = $1 WHERE id = $2")
        .bind(worker_id)
        .bind(token.id)
        .execute(pool)
        .await
        .expect("bind token");
    let second = seed_agent_token(pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let duplicate = sqlx::query("UPDATE agent_tokens SET worker_id = $1 WHERE id = $2")
        .bind(worker_id)
        .bind(second.id)
        .execute(pool)
        .await;
    assert!(
        duplicate.is_err(),
        "unique worker binding must reject a second token"
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_task_payloads_inject_project_output_language_for_task_reviewer_and_orchestrator() {
    let Some(db) = migrated_test_db_or_skip("p202_output_language_cs").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let account = seed_account(&app.pool, "lang-cs@example.test", "owner").await;
    let project = seed_project_with(
        &app.pool,
        "lang-cs",
        account,
        "dev",
        "cargo test",
        "human_approval",
        json!({"output_language": "cs"}),
    )
    .await;
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker_id, _) = register_worker(
        &app,
        &token.token,
        &register_body("wk_lang_cs", "lang-worker", "abc", 2),
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    let (task_id, _) = create_queued_task(
        &service,
        project,
        account,
        "Localized task",
        "Task description",
        5,
    )
    .await;
    let (orchestrator_task_id, _) = create_queued_task_with_role(
        &service,
        project,
        account,
        "Localized goal",
        "Goal description",
        7,
        "orchestrator",
    )
    .await;

    let first = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("first envelope");
    let second = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("second envelope");
    let mut by_task = std::collections::HashMap::new();
    for envelope in [first, second] {
        let CommandPayload::RunTask(payload) = envelope.payload else {
            panic!("expected run_task payload");
        };
        by_task.insert(payload.task.title.clone(), payload);
    }

    let programmer = by_task
        .remove("Localized task")
        .expect("programmer payload");
    assert_eq!(programmer.project.settings["output_language"], "cs");
    assert!(
        programmer
            .agent_prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(programmer.agent_prompt.text.contains("in Czech (čeština)"));
    assert!(programmer.agent_prompt.text.contains("plan summary"));
    assert!(
        programmer
            .reviewer_template
            .prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(
        programmer
            .reviewer_template
            .prompt
            .text
            .contains("in Czech (čeština)")
    );
    assert_eq!(
        usize::try_from(programmer.agent_prompt.bytes).expect("bytes"),
        programmer.agent_prompt.text.len()
    );
    let _ = (task_id, orchestrator_task_id);

    let orchestrator = by_task
        .remove("Localized goal")
        .expect("orchestrator payload");
    assert_eq!(orchestrator.task.role_key.as_deref(), Some("orchestrator"));
    assert!(orchestrator.agent_prompt.text.contains("=== EVIDENCE ==="));
    assert!(orchestrator.agent_prompt.text.contains("Available roles"));
    assert!(
        orchestrator
            .agent_prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(
        orchestrator
            .agent_prompt
            .text
            .contains("in Czech (čeština)")
    );
    assert!(
        orchestrator
            .reviewer_template
            .prompt
            .text
            .contains("in Czech (čeština)")
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn orchestrator_payload_keeps_available_roles_despite_long_existing_task_list() {
    let Some(db) = migrated_test_db_or_skip("p202_orchestrator_roles_budget").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let account = seed_account(&app.pool, "roles-budget@example.test", "owner").await;
    let project = seed_project(&app.pool, "roles-budget", account).await;
    // Even valid descriptions in a five-role roster can exceed the evidence budget.
    sqlx::query("UPDATE roles SET description=repeat('ř',4000) WHERE project_id=$1")
        .bind(project)
        .execute(&app.pool)
        .await
        .unwrap();
    let token = seed_agent_token(&app.pool, account, &[project], ALL_WORKER_SCOPES, None).await;
    let (worker_id, _) = register_worker(
        &app,
        &token.token,
        &register_body("wk_roles_budget", "roles-budget-worker", "abc", 4),
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    for index in 0..30 {
        let title = format!(
            "Very long existing task title that would exhaust the evidence section before roles {index}"
        );
        let _ = create_queued_task_with_role(
            &service,
            project,
            account,
            &title,
            "Existing work",
            1,
            "programmer",
        )
        .await;
    }
    let (_orchestrator_id, _) = create_queued_task_with_role(
        &service,
        project,
        account,
        "Orchestrator goal with existing long task list",
        "Plan the work.",
        100,
        "orchestrator",
    )
    .await;

    let envelope = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("orchestrator envelope");
    let CommandPayload::RunTask(payload) = envelope.payload else {
        panic!("expected run_task payload");
    };
    assert_eq!(
        payload.task.title,
        "Orchestrator goal with existing long task list"
    );
    assert!(payload.agent_prompt.text.contains("=== EVIDENCE ==="));
    assert!(payload.agent_prompt.text.contains("Available roles"));
    assert!(payload.agent_prompt.text.contains("programmer"));
    for prompt in [&payload.agent_prompt, &payload.reviewer_template.prompt] {
        assert!(prompt.text.contains(
            "Knowledge audiences only: project or designer, orchestrator, programmer, qa, reviewer"
        ));
        for role in ["designer", "programmer", "qa"] {
            assert!(prompt.text.contains(&format!("- {role} (")), "{role}");
        }
    }
    assert_eq!(
        usize::try_from(payload.agent_prompt.bytes).expect("bytes"),
        payload.agent_prompt.text.len()
    );

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn run_task_payloads_preserve_unset_language_and_inject_explicit_english() {
    let Some(db) = migrated_test_db_or_skip("p202_output_language_default").await else {
        return;
    };
    let app = TestApp::new(&db, None);
    let account = seed_account(&app.pool, "lang-default@example.test", "owner").await;
    let unset_project = seed_project_with(
        &app.pool,
        "lang-unset",
        account,
        "dev",
        "cargo test",
        "human_approval",
        json!({}),
    )
    .await;
    let en_project = seed_project_with(
        &app.pool,
        "lang-en",
        account,
        "dev",
        "cargo test",
        "human_approval",
        json!({"output_language": "en"}),
    )
    .await;
    let token = seed_agent_token(
        &app.pool,
        account,
        &[unset_project, en_project],
        ALL_WORKER_SCOPES,
        None,
    )
    .await;
    let (worker_id, _) = register_worker(
        &app,
        &token.token,
        &register_body("wk_lang_default", "lang-default-worker", "abc", 2),
    )
    .await;
    let service = QueueService::new(app.pool.clone());
    create_queued_task(
        &service,
        unset_project,
        account,
        "Unset language task",
        "Description",
        5,
    )
    .await;
    create_queued_task(
        &service,
        en_project,
        account,
        "English language task",
        "Description",
        4,
    )
    .await;

    let first = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("first envelope");
    let second = claim_command(&app, &token.token, worker_id, &[CommandKind::RunTask])
        .await
        .expect("second envelope");
    let mut unset_payload = None;
    let mut en_payload = None;
    for envelope in [first, second] {
        let CommandPayload::RunTask(payload) = envelope.payload else {
            panic!("expected run_task payload");
        };
        if payload.task.title == "Unset language task" {
            unset_payload = Some(payload);
        } else {
            en_payload = Some(payload);
        }
    }
    let unset_payload = unset_payload.expect("unset payload");
    assert!(
        unset_payload
            .project
            .settings
            .get("output_language")
            .is_none()
    );
    assert!(
        !unset_payload
            .agent_prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(
        !unset_payload
            .reviewer_template
            .prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(
        !unset_payload
            .agent_prompt
            .text
            .contains("Write every task title")
    );

    let en_payload = en_payload.expect("english payload");
    assert!(
        en_payload
            .agent_prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(en_payload.agent_prompt.text.contains("in English"));
    assert!(
        en_payload
            .reviewer_template
            .prompt
            .text
            .contains("=== OUTPUT LANGUAGE ===")
    );
    assert!(
        en_payload
            .reviewer_template
            .prompt
            .text
            .contains("in English")
    );

    db.cleanup().await.expect("cleanup");
}
