//! Shared helpers for P5-02/P5-07 real-Postgres tests (uploads, fixtures, tokens, queries).

#![allow(dead_code, clippy::too_many_arguments, clippy::similar_names)]

use std::fmt::Write as _;
use std::sync::OnceLock;

use atrium_contracts::scopes::Scope;
use atrium_core::visual::VisualCaps;
use atrium_server::auth::PasswordHasher;
use atrium_server::queue::{
    CancelTaskRequest, ClaimContext, ClaimedCommand, CommandCompletionStatus, CommandKind,
    CompleteCommandRequest, CreateTaskInput, QueueActor, QueueService, QueueTaskRequest,
};
use atrium_server::tokens::{NewAgentToken, TokenKind, TokenRepository, generate_token};
use atrium_server::visual::{VisualConfig, install_visual_config};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::p2_07_support::{
    self, TestApp, TestResponse, file_part, multipart_request_body, send, text_part,
};

static CONFIG_INIT: OnceLock<()> = OnceLock::new();

/// Installs the visual test configuration once per process.
pub fn init_visual_config(_caps: VisualCaps, max_uploads: usize) {
    CONFIG_INIT.get_or_init(|| {
        let config = VisualConfig {
            caps: VisualCaps {
                max_metadata_bytes: 64 * 1024,
                max_image_bytes: 64 * 1024,
                max_video_bytes: 128 * 1024,
                max_trace_bytes: 16 * 1024,
                max_dimension: 4096,
                max_pixels: 16_000_000,
                max_duration_ms: 60_000,
                max_fps: 240.0,
                max_frame_count: 10_000,
                max_annotations: 20,
                max_text_chars: 4000,
                max_freehand_points: 4096,
                max_trace_entries: 100,
                max_trace_string_chars: 4096,
                max_context_bytes: 16_384,
                max_uploads_per_window: max_uploads,
                upload_window_secs: 3600,
            },
            ..VisualConfig::default()
        };
        let _ = install_visual_config(config);
    });
}

/// Installs small test caps with a high upload rate limit.
pub fn init_default_visual_config() {
    init_visual_config(VisualCaps::default(), 10_000);
}

/// Creates a migrated test database + P5 app with default test visual config.
pub struct P5App {
    pub inner: TestApp,
}

impl std::ops::Deref for P5App {
    type Target = TestApp;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

pub fn app_for(
    db: &crate::support::db::TestDatabase,
    caps: VisualCaps,
    max_uploads: usize,
) -> P5App {
    init_visual_config(caps, max_uploads);
    let inner = TestApp::new(db, 512 * 1024 * 1024);
    P5App { inner }
}

pub fn default_app(db: &crate::support::db::TestDatabase) -> P5App {
    init_default_visual_config();
    let inner = TestApp::new(db, 512 * 1024 * 1024);
    P5App { inner }
}

pub fn new_id() -> Uuid {
    Uuid::now_v7()
}

/// Builds minimal PNG bytes with a valid `IHDR` header and optional trailing padding.
pub fn png_bytes(width: u32, height: u32, pad: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes.extend_from_slice(&[0, 0, 0, 0]); // placeholder CRC; header parser only needs dims
    if pad > 0 {
        bytes.resize(bytes.len() + pad, 0x42);
    }
    bytes
}

/// Builds minimal JPEG bytes with SOF0 dimensions.
pub fn jpeg_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    // APP0 length 16 (includes length bytes) + 14 payload bytes.
    bytes.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
    bytes.extend_from_slice(&[0u8; 14]);
    // SOF0 length 17 = 2 length + 1 precision + 2 height + 2 width + 10 rest.
    bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
    bytes.extend_from_slice(&u16::try_from(height).unwrap_or(u16::MAX).to_be_bytes());
    bytes.extend_from_slice(&u16::try_from(width).unwrap_or(u16::MAX).to_be_bytes());
    bytes.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    bytes
}

/// Builds minimal WebP VP8X bytes with canvas dimensions.
pub fn webp_bytes(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&30u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBPVP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.extend_from_slice(&[0u8; 4]);
    let w = width.saturating_sub(1).to_le_bytes();
    let h = height.saturating_sub(1).to_le_bytes();
    bytes.extend_from_slice(&[w[0], w[1], w[2]]);
    bytes.extend_from_slice(&[h[0], h[1], h[2]]);
    bytes
}

/// Builds minimal MP4 (`ftyp`) bytes.
pub fn mp4_bytes() -> Vec<u8> {
    let mut bytes = vec![0, 0, 0, 24];
    bytes.extend_from_slice(b"ftypmp42");
    bytes.extend_from_slice(&[0u8; 12]);
    bytes
}

/// Builds minimal `WebM` (EBML magic) bytes.
pub fn webm_bytes() -> Vec<u8> {
    let mut bytes = vec![0x1A, 0x45, 0xDF, 0xA3];
    bytes.extend_from_slice(&[0u8; 12]);
    bytes
}

pub fn annotation_rect(x: f64, y: f64, width: f64, height: f64, note: Option<&str>) -> Value {
    let mut value = json!({
        "id": new_id().to_string(),
        "type": "rectangle",
        "x": x,
        "y": y,
        "width": width,
        "height": height,
        "style": {"color": "#14B8A6", "stroke_width": 0.003, "opacity": 1.0}
    });
    if let Some(note) = note {
        value["note"] = json!(note);
    }
    value
}

pub fn annotation_pin(x: f64, y: f64, number: u32, note: Option<&str>) -> Value {
    let mut value = json!({
        "id": new_id().to_string(),
        "type": "pin",
        "x": x,
        "y": y,
        "number": number,
        "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
    });
    if let Some(note) = note {
        value["note"] = json!(note);
    }
    value
}

pub fn video_annotation(at_ms: u64, note: Option<&str>) -> Value {
    let mut value = json!({
        "id": new_id().to_string(),
        "type": "pin",
        "x": 0.5,
        "y": 0.5,
        "number": 1,
        "time": {"at_ms": at_ms},
        "style": {"color": "#000000", "stroke_width": 0.01, "opacity": 1.0}
    });
    if let Some(note) = note {
        value["note"] = json!(note);
    }
    value
}

pub fn base_metadata(kind: &str, source: &str, width: u32, height: u32) -> Value {
    json!({
        "schema_version": 1,
        "kind": kind,
        "source": source,
        "url": "https://example.test/checkout",
        "page_title": "Checkout",
        "viewport": {
            "width": width,
            "height": height,
            "device_scale_factor": 1.0,
            "scroll_x": 0.0,
            "scroll_y": 0.0
        },
        "media": {"width": width, "height": height},
        "annotations": [],
        "summary": "Checkout layout issue"
    })
}

pub fn screenshot_metadata(width: u32, height: u32, annotations: Vec<Value>) -> Value {
    let mut metadata = base_metadata("screenshot", "extension", width, height);
    metadata["annotations"] = Value::Array(annotations);
    metadata
}

pub fn video_metadata(width: u32, height: u32, duration_ms: u64, annotations: Vec<Value>) -> Value {
    let mut metadata = base_metadata("video", "extension", width, height);
    metadata["media"] = json!({
        "width": width,
        "height": height,
        "duration_ms": duration_ms,
        "fps": 30.0,
        "frame_count": 150
    });
    metadata["annotations"] = Value::Array(annotations);
    metadata
}

pub fn trace_metadata(width: u32, height: u32) -> Value {
    let mut metadata = base_metadata("trace", "extension", width, height);
    metadata["url"] = json!("https://example.test/checkout?page=1");
    metadata
}

pub fn trace_document_with_secrets() -> Vec<u8> {
    let secret = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    serde_json::to_vec(&json!({
        "version": 1,
        "console": [{
            "level": "error",
            "timestamp_ms": 12,
            "message": format!("login failed token={secret} password=TEST_TracePassword")
        }],
        "network": [{
            "method": "post",
            "url": format!("https://user:TEST_UrlPass@example.test/api/checkout?access_token=TEST_QueryToken&page=2&token={secret}"),
            "status": 401,
            "duration_ms": 55,
            "headers": {"Authorization": "Bearer TEST_HeaderSecret", "Cookie": "atrium_session=TEST_Cookie"},
            "cookies": ["atrium_session=TEST_Cookie"],
            "body": {"password": "TEST_BodyPassword"}
        }],
        "actions": [
            {"kind": "key", "timestamp_ms": 5, "target": "TEST_TypedPassword", "text": "TEST_TypedPassword"},
            {"kind": "click", "timestamp_ms": 10, "target": "#submit token=TEST_TargetToken"}
        ]
    }))
    .expect("trace json")
}

/// Uploads a capture via multipart `POST /projects/{project_id}/captures`.
pub async fn upload_capture(
    app: &TestApp,
    project_id: Uuid,
    headers: &HeaderMap,
    metadata: &Value,
    media: Option<&[u8]>,
    trace: Option<&[u8]>,
    idempotency_key: Option<&str>,
    filename: &str,
    declared_content_type: Option<&str>,
) -> TestResponse {
    let mut parts = vec![text_part("metadata", &metadata.to_string())];
    if let Some(media) = media {
        parts.push(file_part(
            "media",
            Some(filename),
            declared_content_type,
            media,
        ));
    }
    if let Some(trace) = trace {
        parts.push(file_part(
            "trace",
            Some("trace.json"),
            Some("text/plain"),
            trace,
        ));
    }
    let (content_type, body) = multipart_request_body(&parts);
    let mut headers = headers.clone();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("multipart content type"),
    );
    if let Some(key) = idempotency_key {
        headers.insert(
            HeaderName::from_static("idempotency-key"),
            HeaderValue::from_str(key).expect("idempotency key"),
        );
    }
    send(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/captures"),
        headers,
        Some(body),
    )
    .await
}

/// Uploads a capture as a task round via multipart `POST /tasks/{task_id}/rounds`.
pub async fn upload_round_multipart(
    app: &TestApp,
    task_id: Uuid,
    headers: &HeaderMap,
    metadata: &Value,
    media: &[u8],
    filename: &str,
) -> TestResponse {
    let parts = vec![
        text_part("metadata", &metadata.to_string()),
        file_part("media", Some(filename), Some("image/png"), media),
    ];
    let (content_type, body) = multipart_request_body(&parts);
    let mut headers = headers.clone();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("multipart content type"),
    );
    send(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task_id}/rounds"),
        headers,
        Some(body),
    )
    .await
}

pub async fn create_agent_token(pool: &PgPool, created_by: Uuid, project_ids: &[Uuid]) -> String {
    let generated = generate_token(TokenKind::Agent).expect("generate agent token");
    let new_token = NewAgentToken {
        id: new_id(),
        name: "P5 test agent token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: vec![Scope::parse("worker:claim").expect("scope")],
        expires_at: None,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&new_token)
        .await
        .expect("create agent token");
    generated.token
}

pub async fn create_task(
    pool: &PgPool,
    project_id: Uuid,
    owner: Uuid,
    kind: atrium_core::TaskKind,
    title: &str,
) -> Uuid {
    QueueService::new(pool.clone())
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id,
            parent_id: None,
            title: title.to_owned(),
            description: Some("P5 test task".to_owned()),
            kind,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("create task")
        .id
}

pub async fn queue_task(pool: &PgPool, task_id: Uuid, owner: Uuid) {
    QueueService::new(pool.clone())
        .queue_task(&QueueTaskRequest {
            task_id,
            expected_revision: None,
            payload: Some(json!({})),
            priority: None,
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("queue task");
}

pub async fn claim_task(pool: &PgPool, project_id: Uuid, worker_id: Uuid) -> ClaimedCommand {
    QueueService::new(pool.clone())
        .claim_next(&ClaimContext {
            worker_id,
            allowed_project_ids: vec![project_id],
            supported_kinds: vec![CommandKind::RunTask, CommandKind::MergeRun],
            available_slots: 1,
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("claim")
        .expect("claimed command")
}

pub async fn cancel_task_service(pool: &PgPool, task_id: Uuid, owner: Uuid, reason: &str) {
    QueueService::new(pool.clone())
        .cancel_task(&CancelTaskRequest {
            task_id,
            expected_revision: None,
            reason: Some(reason.to_owned()),
            actor: QueueActor::User(owner),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .expect("cancel task");
}

pub async fn complete_cancelled_attempt(
    pool: &PgPool,
    claimed: &ClaimedCommand,
) -> Result<(), atrium_server::queue::QueueError> {
    QueueService::new(pool.clone())
        .complete_command_noop(&CompleteCommandRequest {
            command_id: claimed.command.id,
            worker_id: claimed.command.worker_id.expect("worker"),
            lease_id: claimed.lease_id,
            lease_token: claimed.lease_token.clone(),
            idempotency_key: Some(claimed.command.idempotency_key.clone()),
            status: CommandCompletionStatus::Succeeded,
            result: Some(json!({"ok": true})),
            error: None,
            usage: None,
            artifacts: Vec::new(),
            started_at: claimed.command.started_at,
            finished_at: Some(OffsetDateTime::now_utc()),
            now: OffsetDateTime::now_utc(),
        })
        .await
        .map(|_| ())
}

pub async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    p2_07_support::seed_worker(pool, key).await
}

pub async fn count_rows(pool: &PgPool, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .expect("count rows")
}

pub async fn event_payloads(pool: &PgPool, project_id: Uuid, event_type: &str) -> Vec<Value> {
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM events WHERE project_id = $1 AND type = $2 ORDER BY seq ASC",
    )
    .bind(project_id)
    .bind(event_type)
    .fetch_all(pool)
    .await
    .expect("event payloads");
    rows
}

pub async fn event_texts_for_project(pool: &PgPool, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT payload::text FROM events WHERE project_id = $1 ORDER BY seq ASC")
        .bind(project_id)
        .fetch_all(pool)
        .await
        .expect("event texts")
}

pub async fn audit_metadata_texts(pool: &PgPool, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT metadata::text FROM audit_events WHERE project_id = $1 ORDER BY seq ASC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await
    .expect("audit metadata")
}

pub fn assert_no_secret_in_texts(texts: &[String], secret: &str) {
    for text in texts {
        assert!(!text.contains(secret), "secret leaked in: {text}");
    }
}

pub fn seed_user_and_login<'a>(
    app: &'a TestApp,
    pool: &PgPool,
    email: &str,
    role: &str,
) -> impl std::future::Future<Output = (Uuid, p2_07_support::Session)> + 'a {
    let pool = pool.clone();
    let email = email.to_owned();
    let role = role.to_owned();
    async move {
        let id = p2_07_support::seed_account(&pool, &email, &role).await;
        let session = p2_07_support::login(app, &email).await;
        (id, session)
    }
}

pub fn project_bearer(token: &str) -> HeaderMap {
    p2_07_support::bearer_headers(token)
}

pub fn session_headers(session: &p2_07_support::Session) -> HeaderMap {
    session.read_headers()
}

pub fn session_mutation_headers(session: &p2_07_support::Session) -> HeaderMap {
    session.mutation_headers()
}

/// Inserts an artifact metadata row for proof-seam tests (stores blob through artifact store).
pub async fn seed_artifact_for_proof(
    app: &TestApp,
    project_id: Uuid,
    task_id: Option<Uuid>,
    uploaded_by: Uuid,
    bytes: &[u8],
) -> (Uuid, String, String) {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in &digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    let storage_key = app
        .state
        .artifact_store()
        .store_blob(&hex, bytes)
        .expect("store proof blob");
    let id = new_id();
    let sha = format!("sha256:{hex}");
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, task_id, run_id, uploaded_by, filename, mime, \
         size_bytes, sha256, storage_key, kind, created_at) \
         VALUES ($1, $2, $3, NULL, $4, 'proof.png', 'image/png', $5, $6, $7, 'proof', now())",
    )
    .bind(id)
    .bind(project_id)
    .bind(task_id)
    .bind(uploaded_by)
    .bind(i64::try_from(bytes.len()).unwrap_or(0))
    .bind(&sha)
    .bind(&storage_key)
    .execute(&app.pool)
    .await
    .expect("insert proof artifact");
    (id, sha, storage_key)
}

pub fn unused_password_hasher() -> PasswordHasher {
    PasswordHasher::testing()
}

pub async fn audit_actions(pool: &PgPool, project_id: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT action FROM audit_events WHERE project_id = $1 ORDER BY seq ASC")
        .bind(project_id)
        .fetch_all(pool)
        .await
        .expect("audit actions")
}
