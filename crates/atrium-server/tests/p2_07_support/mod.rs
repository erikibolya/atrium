//! Shared helpers for P2-07 real-Postgres API/SSE/CLI-oriented tests.

#![allow(dead_code)]
#![allow(clippy::similar_names, clippy::too_many_lines, clippy::assert_is_empty)]

use std::path::PathBuf;
use std::sync::Arc;

use atrium_contracts::scopes::Scope;
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, PasswordHasher, SystemClock};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::events_api::SseConfig;
use atrium_server::tokens::{NewPat, TokenKind, TokenRepository, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

use crate::support::db::TestDatabase;

pub const PASSWORD: &str = "TEST_P207_Password!Value";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub artifact_root: PathBuf,
}

impl TestApp {
    /// Simulate storage loss independently of a lock on the artifact row.
    pub async fn lose_blob(&self, id: Uuid) -> impl FnOnce() + use<> {
        let key: String = sqlx::query_scalar("SELECT storage_key FROM artifacts WHERE id=$1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        assert!(atrium_server::artifacts::is_valid_storage_key(&key));
        let path = self.artifact_root.join(key);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        move || std::fs::write(path, bytes).unwrap()
    }

    pub fn new(db: &TestDatabase, artifact_max_bytes: u64) -> Self {
        Self::with_sse(db, artifact_max_bytes, short_sse_config())
    }

    pub fn with_clock(db: &TestDatabase, artifact_max_bytes: u64, clock: Arc<dyn Clock>) -> Self {
        Self::with_sse_and_clock(db, artifact_max_bytes, short_sse_config(), clock)
    }

    pub fn with_sse(db: &TestDatabase, artifact_max_bytes: u64, sse_config: SseConfig) -> Self {
        Self::with_sse_and_clock(db, artifact_max_bytes, sse_config, Arc::new(SystemClock))
    }

    fn with_sse_and_clock(
        db: &TestDatabase,
        artifact_max_bytes: u64,
        sse_config: SseConfig,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self::with_settings(db, artifact_max_bytes, sse_config, clock, |_| None)
    }

    pub fn with_settings(
        db: &TestDatabase,
        artifact_max_bytes: u64,
        sse_config: SseConfig,
        clock: Arc<dyn Clock>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let pool = db.pool().clone();
        let config = ServerConfig::from_lookup(|name| {
            (name == DATABASE_URL_ENV)
                .then(|| db.url().to_owned())
                .or_else(|| lookup(name))
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let artifact_root = std::env::temp_dir().join(format!("atrium-p207-{}", Uuid::now_v7()));
        let state = AppState::with_auth(pool.clone(), config, auth_config, clock)
            .with_artifact_store(ArtifactStore::new(ArtifactConfig::new(
                artifact_root.clone(),
                artifact_max_bytes,
            )))
            .with_sse_config(sse_config);
        let router = build_router(state.clone());
        Self {
            router,
            state,
            pool,
            artifact_root,
        }
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.artifact_root);
    }
}

pub fn short_sse_config() -> SseConfig {
    SseConfig {
        keepalive: std::time::Duration::from_millis(60),
        poll_interval: std::time::Duration::from_millis(15),
        auth_recheck_interval: std::time::Duration::from_millis(150),
        batch_size: 2,
    }
}

pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
    pub text: String,
    pub bytes: Vec<u8>,
}

impl TestResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    pub fn request_id(&self) -> Uuid {
        let header_value = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id header");
        Uuid::parse_str(header_value).expect("request id UUID")
    }

    pub fn assert_error(&self, status: StatusCode, code: &str) {
        assert_eq!(self.status, status, "body: {}", self.text);
        assert_eq!(self.body["error"]["code"], code, "body: {}", self.text);
        let message = self.body["error"]["message"]
            .as_str()
            .expect("error message string");
        assert_ne!(message, "");
        let request_id = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id header");
        assert_eq!(self.body["error"]["request_id"], request_id);
        Uuid::parse_str(request_id).expect("request id UUID");
        assert_eq!(
            self.headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/json")
        );
    }
}

pub async fn send(
    app: &TestApp,
    method: Method,
    uri: &str,
    mut headers: HeaderMap,
    body: Option<Vec<u8>>,
) -> TestResponse {
    if body.is_some() && !headers.contains_key(header::CONTENT_TYPE) {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    if !headers.contains_key(header::USER_AGENT) {
        headers.insert(
            header::USER_AGENT,
            HeaderValue::from_static("AtriumP207Test/1.0"),
        );
    }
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
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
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

pub async fn send_json(
    app: &TestApp,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: Option<&Value>,
) -> TestResponse {
    let bytes = body.map(|value| serde_json::to_vec(value).expect("encode body"));
    send(app, method, uri, headers, bytes).await
}

#[derive(Clone)]
pub struct Session {
    pub cookie: String,
    pub csrf: String,
}

impl Session {
    pub fn read_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&self.cookie).expect("cookie header"),
        );
        headers
    }

    pub fn mutation_headers(&self) -> HeaderMap {
        let mut headers = self.read_headers();
        headers.insert(
            HeaderName::from_static("x-csrf-token"),
            HeaderValue::from_str(&self.csrf).expect("csrf header"),
        );
        headers
    }
}

pub fn bearer_headers(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {token}")).expect("authorization header"),
    );
    headers
}

pub async fn seed_account(pool: &PgPool, email: &str, global_role: &str) -> Uuid {
    let hash = PasswordHasher::testing()
        .hash(PASSWORD)
        .expect("hash password");
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, global_role, status) \
         VALUES ($1, $2, $3, $4, $5, 'active')",
    )
    .bind(id)
    .bind(email)
    .bind(format!("User {email}"))
    .bind(hash)
    .bind(global_role)
    .execute(pool)
    .await
    .expect("insert account");
    id
}

pub async fn seed_project(pool: &PgPool, slug: &str, created_by: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert project");
    id
}

pub async fn add_membership(
    pool: &PgPool,
    project_id: Uuid,
    account_id: Uuid,
    role: &str,
    created_by: Uuid,
) {
    sqlx::query(
        "INSERT INTO project_memberships (project_id, account_id, role, created_by) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(project_id)
    .bind(account_id)
    .bind(role)
    .bind(created_by)
    .execute(pool)
    .await
    .expect("insert membership");
}

pub async fn login(app: &TestApp, email: &str) -> Session {
    let response = send_json(
        app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&json!({ "email": email, "password": PASSWORD })),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "login failed: {}",
        response.text
    );
    let csrf = response.body["csrf_token"]
        .as_str()
        .expect("csrf token")
        .to_owned();
    let set_cookies: Vec<String> = response
        .headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next().map(str::to_owned))
        .collect();
    let session_cookie = set_cookies
        .iter()
        .find(|value| value.starts_with("atrium_session="))
        .expect("session cookie");
    let csrf_cookie = set_cookies
        .iter()
        .find(|value| value.starts_with("atrium_csrf="))
        .expect("csrf cookie");
    let csrf_cookie_value = csrf_cookie
        .split_once('=')
        .map_or_default(|(_, value)| value.to_owned());
    assert_eq!(csrf_cookie_value, csrf);
    let cookie = format!("{session_cookie}; {csrf_cookie}");
    Session { cookie, csrf }
}

pub async fn create_pat(
    pool: &PgPool,
    account_id: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    read_only: bool,
    name: &str,
) -> String {
    let generated = generate_token(TokenKind::Pat).expect("generate PAT");
    let new_pat = NewPat {
        id: Uuid::now_v7(),
        account_id,
        name: name.to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        read_only,
        expires_at: None,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_pat(&new_pat)
        .await
        .expect("create PAT");
    generated.token
}

pub async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    seed_worker_at(pool, key, OffsetDateTime::now_utc()).await
}

/// Service-level tests can use a fixed clock. Register the worker on the
/// same timeline as its claims so the offline sweep sees its real age.
pub async fn seed_worker_at(pool: &PgPool, key: &str, now: OffsetDateTime) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status, registered_at, last_heartbeat_at) \
         VALUES ($1, $2, 'P207 Test Worker', '0.1.0', 'linux', 'idle', $3, $3)",
    )
    .bind(id)
    .bind(key)
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

pub struct MultipartPart {
    pub name: String,
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub data: Vec<u8>,
}

pub fn text_part(name: &str, data: &str) -> MultipartPart {
    MultipartPart {
        name: name.to_owned(),
        filename: None,
        content_type: None,
        data: data.as_bytes().to_vec(),
    }
}

pub fn file_part(
    name: &str,
    filename: Option<&str>,
    content_type: Option<&str>,
    data: &[u8],
) -> MultipartPart {
    MultipartPart {
        name: name.to_owned(),
        filename: filename.map(str::to_owned),
        content_type: content_type.map(str::to_owned),
        data: data.to_vec(),
    }
}

pub fn multipart_request_body(parts: &[MultipartPart]) -> (String, Vec<u8>) {
    let boundary = format!("atrium-test-boundary-{}", Uuid::now_v7().simple());
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match &part.filename {
            Some(filename) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{}\"; filename=\"{filename}\"\r\n",
                        part.name
                    )
                    .as_bytes(),
                );
                if let Some(content_type) = &part.content_type {
                    body.extend_from_slice(format!("Content-Type: {content_type}\r\n").as_bytes());
                }
            }
            None => {
                body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{}\"\r\n", part.name)
                        .as_bytes(),
                );
            }
        }
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(&part.data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

pub async fn upload_artifact(
    app: &TestApp,
    run_id: &str,
    headers: &HeaderMap,
    parts: &[MultipartPart],
) -> TestResponse {
    let (content_type, body) = multipart_request_body(parts);
    let mut headers = headers.clone();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).expect("multipart content type"),
    );
    send(
        app,
        Method::POST,
        &format!("/api/v1/runs/{run_id}/artifacts"),
        headers,
        Some(body),
    )
    .await
}

pub fn png_bytes() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(b"p207-test-image-payload");
    bytes
}

pub fn project_id_string(project_id: Uuid) -> String {
    project_id.to_string()
}

pub fn assert_no_secret(text: &str, secret: &str) {
    assert!(!text.contains(secret), "response leaked secret {secret}");
}
