//! Shared helpers for P7-01 observability real-Postgres and HTTP tests.

#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use std::path::PathBuf;
use std::sync::Arc;

use atrium_contracts::scopes::Scope;
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, ManualClock, PasswordHasher};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, EXPECTED_COMMIT_ENV, ServerConfig};
use atrium_server::tokens::{NewAgentToken, NewPat, TokenKind, TokenRepository, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use crate::support::db::TestDatabase;

pub const PASSWORD: &str = "TEST_P701_Password!Value";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub artifact_root: PathBuf,
    pub clock: Arc<ManualClock>,
}

impl TestApp {
    pub fn new(db: &TestDatabase, now: OffsetDateTime, expected_commit: Option<&str>) -> Self {
        let pool = db.pool().clone();
        let expected = expected_commit.map(str::to_owned);
        let config = ServerConfig::from_lookup(|name| match name {
            DATABASE_URL_ENV => Some(db.url().to_owned()),
            EXPECTED_COMMIT_ENV => expected.clone(),
            _ => None,
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let artifact_root = std::env::temp_dir().join(format!("atrium-p701-{}", Uuid::now_v7()));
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
            clock,
        }
    }

    pub fn set_now(&self, now: OffsetDateTime) {
        self.clock.set(now);
    }

    pub fn advance(&self, by: Duration) {
        self.clock.advance(by);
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
            HeaderValue::from_static("AtriumP701Test/1.0"),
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
        name: "P701 Agent Token".to_owned(),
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

/// Parses a canonical UTC timestamp into `OffsetDateTime`.
pub fn dt(value: &str) -> OffsetDateTime {
    use atrium_contracts::time::Timestamp;
    let millis = Timestamp::parse(value).expect("timestamp").unix_millis();
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(millis) * 1_000_000)
        .expect("offset datetime")
}
