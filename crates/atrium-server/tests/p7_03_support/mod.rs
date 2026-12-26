//! Shared helpers for P7-03 Ops actions real-Postgres/HTTP tests.

#![allow(
    dead_code,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::struct_field_names,
    clippy::too_many_arguments
)]

use std::path::PathBuf;
use std::sync::Arc;

use atrium_contracts::scopes::Scope;
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, ManualClock, PasswordHasher};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::environments::EnvironmentProviderRegistry;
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

pub const PASSWORD: &str = "TEST_P703_Password!Value";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub artifact_root: PathBuf,
    pub clock: Arc<ManualClock>,
}

impl TestApp {
    pub fn new(db: &TestDatabase, now: OffsetDateTime) -> Self {
        Self::new_with_providers(db, now, EnvironmentProviderRegistry::default())
    }

    pub fn new_with_providers(
        db: &TestDatabase,
        now: OffsetDateTime,
        providers: EnvironmentProviderRegistry,
    ) -> Self {
        Self::new_with_providers_and_gitea(
            db,
            now,
            providers,
            atrium_server::updates::GiteaPullRequestClient::default(),
        )
    }

    #[must_use]
    pub fn new_with_providers_and_gitea(
        db: &TestDatabase,
        now: OffsetDateTime,
        providers: EnvironmentProviderRegistry,
        gitea_pull_requests: atrium_server::updates::GiteaPullRequestClient,
    ) -> Self {
        let pool = db.pool().clone();
        let config = ServerConfig::from_lookup(|name| {
            (name == DATABASE_URL_ENV).then(|| db.url().to_owned())
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let artifact_root = std::env::temp_dir().join(format!("atrium-p703-{}", Uuid::now_v7()));
        let clock = Arc::new(ManualClock::new(now));
        let dyn_clock: Arc<dyn Clock> = clock.clone();
        let state =
            AppState::with_auth(pool.clone(), config, auth_config, dyn_clock).with_artifact_store(
                ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
            );
        let state = state
            .with_environment_providers(providers)
            .with_gitea_pull_requests(gitea_pull_requests);
        let router = build_router(state.clone());
        Self {
            router,
            state,
            pool,
            artifact_root,
            clock,
        }
    }

    pub fn set_now(&self, now: OffsetDateTime) {
        self.clock.set(now);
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

    pub fn request_id(&self) -> Uuid {
        let raw = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id header");
        Uuid::parse_str(raw).expect("request id uuid")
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
        assert_eq!(
            self.body["error"]["request_id"].as_str(),
            self.headers
                .get("x-request-id")
                .and_then(|value| value.to_str().ok())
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
            HeaderValue::from_static("AtriumP703Test/1.0"),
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

#[derive(Clone)]
pub struct Session {
    pub cookie: String,
    pub csrf: String,
    pub session_id: Uuid,
    pub account_id: Uuid,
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
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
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

pub async fn seed_project(pool: &PgPool, slug: &str, name: &str, created_by: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, created_by) \
         VALUES ($1, $2, $3, 'dev', $4)",
    )
    .bind(id)
    .bind(name)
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
    let session_id = response
        .body
        .pointer("/session_id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok())
        .or_else(|| {
            response
                .headers
                .get_all(header::SET_COOKIE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .find_map(|value| {
                    let prefix = "atrium_session=";
                    value
                        .strip_prefix(prefix)
                        .and_then(|rest| rest.split(';').next())
                        .and_then(|raw| Uuid::parse_str(raw).ok())
                })
        });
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
    let account_id = response
        .body
        .pointer("/account/id")
        .and_then(Value::as_str)
        .and_then(|raw| Uuid::parse_str(raw).ok());
    let session_id = match (session_id, account_id) {
        (Some(session_id), _) => Some(session_id),
        (None, Some(account_id)) => sqlx::query_scalar(
            "SELECT id FROM sessions WHERE account_id = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(account_id)
        .fetch_optional(&app.pool)
        .await
        .expect("lookup session id"),
        (None, None) => None,
    };
    let account_id = account_id.unwrap_or_else(Uuid::nil);
    Session {
        cookie,
        csrf,
        session_id: session_id.unwrap_or_else(Uuid::nil),
        account_id,
    }
}

pub async fn create_pat(
    pool: &PgPool,
    account_id: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    read_only: bool,
    name: &str,
) -> (String, Uuid) {
    let generated = generate_token(TokenKind::Pat).expect("generate PAT");
    let token_id = Uuid::now_v7();
    let new_pat = NewPat {
        id: token_id,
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
    (generated.token, token_id)
}

pub async fn cancel_running_task(app: &TestApp, session: &Session, task: Uuid) {
    let response = send_json(
        app,
        Method::POST,
        &format!("/api/v1/tasks/{task}/cancel"),
        session.mutation_headers(),
        Some(&json!({"reason":"release the desk for the next claim"})),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["task"]["status"], "cancelled");
}

pub async fn create_agent_token(
    pool: &PgPool,
    created_by: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    worker_id: Option<Uuid>,
) -> (String, Uuid) {
    let generated = generate_token(TokenKind::Agent).expect("generate agent token");
    let token_id = Uuid::now_v7();
    let new_token = NewAgentToken {
        id: token_id,
        name: format!("p703-agent-{}", Uuid::now_v7().simple()),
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
        .create_agent_token(&new_token)
        .await
        .expect("create agent token");
    if let Some(worker_id) = worker_id {
        sqlx::query("UPDATE agent_tokens SET worker_id = $1 WHERE id = $2")
            .bind(worker_id)
            .bind(token_id)
            .execute(pool)
            .await
            .expect("bind agent token worker");
    }
    (generated.token, token_id)
}

pub async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    seed_worker_at(pool, key, OffsetDateTime::now_utc(), &["run_task"]).await
}

pub async fn seed_worker_at(pool: &PgPool, key: &str, now: OffsetDateTime, kinds: &[&str]) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, platform, status, \
         capabilities, capacity_slots, registered_at, last_heartbeat_at) \
         VALUES ($1, $2, $3, '0.1.0', 'linux', 'idle', $4, 2, $5, $5)",
    )
    .bind(id)
    .bind(key)
    .bind(format!("Worker {key}"))
    .bind(
        serde_json::json!({"command_kinds":kinds,"sandboxes":["process"],"toolchains":[],
        "renderers":[],"opencode":{"version":"0.1.0"}}),
    )
    .bind(now)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

pub async fn seed_task(
    pool: &PgPool,
    project_id: Uuid,
    title: &str,
    status: &str,
    attempts_used: i32,
    infra_attempts: i32,
    max_attempts: i32,
    max_infra_attempts: i32,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, title, kind, status, priority, attempts_used, \
         infra_attempts, max_attempts, max_infra_attempts) \
         VALUES ($1, $2, $3, 'implementation', $4, 10, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(project_id)
    .bind(title)
    .bind(status)
    .bind(attempts_used)
    .bind(infra_attempts)
    .bind(max_attempts)
    .bind(max_infra_attempts)
    .execute(pool)
    .await
    .expect("insert task");
    id
}

pub async fn seed_run(
    pool: &PgPool,
    task_id: Uuid,
    worker_id: Option<Uuid>,
    status: &str,
    failure_class: Option<&str>,
    failure_reason: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO runs (id, task_id, attempt_number, worker_id, status, failure_class, \
         failure_reason, started_at, created_at, updated_at) \
         VALUES ($1, $2, 1, $3, $4, $5, $6, \
                 TIMESTAMPTZ '2026-12-14 12:35:00+00', \
                 TIMESTAMPTZ '2026-12-14 12:35:00+00', \
                 TIMESTAMPTZ '2026-12-14 12:35:00+00')",
    )
    .bind(id)
    .bind(task_id)
    .bind(worker_id)
    .bind(status)
    .bind(failure_class)
    .bind(failure_reason)
    .execute(pool)
    .await
    .expect("insert run");
    id
}

pub async fn seed_command(
    pool: &PgPool,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Option<Uuid>,
    worker_id: Option<Uuid>,
    status: &str,
    lease_expires_at: Option<OffsetDateTime>,
    lease_token_hash: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    let lease_id = (status == "claimed" || status == "running").then(Uuid::now_v7);
    sqlx::query(
        "INSERT INTO worker_commands (id, project_id, task_id, run_id, kind, status, \
         idempotency_key, payload, priority, worker_id, lease_id, lease_token_hash, \
         lease_expires_at, attempt, claimed_at, started_at, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'run_task', $5, $6, '{}'::jsonb, 10, $7, $8, $9, $10, \
                 CASE WHEN $5 = 'queued' THEN 0 ELSE 1 END, \
                 CASE WHEN $5 = 'queued' THEN NULL \
                      ELSE COALESCE($10 - interval '120 seconds', now()) END, \
                 CASE WHEN $5 = 'queued' THEN NULL \
                      ELSE COALESCE($10 - interval '120 seconds', now()) END, \
                 CASE WHEN $5 = 'queued' THEN now() \
                      ELSE COALESCE($10 - interval '120 seconds', now()) END, \
                 CASE WHEN $5 = 'queued' THEN now() \
                      ELSE COALESCE($10 - interval '120 seconds', now()) END)",
    )
    .bind(id)
    .bind(project_id)
    .bind(task_id)
    .bind(run_id)
    .bind(status)
    .bind(format!("seed_cmd:{id}"))
    .bind(worker_id)
    .bind(lease_id)
    .bind(lease_token_hash)
    .bind(lease_expires_at)
    .execute(pool)
    .await
    .expect("insert command");
    id
}

pub async fn insert_artifact(
    app: &TestApp,
    project_id: Uuid,
    filename: &str,
    bytes: &[u8],
) -> (Uuid, String, String) {
    let hex = atrium_server::artifacts::sha256_hex(bytes);
    let storage_key = app
        .state
        .artifact_store()
        .store_blob(&hex, bytes)
        .expect("store blob");
    let id = Uuid::now_v7();
    let size = i64::try_from(bytes.len()).expect("size");
    sqlx::query(
        "INSERT INTO artifacts (id, project_id, filename, mime, size_bytes, sha256, \
         storage_key, kind, created_at, source) \
         VALUES ($1, $2, $3, 'text/plain', $4, 'sha256:' || $5, $6, 'log', now(), 'upload')",
    )
    .bind(id)
    .bind(project_id)
    .bind(filename)
    .bind(size)
    .bind(&hex)
    .bind(&storage_key)
    .execute(&app.pool)
    .await
    .expect("insert artifact");
    (id, storage_key, format!("sha256:{hex}"))
}

pub fn dt(value: &str) -> OffsetDateTime {
    use atrium_contracts::time::Timestamp;
    let millis = Timestamp::parse(value).expect("timestamp").unix_millis();
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000)
        .expect("offset datetime")
}
