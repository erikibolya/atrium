//! Shared helpers for P3-09 updates/sync real-Postgres and HTTP tests.

#![allow(dead_code, clippy::too_many_lines, clippy::similar_names)]

use std::path::PathBuf;
use std::sync::Arc;

use atrium_contracts::ids::{Sha256Hash, WorkerId};
use atrium_contracts::renderer::{RendererAdapter, RendererRegistration};
use atrium_contracts::scopes::Scope;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    SignedUpdateManifest, TrustedUpdateKey, UpdateDependencyArtifact, UpdateManifest,
    UpdateRendererArtifact, UpdateWorkerArtifact, WorkerUpdateJobDispatch, fixture_sign_manifest,
};
use atrium_contracts::worker::{WorkerRestartPolicy, WorkerUpdateCommandPayload};
use atrium_server::AppState;
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, PasswordHasher, SystemClock};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, EXPECTED_COMMIT_ENV, ServerConfig};
use atrium_server::tokens::{NewAgentToken, NewPat, TokenKind, TokenRepository, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use crate::support::db::TestDatabase;

pub const PASSWORD: &str = "TEST_P309_Password!Value";
pub const FIXTURE_KEY_ID: &str = "fixture-key-p309";
pub const FIXTURE_PUBLIC_KEY: &str = "TEST_FIXTURE_P309_PUBLIC_KEY_NOT_SECRET";
pub const EXPECTED_COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const TARGET_VERSION: &str = "0.2.0";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub artifact_root: PathBuf,
}

impl TestApp {
    pub fn new(db: &TestDatabase) -> Self {
        Self::with_expected_commit(db, Some(EXPECTED_COMMIT))
    }

    pub fn with_expected_commit(db: &TestDatabase, expected_commit: Option<&str>) -> Self {
        Self::with_clock(db, expected_commit, Arc::new(SystemClock))
    }

    pub fn with_clock(
        db: &TestDatabase,
        expected_commit: Option<&str>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self::with_platform(db, expected_commit, clock, |_| None)
    }

    pub fn with_platform(
        db: &TestDatabase,
        expected_commit: Option<&str>,
        clock: Arc<dyn Clock>,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let pool = db.pool().clone();
        let expected = expected_commit.map(str::to_owned);
        let config = ServerConfig::from_lookup(|name| {
            if name == DATABASE_URL_ENV {
                Some(db.url().to_owned())
            } else if name == EXPECTED_COMMIT_ENV {
                expected.clone()
            } else {
                lookup(name)
            }
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let artifact_root = std::env::temp_dir().join(format!("atrium-p309-{}", Uuid::now_v7()));
        let state =
            AppState::with_auth(pool.clone(), config, auth_config, clock).with_artifact_store(
                ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
            );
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
            HeaderValue::from_static("AtriumP309Test/1.0"),
        );
    }
    if !headers.contains_key(header::ACCEPT) {
        headers.insert(header::ACCEPT, HeaderValue::from_static("application/json"));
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

pub async fn seed_project(
    pool: &PgPool,
    slug: &str,
    created_by: Uuid,
    repository_url: Option<&str>,
    default_branch: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO projects (id, name, slug, default_branch, repository_url, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(format!("Project {slug}"))
    .bind(slug)
    .bind(default_branch)
    .bind(repository_url)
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

pub async fn seed_worker(pool: &PgPool, key: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO workers (id, worker_key, name, version, build_commit, platform, status, \
         capacity_slots, last_heartbeat_at, capabilities) \
         VALUES ($1, $2, 'P309 Test Worker', $3, $4, 'linux', 'idle', 2, now(), $5)",
    )
    .bind(id)
    .bind(key)
    .bind("0.2.0")
    .bind(EXPECTED_COMMIT)
    .bind(json!({
        "command_kinds": ["run_task", "merge_run"],
        "sandboxes": ["process"],
        "toolchains": [],
        "renderers": fixture_renderers_json(),
        "opencode": {"version": "unknown"}
    }))
    .execute(pool)
    .await
    .expect("insert worker");
    id
}

pub async fn create_worker_agent_token(
    pool: &PgPool,
    worker_id: Uuid,
    created_by: Uuid,
    project_ids: &[Uuid],
    scopes: &[&str],
) -> String {
    let generated = generate_token(TokenKind::Agent).expect("generate agent token");
    let token_id = Uuid::now_v7();
    let token = NewAgentToken {
        id: token_id,
        name: "P309 Agent Token".to_owned(),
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
    sqlx::query("UPDATE agent_tokens SET worker_id = $1 WHERE id = $2")
        .bind(worker_id)
        .bind(token_id)
        .execute(pool)
        .await
        .expect("bind worker token");
    generated.token
}

pub fn ts_from_datetime(value: OffsetDateTime) -> Timestamp {
    let millis = value.unix_timestamp_nanos() / 1_000_000;
    Timestamp::from_unix_millis(i64::try_from(millis).expect("millis")).expect("timestamp")
}

pub fn wire_now() -> Timestamp {
    Timestamp::now().expect("now")
}

pub fn wire_after(seconds: i64) -> Timestamp {
    let millis =
        (OffsetDateTime::now_utc() + Duration::seconds(seconds)).unix_timestamp_nanos() / 1_000_000;
    Timestamp::from_unix_millis(i64::try_from(millis).expect("millis")).expect("timestamp")
}

pub fn fixture_key() -> TrustedUpdateKey {
    TrustedUpdateKey {
        key_id: FIXTURE_KEY_ID.to_owned(),
        public_key: FIXTURE_PUBLIC_KEY.to_owned(),
    }
}

pub fn sha(byte: char) -> Sha256Hash {
    Sha256Hash::parse(&format!("sha256:{}", byte.to_string().repeat(64))).expect("hash")
}

pub fn fixture_renderers() -> Vec<RendererRegistration> {
    vec![
        RendererRegistration {
            name: RendererAdapter::StaticHtml,
            adapter_version: TARGET_VERSION.to_owned(),
            protocol_versions: vec![1],
        },
        RendererRegistration {
            name: RendererAdapter::PlaywrightWeb,
            adapter_version: TARGET_VERSION.to_owned(),
            protocol_versions: vec![1],
        },
        RendererRegistration {
            name: RendererAdapter::BlazorStatic,
            adapter_version: TARGET_VERSION.to_owned(),
            protocol_versions: vec![1],
        },
    ]
}

pub fn fixture_renderers_json() -> Value {
    serde_json::to_value(fixture_renderers()).expect("renderer json")
}

pub fn fixture_manifest(update_id: &str) -> UpdateManifest {
    UpdateManifest {
        manifest_version: 1,
        update_id: update_id.to_owned(),
        target_version: TARGET_VERSION.to_owned(),
        expected_commit: EXPECTED_COMMIT.to_owned(),
        issued_at: wire_after(-60),
        expires_at: wire_after(600),
        worker: UpdateWorkerArtifact {
            version: TARGET_VERSION.to_owned(),
            commit: EXPECTED_COMMIT.to_owned(),
            artifact_url: "https://updates.atrium.invalid/worker-0.2.0.bin".to_owned(),
            sha256: sha('1'),
            size_bytes: 12,
        },
        renderers: vec![
            UpdateRendererArtifact {
                name: RendererAdapter::StaticHtml,
                adapter_version: TARGET_VERSION.to_owned(),
                protocol_versions: vec![1],
                artifact_url: "https://updates.atrium.invalid/static-html.bin".to_owned(),
                sha256: sha('2'),
                size_bytes: 10,
            },
            UpdateRendererArtifact {
                name: RendererAdapter::PlaywrightWeb,
                adapter_version: TARGET_VERSION.to_owned(),
                protocol_versions: vec![1],
                artifact_url: "https://updates.atrium.invalid/playwright-web.bin".to_owned(),
                sha256: sha('3'),
                size_bytes: 11,
            },
            UpdateRendererArtifact {
                name: RendererAdapter::BlazorStatic,
                adapter_version: TARGET_VERSION.to_owned(),
                protocol_versions: vec![1],
                artifact_url: "https://updates.atrium.invalid/blazor-static.bin".to_owned(),
                sha256: sha('4'),
                size_bytes: 13,
            },
        ],
        dependencies: vec![UpdateDependencyArtifact {
            name: "runtime-deps".to_owned(),
            version: "2026.12".to_owned(),
            artifact_url: "https://updates.atrium.invalid/deps.bin".to_owned(),
            sha256: sha('5'),
            size_bytes: 14,
        }],
        restart_policy: WorkerRestartPolicy::DrainThenRestart,
        drain_timeout_ms: 60_000,
    }
}

pub fn fixture_signed_update(update_id: &str) -> SignedUpdateManifest {
    let manifest = fixture_manifest(update_id);
    let signature = fixture_sign_manifest(&fixture_key(), &manifest).expect("fixture sign");
    SignedUpdateManifest {
        signing_key_id: FIXTURE_KEY_ID.to_owned(),
        signature,
        manifest,
    }
}

pub fn fixture_schedule_body(worker_ids: &[Uuid], update_id: &str) -> Value {
    let signed = fixture_signed_update(update_id);
    json!({
        "worker_ids": worker_ids.iter().map(std::string::ToString::to_string).collect::<Vec<_>>(),
        "signed_manifest": signed,
    })
}

pub fn fixture_dispatch(job_id: &str, signed: SignedUpdateManifest) -> WorkerUpdateJobDispatch {
    let payload: WorkerUpdateCommandPayload = signed
        .manifest
        .to_update_command_payload(&signed.signature)
        .expect("payload");
    WorkerUpdateJobDispatch {
        job_id: job_id.to_owned(),
        status: atrium_contracts::updates::UpdateJobStatus::Requested,
        attempt: 1,
        payload,
        signed_manifest: signed,
    }
}

pub fn worker_id(value: Uuid) -> WorkerId {
    WorkerId::from_uuid(value)
}
