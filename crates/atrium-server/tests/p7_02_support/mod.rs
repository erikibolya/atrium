//! Shared helpers for P7-02 Ops admin metadata and static UI serving tests.

#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use std::path::PathBuf;
use std::sync::Arc;

use atrium_contracts::scopes::Scope;
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, ManualClock, PasswordHasher, hash_secret};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, EXPECTED_COMMIT_ENV, OPS_UI_DIR_ENV, ServerConfig};
use atrium_server::tokens::{NewAgentToken, NewPat, TokenKind, TokenRepository, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

use crate::support::db::TestDatabase;

pub const PASSWORD: &str = "TEST_P702_Password!Value";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub artifact_root: PathBuf,
    pub ui_dir: PathBuf,
    pub clock: Arc<ManualClock>,
}

impl TestApp {
    pub fn new(db: &TestDatabase, now: OffsetDateTime, expected_commit: Option<&str>) -> Self {
        let pool = db.pool().clone();
        let expected = expected_commit.map(str::to_owned);
        let ui_dir = std::env::temp_dir().join(format!("atrium-p702-ui-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&ui_dir).expect("create test ui dir");
        let ui_dir_for_config = ui_dir.clone();
        let config = ServerConfig::from_lookup(|name| match name {
            DATABASE_URL_ENV => Some(db.url().to_owned()),
            EXPECTED_COMMIT_ENV => expected.clone(),
            OPS_UI_DIR_ENV => Some(ui_dir_for_config.to_string_lossy().into_owned()),
            _ => None,
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let artifact_root =
            std::env::temp_dir().join(format!("atrium-p702-art-{}", Uuid::now_v7()));
        let clock = Arc::new(ManualClock::new(now));
        let dyn_clock: Arc<dyn Clock> = clock.clone();
        let state =
            AppState::with_auth(pool.clone(), config, auth_config, dyn_clock).with_artifact_store(
                ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
            );
        let router = build_router(state.clone());
        Self {
            router,
            state,
            pool,
            artifact_root,
            ui_dir,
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
        let _ = std::fs::remove_dir_all(&self.ui_dir);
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
            HeaderValue::from_static("AtriumP702Test/1.0"),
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
#[allow(clippy::struct_field_names)]
pub struct Session {
    pub cookie: String,
    pub csrf: String,
    pub session_id: String,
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
            header::HeaderName::from_static("x-csrf-token"),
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
    let session_id = response.body["session_id"]
        .as_str()
        .expect("session id")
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
    Session {
        cookie,
        csrf,
        session_id,
    }
}

pub struct CreatedToken {
    pub id: Uuid,
    pub token: String,
    pub token_hash: String,
}

#[allow(clippy::too_many_arguments)]
pub async fn create_pat_record(
    pool: &PgPool,
    account_id: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    read_only: bool,
    name: &str,
    expires_at: Option<OffsetDateTime>,
    revoked_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
) -> CreatedToken {
    let generated = generate_token(TokenKind::Pat).expect("generate PAT");
    let id = Uuid::now_v7();
    let new_pat = NewPat {
        id,
        account_id,
        name: name.to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        read_only,
        expires_at,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_at,
    };
    TokenRepository::new(pool.clone())
        .create_pat(&new_pat)
        .await
        .expect("create PAT");
    // Keep the row's lifecycle/order explicit for deterministic list assertions.
    sqlx::query(
        "UPDATE personal_access_tokens SET revoked_at = $2, created_at = $3, updated_at = $3 \
         WHERE id = $1",
    )
    .bind(id)
    .bind(revoked_at)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("update pat lifecycle");
    CreatedToken {
        id,
        token: generated.token,
        token_hash: generated.token_hash,
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn create_agent_token_record(
    pool: &PgPool,
    created_by: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
    name: &str,
    worker_id: Option<Uuid>,
    expires_at: Option<OffsetDateTime>,
    revoked_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
) -> CreatedToken {
    let generated = generate_token(TokenKind::Agent).expect("generate agent token");
    let id = Uuid::now_v7();
    let token = NewAgentToken {
        id,
        name: name.to_owned(),
        token_hash: generated.token_hash.clone(),
        token_prefix: generated.token_prefix.clone(),
        scopes: scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        expires_at,
        project_ids: project_ids.to_vec(),
        team_ids: Vec::new(),
        created_by,
        created_at,
    };
    TokenRepository::new(pool.clone())
        .create_agent_token(&token)
        .await
        .expect("create agent token");
    sqlx::query(
        "UPDATE agent_tokens SET worker_id = $2, revoked_at = $3, created_at = $4, updated_at = $4 \
         WHERE id = $1",
    )
    .bind(id)
    .bind(worker_id)
    .bind(revoked_at)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("update agent token lifecycle");
    CreatedToken {
        id,
        token: generated.token,
        token_hash: generated.token_hash,
    }
}

pub async fn seed_worker(pool: &PgPool, at: OffsetDateTime) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, build_commit, opencode_version, \
         platform, arch, protocol_version, capabilities, toolchains, capacity_slots, status, \
         last_heartbeat_at, registered_at, updated_at, stale_build) \
         VALUES ($1, $2, 'P702 Worker', '0.9.0', 'abc1234', '0.15.2', 'linux', 'x86_64', 1, \
                 '{}'::jsonb, '[]'::jsonb, 2, 'idle', $3, $3, $3, false)",
    )
    .bind(id)
    .bind(format!("p702-worker-{}", id.simple()))
    .bind(at)
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_session(
    pool: &PgPool,
    account_id: Uuid,
    created_at: OffsetDateTime,
    last_seen_at: OffsetDateTime,
    expires_at: OffsetDateTime,
    revoked_at: Option<OffsetDateTime>,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
) -> Uuid {
    let id = Uuid::now_v7();
    let seed = Uuid::now_v7().to_string();
    sqlx::query(
        "INSERT INTO sessions (id, account_id, token_hash, csrf_token_hash, expires_at, \
         last_seen_at, revoked_at, ip_address, user_agent, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(account_id)
    .bind(hash_secret(&format!("TEST_SESSION_TOKEN_{seed}")))
    .bind(hash_secret(&format!("TEST_CSRF_TOKEN_{seed}")))
    .bind(expires_at)
    .bind(last_seen_at)
    .bind(revoked_at)
    .bind(ip_address)
    .bind(user_agent)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("insert session");
    id
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_audit_event(
    pool: &PgPool,
    actor_type: &str,
    actor_account_id: Option<Uuid>,
    project_id: Option<Uuid>,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<Uuid>,
    outcome: &str,
    metadata: Value,
    created_at: OffsetDateTime,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO audit_events (id, actor_type, actor_id, actor_account_id, project_id, \
         action, target_type, target_id, outcome, metadata, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(actor_type)
    .bind(actor_account_id)
    .bind(actor_account_id)
    .bind(project_id)
    .bind(action)
    .bind(target_type)
    .bind(target_id)
    .bind(outcome)
    .bind(metadata)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("insert audit event");
    id
}

pub fn dt(value: &str) -> OffsetDateTime {
    use atrium_contracts::time::Timestamp;
    let millis = Timestamp::parse(value).expect("timestamp").unix_millis();
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000)
        .expect("offset datetime")
}
