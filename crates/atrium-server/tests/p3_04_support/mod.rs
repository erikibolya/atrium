//! Shared helpers for P3-04 budget/boost real-Postgres and HTTP tests.

#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use std::path::PathBuf;
use std::sync::Arc;

use atrium_contracts::scopes::Scope;
use atrium_contracts::time::Timestamp;
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, PasswordHasher, SystemClock};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::queue::CommandCompletionHook;
use atrium_server::tokens::{NewAgentToken, NewPat, TokenKind, TokenRepository, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

use crate::support::db::TestDatabase;

pub const PASSWORD: &str = "TEST_P304_Password!Value";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub artifact_root: PathBuf,
}

impl TestApp {
    pub fn new(db: &TestDatabase) -> Self {
        Self::with_clock(db, Arc::new(SystemClock))
    }

    pub fn with_clock(db: &TestDatabase, clock: Arc<dyn atrium_server::auth::Clock>) -> Self {
        Self::build(db, None, clock)
    }

    pub fn with_completion_hook(db: &TestDatabase, hook: Arc<dyn CommandCompletionHook>) -> Self {
        Self::build(db, Some(hook), Arc::new(SystemClock))
    }

    fn build(
        db: &TestDatabase,
        hook: Option<Arc<dyn CommandCompletionHook>>,
        clock: Arc<dyn atrium_server::auth::Clock>,
    ) -> Self {
        let pool = db.pool().clone();
        let config = ServerConfig::from_lookup(|name| {
            (name == DATABASE_URL_ENV).then(|| db.url().to_owned())
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let artifact_root = std::env::temp_dir().join(format!("atrium-p304-{}", Uuid::now_v7()));
        let mut state =
            AppState::with_auth(pool.clone(), config, auth_config, clock).with_artifact_store(
                ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
            );
        if let Some(hook) = hook {
            state = state.with_worker_completion_hook(hook);
        }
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

pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
    pub text: String,
}

impl TestResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    pub fn assert_error(&self, status: StatusCode, code: &str) {
        assert_eq!(self.status, status, "body: {}", self.text);
        assert_eq!(self.body["error"]["code"], code, "body: {}", self.text);
        assert_ne!(self.body["error"]["message"].as_str().unwrap_or(""), "");
        assert!(self.headers.contains_key("x-request-id"));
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
            HeaderValue::from_static("AtriumP304Test/1.0"),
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

/// Check the specific attempt even when a newer one is first on both lists.
pub async fn assert_run_usage(
    app: &TestApp,
    session: &Session,
    project: Uuid,
    task: Uuid,
    run: Uuid,
    expected: &Value,
    status: &Value,
) {
    let id = run.to_string();
    for (path, pointers) in [
        (format!("/api/v1/runs/{run}"), vec!["/run", "/evidence"]),
        (format!("/api/v1/runs/{run}/evidence"), vec![""]),
        (format!("/api/v1/projects/{project}/runs"), vec!["/items"]),
        (format!("/api/v1/tasks/{task}/runs"), vec!["/items"]),
    ] {
        let response = send_json(app, Method::GET, &path, session.read_headers(), None).await;
        assert_eq!(response.status, StatusCode::OK, "{path}");
        for pointer in pointers {
            let value = response.body.pointer(pointer).unwrap();
            let view = if pointer == "/items" {
                let mut matches = value.as_array().unwrap().iter().filter(|v| v["id"] == id);
                let row = matches.next().expect("requested run in list");
                assert!(matches.next().is_none(), "duplicate run {id} in {path}");
                row
            } else {
                value
            };
            assert!(view["id"] == id || view["run_id"] == id, "{path} {pointer}");
            assert_eq!(&view["usage"], expected, "{path} {pointer} {id}");
            assert_eq!(&view["usage_status"], status, "{path} {pointer} {id}");
        }
    }
}

pub async fn usage_viewer(app: &TestApp, project: Uuid, slug: &str) -> Session {
    let email = format!("viewer-{slug}@at-s02-e2e.test");
    let viewer = seed_account(&app.pool, &email, "member").await;
    add_membership(&app.pool, project, viewer, "viewer", viewer).await;
    login(app, &email).await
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
            HeaderValue::from_str(&self.cookie).expect("cookie"),
        );
        headers
    }

    pub fn mutation_headers(&self) -> HeaderMap {
        let mut headers = self.read_headers();
        headers.insert(
            HeaderName::from_static("x-csrf-token"),
            HeaderValue::from_str(&self.csrf).expect("csrf"),
        );
        headers
    }
}

pub fn bearer_headers(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {token}")).expect("authorization"),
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

pub async fn seed_task(pool: &PgPool, project_id: Uuid, title: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO tasks (id, project_id, title, status) VALUES ($1, $2, $3, 'ready')")
        .bind(id)
        .bind(project_id)
        .bind(title)
        .execute(pool)
        .await
        .expect("insert task");
    id
}

pub async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status, capacity_slots, \
         last_heartbeat_at) \
         VALUES ($1, $2, 'P304 Test Worker', '0.1.0', 'linux', 'idle', 2, now())",
    )
    .bind(id)
    .bind(key)
    .execute(pool)
    .await
    .expect("insert worker");
    id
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

pub async fn create_agent_token(
    pool: &PgPool,
    created_by: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
) -> String {
    let generated = generate_token(TokenKind::Agent).expect("generate agent token");
    let token = NewAgentToken {
        id: Uuid::now_v7(),
        name: "P304 Agent Token".to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        expires_at: None,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_by,
        created_at: OffsetDateTime::now_utc(),
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&token)
        .await
        .expect("create agent token");
    generated.token
}

/// Canonical wire timestamp `offset_secs` away from now.
pub fn wire_timestamp_from_now(offset_secs: i64) -> String {
    let millis = OffsetDateTime::now_utc()
        .unix_timestamp()
        .saturating_add(offset_secs)
        .saturating_mul(1000);
    Timestamp::from_unix_millis(millis)
        .expect("timestamp")
        .to_string()
}

pub fn fixed_time(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000 + seconds).expect("fixed time")
}
