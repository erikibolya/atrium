//! P1-03 real-PostgreSQL tests: owner bootstrap, accounts administration matrix, invites,
//! password resets, rate limits, concurrency, disabled accounts and audit redaction.
//!
//! Every test uses the isolated per-test database fixture from `tests/support/db.rs` and skips
//! cleanly when no PostgreSQL URL is configured locally. No SQL is mocked.

#![allow(clippy::too_many_lines)]

mod support;

use std::net::SocketAddr;
use std::sync::Arc;

use atrium_contracts::auth::{AccountStatus, GlobalRole};
use atrium_server::AppState;
use atrium_server::accounts::{
    BootstrapOwnerError, BootstrapOwnerInput, bootstrap_owner, bootstrap_owner_with_state,
};
use atrium_server::audit::{
    AuditActorType, AuditEventRow, AuditOutcome, AuditQuery, AuditRepository,
};
use atrium_server::auth::{
    AuthConfig, ManualClock, PasswordHasher, SessionRepository, hash_secret,
};
use atrium_server::build_router;
use atrium_server::config::{
    DATABASE_URL_ENV, DEV_INSECURE_COOKIES_ENV, PUBLIC_URL_ENV, ServerConfig,
};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use support::db::{TestDatabase, migrated_test_db_or_skip};

const PASSWORD_OLD: &str = "TEST_OldPassword!Value";
const PASSWORD_NEW: &str = "TEST_NewPassword!Value";
const PASSWORD_OTHER: &str = "TEST_OtherPassword!Value";
const FIXED_START_UNIX: i64 = 1_800_000_000;
const PUBLIC_URL: &str = "https://app.atrium.test";

fn fixed_start() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(FIXED_START_UNIX).expect("fixed timestamp")
}

struct TestApp {
    router: Router,
    state: AppState,
    pool: PgPool,
    clock: Arc<ManualClock>,
}

impl TestApp {
    fn new(
        db: &TestDatabase,
        server_config: ServerConfig,
        auth_config: AuthConfig,
        start: OffsetDateTime,
    ) -> Self {
        let pool = db.pool().clone();
        let clock = Arc::new(ManualClock::new(start));
        let state = AppState::with_auth(pool.clone(), server_config, auth_config, clock.clone());
        let router = build_router(state.clone());
        Self {
            router,
            state,
            pool,
            clock,
        }
    }

    fn auth(&self) -> &atrium_server::auth::AuthState {
        self.state.auth()
    }
}

fn server_config(db_url: &str, insecure_cookies: bool, public_url: Option<&str>) -> ServerConfig {
    ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some(db_url.to_owned()),
        DEV_INSECURE_COOKIES_ENV if insecure_cookies => Some("1".to_owned()),
        PUBLIC_URL_ENV => public_url.map(str::to_owned),
        _ => None,
    })
    .expect("valid server config")
}

fn auth_config(server: &ServerConfig) -> AuthConfig {
    AuthConfig::from_server_config(server).with_password_hasher(PasswordHasher::testing())
}

fn standard_app(db: &TestDatabase) -> TestApp {
    let server = server_config(db.url(), false, Some(PUBLIC_URL));
    let auth = auth_config(&server);
    TestApp::new(db, server, auth, fixed_start())
}

struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    text: String,
}

impl TestResponse {
    fn set_cookie(&self, name: &str) -> Option<(String, String)> {
        for value in self.headers.get_all(header::SET_COOKIE) {
            let Ok(raw) = value.to_str() else {
                continue;
            };
            let Some(first) = raw.split(';').next() else {
                continue;
            };
            let Some((cookie_name, cookie_value)) = first.split_once('=') else {
                continue;
            };
            if cookie_name.trim() == name {
                return Some((cookie_value.trim().to_owned(), raw.to_owned()));
            }
        }
        None
    }

    fn set_cookie_count(&self) -> usize {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter(|value| !value.is_empty())
            .count()
    }
}

fn header_map(entries: &[(&str, &str)]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for (name, value) in entries {
        headers.append(
            HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("header value"),
        );
    }
    headers
}

fn with_csrf(mut headers: HeaderMap, csrf_token: &str) -> HeaderMap {
    headers.insert(
        HeaderName::from_static("x-csrf-token"),
        HeaderValue::from_str(csrf_token).expect("csrf header value"),
    );
    headers
}

fn build_request(
    method: Method,
    uri: &str,
    mut headers: HeaderMap,
    body: Option<&str>,
    peer: Option<SocketAddr>,
) -> Request<Body> {
    if body.is_some() && !headers.contains_key(header::CONTENT_TYPE) {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::from(body.unwrap_or_default().to_owned()))
        .expect("build request");
    *request.headers_mut() = headers;
    if let Some(peer) = peer {
        request.extensions_mut().insert(ConnectInfo(peer));
    }
    request
}

async fn send_router(router: Router, request: Request<Body>) -> TestResponse {
    let response = router.oneshot(request).await.expect("infallible response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let text = String::from_utf8(bytes.to_vec()).expect("UTF-8 body");
    let body = serde_json::from_str(&text).unwrap_or(Value::Null);
    TestResponse {
        status,
        headers,
        body,
        text,
    }
}

async fn send(
    app: &TestApp,
    method: Method,
    uri: &str,
    headers: HeaderMap,
    body: Option<&str>,
    peer: Option<SocketAddr>,
) -> TestResponse {
    send_router(
        app.router.clone(),
        build_request(method, uri, headers, body, peer),
    )
    .await
}

struct LoginTokens {
    session_token: String,
    csrf_token: String,
}

impl LoginTokens {
    fn auth_headers(&self) -> HeaderMap {
        header_map(&[(
            "cookie",
            &format!(
                "atrium_session={}; atrium_csrf={}",
                self.session_token, self.csrf_token
            ),
        )])
    }

    fn csrf_headers(&self) -> HeaderMap {
        with_csrf(self.auth_headers(), &self.csrf_token)
    }
}

fn extract_tokens(response: &TestResponse) -> LoginTokens {
    assert_eq!(
        response.status,
        StatusCode::OK,
        "login failed: {}",
        response.text
    );
    let (session_token, _) = response
        .set_cookie("atrium_session")
        .expect("atrium_session Set-Cookie");
    let (csrf_token, _) = response
        .set_cookie("atrium_csrf")
        .expect("atrium_csrf Set-Cookie");
    let csrf_body = response.body["csrf_token"]
        .as_str()
        .expect("csrf_token in response body");
    assert_eq!(csrf_token, csrf_body);
    assert_eq!(session_token.len(), 43);
    assert_eq!(csrf_token.len(), 43);
    assert!(!response.text.contains(&session_token));
    LoginTokens {
        session_token,
        csrf_token,
    }
}

async fn login(app: &TestApp, email: &str, password: &str) -> TestResponse {
    let body = json!({ "email": email, "password": password }).to_string();
    send(
        app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&body),
        None,
    )
    .await
}

async fn login_tokens(app: &TestApp, email: &str, password: &str) -> LoginTokens {
    extract_tokens(&login(app, email, password).await)
}

async fn bootstrap(
    app: &TestApp,
    email: &str,
    display_name: &str,
    password: &str,
) -> Result<atrium_contracts::auth::AccountView, BootstrapOwnerError> {
    bootstrap_owner_with_state(
        &app.state,
        &BootstrapOwnerInput::new(email, display_name, password),
    )
    .await
}

async fn bootstrap_owner_login(app: &TestApp) -> (Uuid, LoginTokens) {
    let owner = bootstrap(app, "Owner@Example.Test", "Site Owner", PASSWORD_OLD)
        .await
        .expect("bootstrap owner");
    let tokens = login_tokens(app, "owner@example.test", PASSWORD_OLD).await;
    (owner.id.as_uuid(), tokens)
}

async fn seed_account(
    app: &TestApp,
    email: &str,
    password: &str,
    status: &str,
    global_role: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    let password_hash = app
        .auth()
        .password_hasher()
        .hash(password)
        .expect("hash seed password");
    let now = app.clock.current();
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, status, global_role, \
         created_at, updated_at) VALUES ($1, $2, 'Seeded User', $3, $4, $5, $6, $6)",
    )
    .bind(id)
    .bind(email.to_ascii_lowercase())
    .bind(password_hash)
    .bind(status)
    .bind(global_role)
    .bind(now)
    .execute(&app.pool)
    .await
    .expect("insert seed account");
    id
}

fn assert_error(response: &TestResponse, status: StatusCode, code: &str) -> Uuid {
    assert_eq!(response.status, status, "body: {}", response.text);
    assert_eq!(response.body["error"]["code"], code);
    assert!(
        response.body["error"]["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty())
    );
    let header_value = response
        .headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .expect("x-request-id header");
    assert_eq!(response.body["error"]["request_id"], header_value);
    let request_id = Uuid::parse_str(header_value).expect("request id UUID");
    assert_eq!(request_id.get_version_num(), 7);
    request_id
}

async fn audit_rows(pool: &PgPool, action: Option<&str>) -> Vec<AuditEventRow> {
    AuditRepository::new(pool.clone())
        .list(&AuditQuery {
            action: action.map(str::to_owned),
            limit: Some(200),
            ..AuditQuery::default()
        })
        .await
        .expect("list audit events")
        .events
}

fn assert_audit_has_no_secrets(rows: &[AuditEventRow], secrets: &[&str]) {
    for row in rows {
        let serialized = serde_json::to_string(row).expect("serialize audit row");
        for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
            assert!(
                !serialized.contains(secret),
                "audit row {} leaked a secret",
                row.action
            );
        }
    }
}

async fn assert_audit_table_has_no_secrets(pool: &PgPool, secrets: &[&str]) {
    let raw: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(row_to_json(a)::text, E'\\n'), '') FROM audit_events a",
    )
    .fetch_one(pool)
    .await
    .expect("select audit rows");
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        assert!(!raw.contains(secret), "stored audit row leaked a secret");
    }
}

async fn count_scalar_i64(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(pool)
        .await
        .expect("count query")
}

async fn cleanup(db: TestDatabase) {
    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn bootstrap_creates_single_owner_and_login_me_work() {
    let Some(db) =
        migrated_test_db_or_skip("bootstrap_creates_single_owner_and_login_me_work").await
    else {
        return;
    };
    let app = standard_app(&db);
    let owner = bootstrap(&app, "Owner@Example.Test", "  Site Owner  ", PASSWORD_OLD)
        .await
        .expect("bootstrap owner");
    assert_eq!(owner.email, "owner@example.test");
    assert_eq!(owner.display_name, "Site Owner");
    assert_eq!(owner.global_role, GlobalRole::Owner);
    assert_eq!(owner.status, AccountStatus::Active);
    assert_eq!(owner.revision, 1);

    let stored_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(owner.id.as_uuid())
            .fetch_one(&app.pool)
            .await
            .expect("password hash");
    assert!(stored_hash.starts_with("$argon2id$v=19$"));
    assert_ne!(stored_hash, PASSWORD_OLD);
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_OLD, &stored_hash)
            .expect("verify hash")
            .verified
    );

    let second = bootstrap(&app, "second@example.test", "Second", PASSWORD_NEW).await;
    assert!(matches!(
        second,
        Err(BootstrapOwnerError::OwnerAlreadyExists)
    ));
    assert_eq!(
        count_scalar_i64(&app.pool, "SELECT count(*) FROM accounts").await,
        1
    );
    assert_eq!(
        count_scalar_i64(
            &app.pool,
            "SELECT count(*) FROM accounts WHERE global_role = 'owner' AND status = 'active'"
        )
        .await,
        1
    );

    let audit = audit_rows(&app.pool, Some("account.owner_bootstrapped")).await;
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].actor_type, AuditActorType::System);
    assert_eq!(audit[0].target_type.as_deref(), Some("account"));
    assert_eq!(audit[0].target_id, Some(owner.id.as_uuid()));
    assert_eq!(audit[0].metadata["global_role"], "owner");
    assert_audit_has_no_secrets(
        &audit,
        &[
            PASSWORD_OLD,
            PASSWORD_NEW,
            &stored_hash,
            "Owner@Example.Test",
        ],
    );

    let tokens = login_tokens(&app, "OWNER@example.test", PASSWORD_OLD).await;
    let me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(me.status, StatusCode::OK, "me failed: {}", me.text);
    assert_eq!(me.body["account"]["id"], owner.id.to_string());
    assert_eq!(me.body["account"]["email"], "owner@example.test");
    assert_eq!(me.body["account"]["global_role"], "owner");
    assert!(!me.text.contains(PASSWORD_OLD));
    assert!(!me.text.contains(&stored_hash));
    assert!(!me.text.contains(&tokens.session_token));

    let login_audit = audit_rows(&app.pool, Some("auth.login.succeeded")).await;
    assert_eq!(login_audit.len(), 1);
    assert_audit_has_no_secrets(
        &login_audit,
        &[
            PASSWORD_OLD,
            &stored_hash,
            &tokens.session_token,
            &tokens.csrf_token,
        ],
    );
    cleanup(db).await;
}

#[tokio::test]
async fn bootstrap_validation_and_duplicate_email_fail_closed() {
    let Some(db) =
        migrated_test_db_or_skip("bootstrap_validation_and_duplicate_email_fail_closed").await
    else {
        return;
    };
    let app = standard_app(&db);

    let weak = bootstrap(&app, "owner@example.test", "Owner", "short").await;
    let Err(BootstrapOwnerError::Validation(issues)) = weak else {
        panic!("weak password must fail validation");
    };
    assert!(issues.iter().any(|issue| issue.path == "/password"));
    assert!(issues.iter().all(|issue| !issue.message.contains("short")));

    let invalid_email = bootstrap(&app, "not-an-email", "Owner", PASSWORD_OLD).await;
    let Err(BootstrapOwnerError::Validation(issues)) = invalid_email else {
        panic!("invalid email must fail validation");
    };
    assert!(issues.iter().any(|issue| issue.path == "/email"));

    let blank_name = bootstrap(&app, "owner@example.test", "   ", PASSWORD_OLD).await;
    let Err(BootstrapOwnerError::Validation(issues)) = blank_name else {
        panic!("blank display name must fail validation");
    };
    assert!(issues.iter().any(|issue| issue.path == "/display_name"));

    assert_eq!(
        count_scalar_i64(&app.pool, "SELECT count(*) FROM accounts").await,
        0
    );
    assert_eq!(
        count_scalar_i64(&app.pool, "SELECT count(*) FROM audit_events").await,
        0
    );

    seed_account(
        &app,
        "taken@example.test",
        PASSWORD_OTHER,
        "active",
        "member",
    )
    .await;
    let duplicate = bootstrap(&app, "Taken@Example.Test", "Owner", PASSWORD_OLD).await;
    assert!(matches!(
        duplicate,
        Err(BootstrapOwnerError::DuplicateEmail)
    ));
    assert_eq!(
        count_scalar_i64(
            &app.pool,
            "SELECT count(*) FROM accounts WHERE global_role = 'owner'"
        )
        .await,
        0
    );
    cleanup(db).await;
}

#[tokio::test]
async fn bootstrap_concurrent_race_creates_exactly_one_owner() {
    let Some(db) =
        migrated_test_db_or_skip("bootstrap_concurrent_race_creates_exactly_one_owner").await
    else {
        return;
    };
    let app = standard_app(&db);
    let pool = app.pool.clone();
    let hasher = *app.auth().password_hasher();
    let policy = app.auth().password_policy();
    let mut handles = Vec::new();
    for index in 0..5 {
        let pool = pool.clone();
        let input = BootstrapOwnerInput::new(
            format!("race{index}@example.test"),
            format!("Owner {index}"),
            PASSWORD_OLD,
        );
        handles.push(tokio::spawn(async move {
            bootstrap_owner(&pool, &hasher, policy, &input).await
        }));
    }
    let mut successes = 0;
    let mut existing = 0;
    for handle in handles {
        match handle.await.expect("join bootstrap task") {
            Ok(view) => {
                assert_eq!(view.global_role, GlobalRole::Owner);
                assert_eq!(view.status, AccountStatus::Active);
                successes += 1;
            }
            Err(BootstrapOwnerError::OwnerAlreadyExists) => existing += 1,
            Err(other) => panic!("unexpected bootstrap error: {other}"),
        }
    }
    assert_eq!(successes, 1);
    assert_eq!(existing, 4);
    assert_eq!(
        count_scalar_i64(&app.pool, "SELECT count(*) FROM accounts").await,
        1
    );
    assert_eq!(
        count_scalar_i64(
            &app.pool,
            "SELECT count(*) FROM accounts WHERE global_role = 'owner' AND status = 'active'"
        )
        .await,
        1
    );
    let audit = audit_rows(&app.pool, Some("account.owner_bootstrapped")).await;
    assert_eq!(audit.len(), 1);
    cleanup(db).await;
}

#[tokio::test]
async fn invite_lifecycle_accepts_once_and_never_leaks_token() {
    let Some(db) =
        migrated_test_db_or_skip("invite_lifecycle_accepts_once_and_never_leaks_token").await
    else {
        return;
    };
    let app = standard_app(&db);
    let (owner_id, owner_tokens) = bootstrap_owner_login(&app).await;

    // CSRF is required for cookie-authenticated admin mutation.
    let no_csrf = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.auth_headers(),
        Some(r#"{"email":"invitee@example.test"}"#),
        None,
    )
    .await;
    assert_error(&no_csrf, StatusCode::FORBIDDEN, "csrf_failed");
    assert_eq!(
        count_scalar_i64(&app.pool, "SELECT count(*) FROM invites").await,
        0
    );

    let create = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"Invitee@Example.Test"}"#),
        None,
    )
    .await;
    assert_eq!(
        create.status,
        StatusCode::OK,
        "create failed: {}",
        create.text
    );
    let invite_token = create.body["token"].as_str().expect("token").to_owned();
    assert_eq!(invite_token.len(), 43);
    assert_eq!(
        create.body["accept_url"],
        format!("{PUBLIC_URL}/invite/{invite_token}")
    );
    let invite_id = create.body["invite"]["id"]
        .as_str()
        .expect("invite id")
        .to_owned();
    assert_eq!(create.body["invite"]["email"], "invitee@example.test");
    assert_eq!(create.body["invite"]["global_role"], "member");
    assert_eq!(create.body["invite"]["status"], "pending");
    assert_eq!(create.body["invite"]["created_by"], owner_id.to_string());
    assert_eq!(
        create.body["invite"]["expires_at"],
        "2027-01-22T08:00:00.000Z"
    );
    assert_eq!(
        create
            .headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );

    let stored_hash: String = sqlx::query_scalar("SELECT token_hash FROM invites WHERE id = $1")
        .bind(Uuid::parse_str(&invite_id).expect("uuid"))
        .fetch_one(&app.pool)
        .await
        .expect("invite token hash");
    assert_eq!(stored_hash, hash_secret(&invite_token));
    assert_ne!(stored_hash, invite_token);

    let created_audit = audit_rows(&app.pool, Some("invite.created")).await;
    assert_eq!(created_audit.len(), 1);
    assert_eq!(created_audit[0].actor_account_id, Some(owner_id));
    assert_eq!(created_audit[0].target_type.as_deref(), Some("invite"));
    assert_audit_has_no_secrets(&created_audit, &[&invite_token, &stored_hash, PASSWORD_OLD]);

    let list = send(
        &app,
        Method::GET,
        "/api/v1/invites",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.body["items"].as_array().expect("items").len(), 1);
    assert_eq!(list.body["items"][0]["status"], "pending");
    assert!(list.body["items"][0].get("token").is_none());
    assert!(!list.text.contains(&invite_token));
    assert!(!list.text.contains(&stored_hash));

    let wrong_token = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(
            &json!({
                "token": "TEST_wrong_invite_token_never_echoed",
                "display_name": "Invitee",
                "password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    let wrong_request_id = assert_error(
        &wrong_token,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        wrong_token.body["error"]["details"]["issues"][0]["path"],
        "/token"
    );
    assert!(
        !wrong_token
            .text
            .contains("TEST_wrong_invite_token_never_echoed")
    );
    let failure_audit = audit_rows(&app.pool, Some("invite.accepted")).await;
    assert_eq!(failure_audit.len(), 1);
    assert_eq!(failure_audit[0].outcome, AuditOutcome::Failure);
    assert_eq!(failure_audit[0].request_id, Some(wrong_request_id));

    let accept = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(
            &json!({
                "token": invite_token,
                "display_name": "  New Member  ",
                "password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_eq!(
        accept.status,
        StatusCode::OK,
        "accept failed: {}",
        accept.text
    );
    assert_eq!(accept.set_cookie_count(), 0);
    assert_eq!(accept.body["account"]["email"], "invitee@example.test");
    assert_eq!(accept.body["account"]["display_name"], "New Member");
    assert_eq!(accept.body["account"]["global_role"], "member");
    assert_eq!(accept.body["account"]["status"], "active");
    assert!(!accept.text.contains(&invite_token));
    assert!(!accept.text.contains(PASSWORD_NEW));
    let new_account_id = accept.body["account"]["id"]
        .as_str()
        .expect("account id")
        .to_owned();
    let new_id_uuid = Uuid::parse_str(&new_account_id).expect("uuid");

    let account_row = sqlx::query(
        "SELECT email, display_name, password_hash, global_role, status FROM accounts WHERE id = $1",
    )
    .bind(new_id_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("accepted account row");
    let hash: String = account_row.try_get("password_hash").expect("hash");
    assert!(hash.starts_with("$argon2id$v=19$"));
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_NEW, &hash)
            .expect("verify")
            .verified
    );
    assert_eq!(
        account_row.try_get::<String, _>("status").expect("status"),
        "active"
    );

    let invite_row =
        sqlx::query("SELECT accepted_at, accepted_by, revoked_at FROM invites WHERE id = $1")
            .bind(Uuid::parse_str(&invite_id).expect("uuid"))
            .fetch_one(&app.pool)
            .await
            .expect("accepted invite row");
    assert_eq!(
        invite_row
            .try_get::<Option<OffsetDateTime>, _>("accepted_at")
            .expect("accepted_at"),
        Some(fixed_start())
    );
    assert_eq!(
        invite_row
            .try_get::<Option<Uuid>, _>("accepted_by")
            .expect("accepted_by"),
        Some(new_id_uuid)
    );

    let reuse = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(
            &json!({
                "token": invite_token,
                "display_name": "Second Try",
                "password": PASSWORD_OTHER,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_error(
        &reuse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert!(!reuse.text.contains(&invite_token));
    assert_eq!(
        count_scalar_i64(
            &app.pool,
            "SELECT count(*) FROM accounts WHERE lower(email) = 'invitee@example.test'"
        )
        .await,
        1
    );

    let accepted_audit = audit_rows(&app.pool, Some("invite.accepted")).await;
    assert_eq!(
        accepted_audit
            .iter()
            .filter(|row| row.outcome == AuditOutcome::Success)
            .count(),
        1
    );
    let created_account_audit = audit_rows(&app.pool, Some("account.created")).await;
    assert_eq!(created_account_audit.len(), 1);
    assert_eq!(created_account_audit[0].target_id, Some(new_id_uuid));
    let all_audit = audit_rows(&app.pool, None).await;
    assert_audit_has_no_secrets(
        &all_audit,
        &[
            &invite_token,
            &stored_hash,
            PASSWORD_OLD,
            PASSWORD_NEW,
            PASSWORD_OTHER,
            &hash,
            &owner_tokens.session_token,
            &owner_tokens.csrf_token,
        ],
    );

    let new_login = login_tokens(&app, "invitee@example.test", PASSWORD_NEW).await;
    let me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        new_login.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["account"]["id"], new_account_id);
    cleanup(db).await;
}

#[tokio::test]
async fn invite_expiry_revoke_and_role_limits() {
    let Some(db) = migrated_test_db_or_skip("invite_expiry_revoke_and_role_limits").await else {
        return;
    };
    let app = standard_app(&db);
    let (owner_id, owner_tokens) = bootstrap_owner_login(&app).await;
    let admin_id = seed_account(
        &app,
        "admin@example.test",
        PASSWORD_OTHER,
        "active",
        "admin",
    )
    .await;
    let admin_tokens = login_tokens(&app, "admin@example.test", PASSWORD_OTHER).await;

    let create_expiring = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(&json!({"email":"exp@example.test","expires_in_ms":1000}).to_string()),
        None,
    )
    .await;
    assert_eq!(
        create_expiring.status,
        StatusCode::OK,
        "{}",
        create_expiring.text
    );
    let exp_token = create_expiring.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    app.clock.advance(Duration::milliseconds(1001));
    let expired_list = send(
        &app,
        Method::GET,
        "/api/v1/invites?status=expired",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(expired_list.status, StatusCode::OK);
    assert_eq!(
        expired_list.body["items"].as_array().expect("items").len(),
        1
    );
    assert_eq!(expired_list.body["items"][0]["status"], "expired");
    let expired_accept = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(&json!({"token":exp_token,"display_name":"Exp","password":PASSWORD_NEW}).to_string()),
        None,
    )
    .await;
    assert_error(
        &expired_accept,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let exp_id = create_expiring.body["invite"]["id"].as_str().expect("id");
    let revoke_expired = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/invites/{exp_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_error(&revoke_expired, StatusCode::CONFLICT, "conflict");

    let create_revocable = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"rev@example.test"}"#),
        None,
    )
    .await;
    assert_eq!(create_revocable.status, StatusCode::OK);
    let rev_token = create_revocable.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let rev_id = create_revocable.body["invite"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let revoke = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/invites/{rev_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(revoke.status, StatusCode::OK, "{}", revoke.text);
    assert_eq!(revoke.body["status"], "revoked");
    assert!(revoke.body.get("token").is_none());
    let revoke_again = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/invites/{rev_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(revoke_again.status, StatusCode::OK);
    assert_eq!(revoke_again.body["status"], "revoked");
    let revoked_accept = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(&json!({"token":rev_token,"display_name":"Rev","password":PASSWORD_NEW}).to_string()),
        None,
    )
    .await;
    assert_error(
        &revoked_accept,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    let owner_role_invite = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"owner2@example.test","global_role":"owner"}"#),
        None,
    )
    .await;
    assert_error(&owner_role_invite, StatusCode::FORBIDDEN, "forbidden");
    let admin_role_by_admin = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        admin_tokens.csrf_headers(),
        Some(r#"{"email":"admin2@example.test","global_role":"admin"}"#),
        None,
    )
    .await;
    assert_error(&admin_role_by_admin, StatusCode::FORBIDDEN, "forbidden");
    let admin_member_invite = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        admin_tokens.csrf_headers(),
        Some(r#"{"email":"member2@example.test"}"#),
        None,
    )
    .await;
    assert_eq!(
        admin_member_invite.status,
        StatusCode::OK,
        "{}",
        admin_member_invite.text
    );
    let owner_admin_invite = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"admin3@example.test","global_role":"admin"}"#),
        None,
    )
    .await;
    assert_eq!(
        owner_admin_invite.status,
        StatusCode::OK,
        "{}",
        owner_admin_invite.text
    );

    let existing_account_invite = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"ADMIN@example.test"}"#),
        None,
    )
    .await;
    assert_error(&existing_account_invite, StatusCode::CONFLICT, "conflict");
    let admin_role: String = sqlx::query_scalar("SELECT global_role FROM accounts WHERE id = $1")
        .bind(admin_id)
        .fetch_one(&app.pool)
        .await
        .expect("admin role");
    assert_eq!(admin_role, "admin");

    let page_one = send(
        &app,
        Method::GET,
        "/api/v1/invites?limit=2",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(page_one.status, StatusCode::OK, "{}", page_one.text);
    assert_eq!(page_one.body["items"].as_array().expect("items").len(), 2);
    assert_eq!(page_one.body["has_more"], true);
    let invite_cursor = page_one.body["next_cursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let page_two = send(
        &app,
        Method::GET,
        &format!("/api/v1/invites?limit=2&cursor={invite_cursor}"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(page_two.status, StatusCode::OK, "{}", page_two.text);
    assert_eq!(page_two.body["items"].as_array().expect("items").len(), 2);
    assert_eq!(page_two.body["has_more"], false);
    assert!(page_two.body.get("next_cursor").is_none());
    let mismatched_invite_cursor = send(
        &app,
        Method::GET,
        &format!("/api/v1/invites?limit=2&status=revoked&cursor={invite_cursor}"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &mismatched_invite_cursor,
        StatusCode::BAD_REQUEST,
        "invalid_cursor",
    );
    let revoked_list = send(
        &app,
        Method::GET,
        "/api/v1/invites?status=revoked",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(revoked_list.status, StatusCode::OK);
    let revoked_items = revoked_list.body["items"].as_array().expect("items");
    assert_eq!(revoked_items.len(), 1);
    assert_eq!(revoked_items[0]["status"], "revoked");
    let unknown_invite_query = send(
        &app,
        Method::GET,
        "/api/v1/invites?unexpected=1",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &unknown_invite_query,
        StatusCode::BAD_REQUEST,
        "malformed_request",
    );

    let revoke_audit = audit_rows(&app.pool, Some("invite.revoked")).await;
    assert_eq!(revoke_audit.len(), 1);
    assert_eq!(revoke_audit[0].actor_account_id, Some(owner_id));
    assert_audit_has_no_secrets(&revoke_audit, &[&rev_token, &exp_token, PASSWORD_NEW]);
    cleanup(db).await;
}

#[tokio::test]
async fn invite_concurrent_accept_race_has_single_winner() {
    let Some(db) =
        migrated_test_db_or_skip("invite_concurrent_accept_race_has_single_winner").await
    else {
        return;
    };
    let app = standard_app(&db);
    let (_, owner_tokens) = bootstrap_owner_login(&app).await;
    let create = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"race@example.test"}"#),
        None,
    )
    .await;
    assert_eq!(create.status, StatusCode::OK, "{}", create.text);
    let token = create.body["token"].as_str().expect("token").to_owned();
    let invite_id =
        Uuid::parse_str(create.body["invite"]["id"].as_str().expect("id")).expect("uuid");

    let router = app.router.clone();
    let mut handles = Vec::new();
    for index in 0..4 {
        let router = router.clone();
        let token = token.clone();
        let body = json!({
            "token": token,
            "display_name": format!("Racer {index}"),
            "password": PASSWORD_NEW,
        })
        .to_string();
        let request = build_request(
            Method::POST,
            "/api/v1/auth/invite/accept",
            HeaderMap::new(),
            Some(&body),
            None,
        );
        handles.push(tokio::spawn(
            async move { send_router(router, request).await },
        ));
    }
    let mut success_ids = Vec::new();
    let mut failures = 0;
    for handle in handles {
        let response = handle.await.expect("join accept task");
        if response.status == StatusCode::OK {
            success_ids.push(
                response.body["account"]["id"]
                    .as_str()
                    .expect("id")
                    .to_owned(),
            );
        } else {
            assert_eq!(
                response.status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{}",
                response.text
            );
            failures += 1;
        }
    }
    assert_eq!(success_ids.len(), 1);
    assert_eq!(failures, 3);
    let winning_id = Uuid::parse_str(&success_ids[0]).expect("uuid");
    assert_eq!(
        count_scalar_i64(
            &app.pool,
            "SELECT count(*) FROM accounts WHERE lower(email) = 'race@example.test'"
        )
        .await,
        1
    );
    let accepted_by: Option<Uuid> =
        sqlx::query_scalar("SELECT accepted_by FROM invites WHERE id = $1")
            .bind(invite_id)
            .fetch_one(&app.pool)
            .await
            .expect("accepted_by");
    assert_eq!(accepted_by, Some(winning_id));
    let audit = audit_rows(&app.pool, Some("invite.accepted")).await;
    assert_eq!(
        audit
            .iter()
            .filter(|row| row.outcome == AuditOutcome::Success)
            .count(),
        1
    );
    assert_eq!(
        audit
            .iter()
            .filter(|row| row.outcome == AuditOutcome::Failure)
            .count(),
        3
    );
    assert_audit_has_no_secrets(&audit, &[&token, PASSWORD_NEW]);
    cleanup(db).await;
}

#[tokio::test]
async fn accounts_admin_matrix_owner_rules_and_csrf() {
    let Some(db) = migrated_test_db_or_skip("accounts_admin_matrix_owner_rules_and_csrf").await
    else {
        return;
    };
    let app = standard_app(&db);
    let (owner_id, owner_tokens) = bootstrap_owner_login(&app).await;
    let member_id = seed_account(
        &app,
        "member@example.test",
        PASSWORD_OLD,
        "active",
        "member",
    )
    .await;
    let member_tokens = login_tokens(&app, "member@example.test", PASSWORD_OLD).await;

    // Member role is forbidden on every account/invite admin surface.
    let member_list = send(
        &app,
        Method::GET,
        "/api/v1/accounts",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&member_list, StatusCode::FORBIDDEN, "forbidden");
    let member_create = send(
        &app,
        Method::POST,
        "/api/v1/accounts",
        member_tokens.csrf_headers(),
        Some(
            &json!({"email":"new@example.test","display_name":"New","password":PASSWORD_NEW})
                .to_string(),
        ),
        None,
    )
    .await;
    assert_error(&member_create, StatusCode::FORBIDDEN, "forbidden");
    let member_patch = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        member_tokens.csrf_headers(),
        Some(r#"{"display_name":"Hacked"}"#),
        None,
    )
    .await;
    assert_error(&member_patch, StatusCode::FORBIDDEN, "forbidden");
    let member_invite = send(
        &app,
        Method::GET,
        "/api/v1/invites",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&member_invite, StatusCode::FORBIDDEN, "forbidden");
    let member_reset = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{owner_id}/password-reset"),
        member_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_error(&member_reset, StatusCode::FORBIDDEN, "forbidden");

    // Owner creates an admin account; validation/duplicate/owner-role rules apply.
    let create_admin = send(
        &app,
        Method::POST,
        "/api/v1/accounts",
        owner_tokens.csrf_headers(),
        Some(
            &json!({
                "email":"Admin@Example.Test",
                "display_name":" Admin User ",
                "password":PASSWORD_NEW,
                "global_role":"admin",
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_eq!(create_admin.status, StatusCode::OK, "{}", create_admin.text);
    assert_eq!(create_admin.body["email"], "admin@example.test");
    assert_eq!(create_admin.body["display_name"], "Admin User");
    assert_eq!(create_admin.body["global_role"], "admin");
    assert_eq!(create_admin.body["status"], "active");
    assert_eq!(create_admin.body["revision"], 1);
    assert_eq!(
        create_admin
            .headers
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok()),
        Some("W/\"1\"")
    );
    let admin_id = Uuid::parse_str(create_admin.body["id"].as_str().expect("id")).expect("uuid");
    let admin_tokens = login_tokens(&app, "admin@example.test", PASSWORD_NEW).await;

    let duplicate = send(
        &app,
        Method::POST,
        "/api/v1/accounts",
        owner_tokens.csrf_headers(),
        Some(
            &json!({"email":"admin@example.test","display_name":"Dup","password":PASSWORD_OTHER})
                .to_string(),
        ),
        None,
    )
    .await;
    assert_error(&duplicate, StatusCode::CONFLICT, "conflict");
    let create_owner = send(
        &app,
        Method::POST,
        "/api/v1/accounts",
        owner_tokens.csrf_headers(),
        Some(&json!({"email":"owner2@example.test","display_name":"O2","password":PASSWORD_OTHER,"global_role":"owner"}).to_string()),
        None,
    )
    .await;
    assert_error(&create_owner, StatusCode::FORBIDDEN, "forbidden");
    let weak_create = send(
        &app,
        Method::POST,
        "/api/v1/accounts",
        owner_tokens.csrf_headers(),
        Some(
            &json!({"email":"weak@example.test","display_name":"Weak","password":"tiny-SECRET"})
                .to_string(),
        ),
        None,
    )
    .await;
    assert_error(
        &weak_create,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        weak_create.body["error"]["details"]["issues"][0]["path"],
        "/password"
    );
    assert!(!weak_create.text.contains("tiny-SECRET"));

    // Admin can read/create members and patch members, but not manage admins/owner or roles.
    let admin_list = send(
        &app,
        Method::GET,
        "/api/v1/accounts",
        admin_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(admin_list.status, StatusCode::OK);
    assert!(admin_list.body["items"].as_array().expect("items").len() >= 3);
    let admin_get_member = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{member_id}"),
        admin_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(admin_get_member.status, StatusCode::OK);
    assert_eq!(admin_get_member.body["email"], "member@example.test");
    let admin_create_admin = send(
        &app,
        Method::POST,
        "/api/v1/accounts",
        admin_tokens.csrf_headers(),
        Some(&json!({"email":"admin2@example.test","display_name":"Admin 2","password":PASSWORD_OTHER,"global_role":"admin"}).to_string()),
        None,
    )
    .await;
    assert_error(&admin_create_admin, StatusCode::FORBIDDEN, "forbidden");
    let admin_patch_owner = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{owner_id}"),
        admin_tokens.csrf_headers(),
        Some(r#"{"display_name":"Nope"}"#),
        None,
    )
    .await;
    assert_error(&admin_patch_owner, StatusCode::FORBIDDEN, "forbidden");
    let admin_patch_admin_self = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{admin_id}"),
        admin_tokens.csrf_headers(),
        Some(r#"{"display_name":"Nope"}"#),
        None,
    )
    .await;
    assert_error(&admin_patch_admin_self, StatusCode::FORBIDDEN, "forbidden");
    let admin_patch_member_role = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        admin_tokens.csrf_headers(),
        Some(r#"{"global_role":"admin"}"#),
        None,
    )
    .await;
    assert_error(&admin_patch_member_role, StatusCode::FORBIDDEN, "forbidden");
    let admin_reset_owner = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{owner_id}/password-reset"),
        admin_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_error(&admin_reset_owner, StatusCode::FORBIDDEN, "forbidden");
    let admin_reset_admin = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{admin_id}/password-reset"),
        admin_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_error(&admin_reset_admin, StatusCode::FORBIDDEN, "forbidden");
    let admin_reset_member = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        admin_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(
        admin_reset_member.status,
        StatusCode::OK,
        "{}",
        admin_reset_member.text
    );
    let admin_reset_token = admin_reset_member.body["token"]
        .as_str()
        .expect("admin reset token")
        .to_owned();

    // CSRF rejected on admin mutation, including wrong Origin policy.
    let missing_csrf = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.auth_headers(),
        Some(r#"{"display_name":"No Csrf"}"#),
        None,
    )
    .await;
    assert_error(&missing_csrf, StatusCode::FORBIDDEN, "csrf_failed");
    let mut bad_origin = owner_tokens.csrf_headers();
    bad_origin.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://evil.test"),
    );
    let bad_origin_response = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        bad_origin,
        Some(r#"{"display_name":"Bad Origin"}"#),
        None,
    )
    .await;
    assert_error(&bad_origin_response, StatusCode::FORBIDDEN, "csrf_failed");

    // Admin can update/disable/re-enable a member; disabling revokes sessions.
    app.clock.advance(Duration::seconds(5));
    let admin_update_member = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        admin_tokens.csrf_headers(),
        Some(r#"{"display_name":"Renamed Member"}"#),
        None,
    )
    .await;
    assert_eq!(
        admin_update_member.status,
        StatusCode::OK,
        "{}",
        admin_update_member.text
    );
    assert_eq!(admin_update_member.body["display_name"], "Renamed Member");
    let admin_disable_member = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        admin_tokens.csrf_headers(),
        Some(r#"{"status":"disabled"}"#),
        None,
    )
    .await;
    assert_eq!(
        admin_disable_member.status,
        StatusCode::OK,
        "{}",
        admin_disable_member.text
    );
    assert_eq!(admin_disable_member.body["status"], "disabled");
    let disabled_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&disabled_me, StatusCode::UNAUTHORIZED, "session_expired");
    let disabled_login = login(&app, "member@example.test", PASSWORD_OLD).await;
    assert_error(
        &disabled_login,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );
    let admin_enable_member = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        admin_tokens.csrf_headers(),
        Some(r#"{"status":"active"}"#),
        None,
    )
    .await;
    assert_eq!(
        admin_enable_member.status,
        StatusCode::OK,
        "{}",
        admin_enable_member.text
    );
    let old_session_still_revoked = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &old_session_still_revoked,
        StatusCode::UNAUTHORIZED,
        "session_expired",
    );
    let _ = login_tokens(&app, "member@example.test", PASSWORD_OLD).await;

    // Owner invariants: no self-disable, no self-demote/last owner removal, no promote to owner.
    let self_disable = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{owner_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"status":"disabled"}"#),
        None,
    )
    .await;
    assert_error(&self_disable, StatusCode::CONFLICT, "conflict");
    let self_demote = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{owner_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"global_role":"member"}"#),
        None,
    )
    .await;
    assert_error(&self_demote, StatusCode::CONFLICT, "conflict");
    let promote_member_to_owner = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"global_role":"owner"}"#),
        None,
    )
    .await;
    assert_error(&promote_member_to_owner, StatusCode::CONFLICT, "conflict");
    let promote_member_to_admin = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"global_role":"admin"}"#),
        None,
    )
    .await;
    assert_eq!(
        promote_member_to_admin.status,
        StatusCode::OK,
        "{}",
        promote_member_to_admin.text
    );
    assert_eq!(promote_member_to_admin.body["global_role"], "admin");

    // Owner demotes admin to member; the admin session is revoked on privilege change.
    let demote_admin = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{admin_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"global_role":"member"}"#),
        None,
    )
    .await;
    assert_eq!(demote_admin.status, StatusCode::OK, "{}", demote_admin.text);
    assert_eq!(demote_admin.body["global_role"], "member");
    let admin_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        admin_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&admin_me, StatusCode::UNAUTHORIZED, "session_expired");

    // Optimistic concurrency precondition (placeholder revision 1) and 404/query validation.
    let stale_revision = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"display_name":"Stale","expected_revision":2}"#),
        None,
    )
    .await;
    assert_error(&stale_revision, StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_revision.body["error"]["details"]["revision"], 1);
    let mut stale_headers = owner_tokens.csrf_headers();
    stale_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"2\""));
    let stale_if_match = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        stale_headers,
        Some(r#"{"display_name":"Stale If Match"}"#),
        None,
    )
    .await;
    assert_error(&stale_if_match, StatusCode::CONFLICT, "revision_conflict");
    let mut matching_headers = owner_tokens.csrf_headers();
    matching_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    let matching_if_match = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        matching_headers,
        Some(r#"{"display_name":"Fresh If Match"}"#),
        None,
    )
    .await;
    assert_eq!(matching_if_match.status, StatusCode::OK);
    let unknown_account = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{}", Uuid::now_v7()),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&unknown_account, StatusCode::NOT_FOUND, "not_found");
    let malformed_account = send(
        &app,
        Method::GET,
        "/api/v1/accounts/not-a-uuid",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&malformed_account, StatusCode::NOT_FOUND, "not_found");

    assert_eq!(
        count_scalar_i64(
            &app.pool,
            "SELECT count(*) FROM accounts WHERE global_role = 'owner' AND status = 'active'"
        )
        .await,
        1
    );
    let audit = audit_rows(&app.pool, None).await;
    assert!(audit.iter().any(|row| row.action == "account.created"));
    assert!(audit.iter().any(|row| row.action == "account.updated"));
    assert!(audit.iter().any(|row| row.action == "account.disabled"));
    assert!(audit.iter().any(|row| row.action == "account.enabled"));
    assert!(audit.iter().any(|row| row.action == "auth.csrf_rejected"));
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(admin_id)
        .fetch_one(&app.pool)
        .await
        .expect("admin hash");
    assert_audit_has_no_secrets(
        &audit,
        &[
            PASSWORD_OLD,
            PASSWORD_NEW,
            PASSWORD_OTHER,
            "tiny-SECRET",
            &admin_reset_token,
            &hash,
            &owner_tokens.session_token,
            &owner_tokens.csrf_token,
            &member_tokens.session_token,
            &admin_tokens.session_token,
        ],
    );
    cleanup(db).await;
}

#[tokio::test]
async fn account_list_pagination_filters_and_query_validation() {
    let Some(db) =
        migrated_test_db_or_skip("account_list_pagination_filters_and_query_validation").await
    else {
        return;
    };
    let app = standard_app(&db);
    let (_, owner_tokens) = bootstrap_owner_login(&app).await;
    app.clock.advance(Duration::seconds(1));
    seed_account(
        &app,
        "alpha@example.test",
        PASSWORD_OTHER,
        "active",
        "member",
    )
    .await;
    app.clock.advance(Duration::seconds(1));
    seed_account(
        &app,
        "beta-needle@example.test",
        PASSWORD_OTHER,
        "disabled",
        "member",
    )
    .await;
    app.clock.advance(Duration::seconds(1));
    seed_account(
        &app,
        "gamma@example.test",
        PASSWORD_OTHER,
        "active",
        "admin",
    )
    .await;

    let first = send(
        &app,
        Method::GET,
        "/api/v1/accounts?limit=2",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.body["items"].as_array().expect("items").len(), 2);
    assert_eq!(first.body["has_more"], true);
    let cursor = first.body["next_cursor"]
        .as_str()
        .expect("next_cursor")
        .to_owned();
    let second = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts?limit=2&cursor={cursor}"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["items"].as_array().expect("items").len(), 2);
    assert_eq!(second.body["has_more"], false);
    assert!(second.body.get("next_cursor").is_none());
    let first_ids: Vec<&str> = first.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["id"].as_str().expect("id"))
        .collect();
    let second_ids: Vec<&str> = second.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["id"].as_str().expect("id"))
        .collect();
    assert!(first_ids.iter().all(|id| !second_ids.contains(id)));

    let filtered = send(
        &app,
        Method::GET,
        "/api/v1/accounts?status=disabled&global_role=member&q=NEEDLE",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK);
    let items = filtered.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["email"], "beta-needle@example.test");

    let mismatched_cursor = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts?limit=2&status=active&cursor={cursor}"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &mismatched_cursor,
        StatusCode::BAD_REQUEST,
        "invalid_cursor",
    );
    let bad_cursor = send(
        &app,
        Method::GET,
        "/api/v1/accounts?cursor=not-a-cursor",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&bad_cursor, StatusCode::BAD_REQUEST, "invalid_cursor");
    let bad_limit = send(
        &app,
        Method::GET,
        "/api/v1/accounts?limit=0",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &bad_limit,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let unknown_query = send(
        &app,
        Method::GET,
        "/api/v1/accounts?unknown=1",
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&unknown_query, StatusCode::BAD_REQUEST, "malformed_request");
    cleanup(db).await;
}

#[tokio::test]
async fn admin_password_reset_lifecycle_single_use_and_session_revocation() {
    let Some(db) = migrated_test_db_or_skip(
        "admin_password_reset_lifecycle_single_use_and_session_revocation",
    )
    .await
    else {
        return;
    };
    let app = standard_app(&db);
    let (owner_id, owner_tokens) = bootstrap_owner_login(&app).await;
    let member_id = seed_account(
        &app,
        "member@example.test",
        PASSWORD_OLD,
        "active",
        "member",
    )
    .await;
    let member_tokens = login_tokens(&app, "member@example.test", PASSWORD_OLD).await;

    let first_issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(first_issue.status, StatusCode::OK, "{}", first_issue.text);
    let first_token = first_issue.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    assert_eq!(first_token.len(), 43);
    assert_eq!(
        first_issue.body["reset_url"],
        format!("{PUBLIC_URL}/reset/{first_token}")
    );
    assert_eq!(first_issue.body["password_reset"]["status"], "pending");
    assert_eq!(
        first_issue.body["password_reset"]["account_id"],
        member_id.to_string()
    );
    assert_eq!(
        first_issue.body["password_reset"]["created_by"],
        owner_id.to_string()
    );
    assert_eq!(
        first_issue.body["password_reset"]["expires_at"],
        "2027-01-15T08:30:00.000Z"
    );
    let first_reset_id = Uuid::parse_str(
        first_issue.body["password_reset"]["id"]
            .as_str()
            .expect("id"),
    )
    .expect("uuid");
    let first_hash: String =
        sqlx::query_scalar("SELECT token_hash FROM password_resets WHERE id = $1")
            .bind(first_reset_id)
            .fetch_one(&app.pool)
            .await
            .expect("reset hash");
    assert_eq!(first_hash, hash_secret(&first_token));
    assert_ne!(first_hash, first_token);

    // A second outstanding reset for the same account; both listed without token material.
    let second_issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some(r#"{"expires_in_ms":60000}"#),
        None,
    )
    .await;
    assert_eq!(second_issue.status, StatusCode::OK, "{}", second_issue.text);
    let second_token = second_issue.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let second_reset_id = Uuid::parse_str(
        second_issue.body["password_reset"]["id"]
            .as_str()
            .expect("id"),
    )
    .expect("uuid");
    let list_resets = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{member_id}/password-resets"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(list_resets.status, StatusCode::OK, "{}", list_resets.text);
    assert_eq!(
        list_resets.body["items"].as_array().expect("items").len(),
        2
    );
    assert!(!list_resets.text.contains(&first_token));
    assert!(!list_resets.text.contains(&second_token));
    assert!(!list_resets.text.contains(&first_hash));
    let resets_page_one = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{member_id}/password-resets?limit=1"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(
        resets_page_one.status,
        StatusCode::OK,
        "{}",
        resets_page_one.text
    );
    assert_eq!(
        resets_page_one.body["items"]
            .as_array()
            .expect("items")
            .len(),
        1
    );
    assert_eq!(resets_page_one.body["has_more"], true);
    let reset_cursor = resets_page_one.body["next_cursor"]
        .as_str()
        .expect("cursor")
        .to_owned();
    let resets_page_two = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{member_id}/password-resets?limit=1&cursor={reset_cursor}"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(
        resets_page_two.status,
        StatusCode::OK,
        "{}",
        resets_page_two.text
    );
    assert_eq!(
        resets_page_two.body["items"]
            .as_array()
            .expect("items")
            .len(),
        1
    );
    assert_eq!(resets_page_two.body["has_more"], false);
    let bad_reset_cursor = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{member_id}/password-resets?cursor=bad-cursor"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&bad_reset_cursor, StatusCode::BAD_REQUEST, "invalid_cursor");

    let reset_requested_audit = audit_rows(&app.pool, Some("password_reset.requested")).await;
    assert_eq!(reset_requested_audit.len(), 2);
    assert_audit_has_no_secrets(
        &reset_requested_audit,
        &[&first_token, &second_token, &first_hash, PASSWORD_OLD],
    );

    // Weak new password rejected without consuming the token.
    let weak = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":first_token,"new_password":"tiny-SECRET"}).to_string()),
        None,
    )
    .await;
    assert_error(&weak, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        weak.body["error"]["details"]["issues"][0]["path"],
        "/new_password"
    );
    assert!(!weak.text.contains("tiny-SECRET"));
    assert!(!weak.text.contains(&first_token));

    // Wrong token rejected generically.
    let wrong = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(
            &json!({"token":"TEST_wrong_reset_token_never_echoed","new_password":PASSWORD_NEW})
                .to_string(),
        ),
        None,
    )
    .await;
    assert_error(
        &wrong,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert!(!wrong.text.contains("TEST_wrong_reset_token_never_echoed"));

    // Valid redemption updates the hash, revokes all sessions and other outstanding tokens.
    let reset = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":first_token,"new_password":PASSWORD_NEW}).to_string()),
        None,
    )
    .await;
    assert_eq!(reset.status, StatusCode::OK, "{}", reset.text);
    assert_eq!(reset.body["ok"], true);
    assert_eq!(reset.set_cookie_count(), 0);
    assert!(!reset.text.contains(&first_token));
    assert!(!reset.text.contains(PASSWORD_NEW));

    let used_row = sqlx::query("SELECT used_at, revoked_at FROM password_resets WHERE id = $1")
        .bind(first_reset_id)
        .fetch_one(&app.pool)
        .await
        .expect("used reset row");
    assert_eq!(
        used_row
            .try_get::<Option<OffsetDateTime>, _>("used_at")
            .expect("used_at"),
        Some(fixed_start())
    );
    let other_row = sqlx::query("SELECT revoked_at, used_at FROM password_resets WHERE id = $1")
        .bind(second_reset_id)
        .fetch_one(&app.pool)
        .await
        .expect("other reset row");
    assert!(
        other_row
            .try_get::<Option<OffsetDateTime>, _>("revoked_at")
            .expect("revoked")
            .is_some()
    );
    assert!(
        other_row
            .try_get::<Option<OffsetDateTime>, _>("used_at")
            .expect("used")
            .is_none()
    );

    let new_hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(member_id)
        .fetch_one(&app.pool)
        .await
        .expect("new hash");
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_NEW, &new_hash)
            .expect("verify")
            .verified
    );
    assert!(
        !app.auth()
            .password_hasher()
            .verify(PASSWORD_OLD, &new_hash)
            .expect("verify")
            .verified
    );

    let old_session_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&old_session_me, StatusCode::UNAUTHORIZED, "session_expired");
    let old_login = login(&app, "member@example.test", PASSWORD_OLD).await;
    assert_error(&old_login, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let new_tokens = login_tokens(&app, "member@example.test", PASSWORD_NEW).await;

    // Reusing the used token or the revoked parallel token fails without affecting the new session.
    let reuse = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":first_token,"new_password":PASSWORD_OTHER}).to_string()),
        None,
    )
    .await;
    assert_error(
        &reuse,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let revoked_use = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":second_token,"new_password":PASSWORD_OTHER}).to_string()),
        None,
    )
    .await;
    assert_error(
        &revoked_use,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let still_active = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        new_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(still_active.status, StatusCode::OK);

    // Admin revoke flow: issue then revoke; used reset cannot be revoked; idempotent revocation.
    let third_issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(third_issue.status, StatusCode::OK);
    let third_token = third_issue.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let third_id = third_issue.body["password_reset"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let revoke = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/accounts/{member_id}/password-resets/{third_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(revoke.status, StatusCode::OK, "{}", revoke.text);
    assert_eq!(revoke.body["status"], "revoked");
    assert!(!revoke.text.contains(&third_token));
    let revoke_again = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/accounts/{member_id}/password-resets/{third_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(revoke_again.status, StatusCode::OK);
    let revoked_consume = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":third_token,"new_password":PASSWORD_OTHER}).to_string()),
        None,
    )
    .await;
    assert_error(
        &revoked_consume,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let revoke_used = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/accounts/{member_id}/password-resets/{first_reset_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_error(&revoke_used, StatusCode::CONFLICT, "conflict");

    let completed_audit = audit_rows(&app.pool, Some("password_reset.completed")).await;
    assert!(
        completed_audit
            .iter()
            .any(|row| row.outcome == AuditOutcome::Success)
    );
    let all_audit = audit_rows(&app.pool, None).await;
    assert_audit_has_no_secrets(
        &all_audit,
        &[
            &first_token,
            &second_token,
            &third_token,
            PASSWORD_OLD,
            PASSWORD_NEW,
            PASSWORD_OTHER,
            &first_hash,
            &new_hash,
            &member_tokens.session_token,
            &new_tokens.session_token,
            &owner_tokens.session_token,
        ],
    );
    cleanup(db).await;
}

#[tokio::test]
async fn password_reset_expiry_and_concurrent_redemption_race() {
    let Some(db) =
        migrated_test_db_or_skip("password_reset_expiry_and_concurrent_redemption_race").await
    else {
        return;
    };
    let app = standard_app(&db);
    let (_, owner_tokens) = bootstrap_owner_login(&app).await;
    let member_id = seed_account(
        &app,
        "race-reset@example.test",
        PASSWORD_OLD,
        "active",
        "member",
    )
    .await;

    let expiring = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some(r#"{"expires_in_ms":1000}"#),
        None,
    )
    .await;
    assert_eq!(expiring.status, StatusCode::OK);
    let exp_token = expiring.body["token"].as_str().expect("token").to_owned();
    app.clock.advance(Duration::milliseconds(1001));
    let expired_consume = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":exp_token,"new_password":PASSWORD_NEW}).to_string()),
        None,
    )
    .await;
    assert_error(
        &expired_consume,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let exp_id = expiring.body["password_reset"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let expired_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/accounts/{member_id}/password-resets"),
        owner_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(expired_list.body["items"][0]["status"], "expired");
    let revoke_expired = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/accounts/{member_id}/password-resets/{exp_id}"),
        owner_tokens.csrf_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(revoke_expired.status, StatusCode::OK);

    let race_issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(race_issue.status, StatusCode::OK);
    let race_token = race_issue.body["token"].as_str().expect("token").to_owned();

    let router = app.router.clone();
    let candidates: Vec<String> = (0..4)
        .map(|index| format!("TEST_RacePassword!Value{index}"))
        .collect();
    let mut handles = Vec::new();
    for candidate in &candidates {
        let router = router.clone();
        let body = json!({"token":race_token,"new_password":candidate}).to_string();
        let request = build_request(
            Method::POST,
            "/api/v1/auth/password/reset",
            HeaderMap::new(),
            Some(&body),
            None,
        );
        handles.push(tokio::spawn(
            async move { send_router(router, request).await },
        ));
    }
    let mut winners = Vec::new();
    let mut failures = 0;
    for (index, handle) in handles.into_iter().enumerate() {
        let response = handle.await.expect("join reset task");
        if response.status == StatusCode::OK {
            winners.push(index);
        } else {
            assert_eq!(
                response.status,
                StatusCode::UNPROCESSABLE_ENTITY,
                "{}",
                response.text
            );
            failures += 1;
        }
    }
    assert_eq!(winners.len(), 1);
    assert_eq!(failures, 3);
    let winner_password = &candidates[winners[0]];
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(member_id)
        .fetch_one(&app.pool)
        .await
        .expect("hash");
    assert!(
        app.auth()
            .password_hasher()
            .verify(winner_password, &hash)
            .expect("verify")
            .verified
    );
    login_tokens(&app, "race-reset@example.test", winner_password).await;
    let audit = audit_rows(&app.pool, Some("password_reset.completed")).await;
    assert_eq!(
        audit
            .iter()
            .filter(|row| row.outcome == AuditOutcome::Success)
            .count(),
        1
    );
    assert!(
        audit
            .iter()
            .filter(|row| row.outcome == AuditOutcome::Failure)
            .count()
            >= 3
    );
    assert_audit_has_no_secrets(&audit, &[&race_token, &exp_token, PASSWORD_NEW, &hash]);
    let _ = PASSWORD_OTHER;
    cleanup(db).await;
}

#[tokio::test]
async fn forgot_password_enumeration_safe_creates_hashed_reset_for_active_only() {
    let Some(db) = migrated_test_db_or_skip(
        "forgot_password_enumeration_safe_creates_hashed_reset_for_active_only",
    )
    .await
    else {
        return;
    };
    let app = standard_app(&db);
    let (_, _owner_tokens) = bootstrap_owner_login(&app).await;
    let active_id = seed_account(
        &app,
        "active@example.test",
        PASSWORD_OLD,
        "active",
        "member",
    )
    .await;
    let disabled_id = seed_account(
        &app,
        "disabled@example.test",
        PASSWORD_OLD,
        "disabled",
        "member",
    )
    .await;

    let known = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"Active@Example.Test"}"#),
        None,
    )
    .await;
    let unknown = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"nobody@example.test"}"#),
        None,
    )
    .await;
    let disabled = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"disabled@example.test"}"#),
        None,
    )
    .await;
    for response in [&known, &unknown, &disabled] {
        assert_eq!(response.status, StatusCode::ACCEPTED, "{}", response.text);
        assert_eq!(response.body, json!({"accepted": true}));
        assert_eq!(response.set_cookie_count(), 0);
        assert_eq!(
            response
                .headers
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        assert!(!response.text.contains("token"));
        assert!(!response.text.contains("reset"));
    }
    assert_eq!(known.body, unknown.body);
    assert_eq!(known.body, disabled.body);

    let active_resets: i64 =
        sqlx::query_scalar("SELECT count(*) FROM password_resets WHERE account_id = $1")
            .bind(active_id)
            .fetch_one(&app.pool)
            .await
            .expect("active reset count");
    assert_eq!(active_resets, 1);
    let reset_row = sqlx::query(
        "SELECT token_hash, requested_by, created_by, expires_at FROM password_resets WHERE account_id = $1",
    )
    .bind(active_id)
    .fetch_one(&app.pool)
    .await
    .expect("reset row");
    let token_hash: String = reset_row.try_get("token_hash").expect("token_hash");
    assert_eq!(token_hash.len(), 64);
    assert!(!token_hash.contains("TEST_"));
    assert_eq!(
        reset_row
            .try_get::<Option<Uuid>, _>("requested_by")
            .expect("requested_by"),
        Some(active_id)
    );
    assert!(
        reset_row
            .try_get::<Option<Uuid>, _>("created_by")
            .expect("created_by")
            .is_none()
    );
    assert_eq!(
        reset_row
            .try_get::<OffsetDateTime, _>("expires_at")
            .expect("expires_at"),
        fixed_start() + Duration::minutes(30)
    );
    assert_eq!(
        count_scalar_i64(&app.pool, "SELECT count(*) FROM password_resets").await,
        1
    );
    let disabled_resets: i64 =
        sqlx::query_scalar("SELECT count(*) FROM password_resets WHERE account_id = $1")
            .bind(disabled_id)
            .fetch_one(&app.pool)
            .await
            .expect("disabled reset count");
    assert_eq!(disabled_resets, 0);

    let audit = audit_rows(&app.pool, Some("password_reset.requested")).await;
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].actor_type, AuditActorType::Anonymous);
    assert_eq!(audit[0].actor_account_id, Some(active_id));
    assert_eq!(audit[0].metadata["source"], "self_service");
    assert_audit_has_no_secrets(&audit, &[PASSWORD_OLD, &token_hash]);

    let invalid = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"not-an-email"}"#),
        None,
    )
    .await;
    assert_error(
        &invalid,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    cleanup(db).await;
}

#[tokio::test]
async fn public_flows_rate_limit_and_audit_with_injected_clock() {
    let Some(db) =
        migrated_test_db_or_skip("public_flows_rate_limit_and_audit_with_injected_clock").await
    else {
        return;
    };
    let app = standard_app(&db);
    let (_, _owner_tokens) = bootstrap_owner_login(&app).await;
    let peer_accept: SocketAddr = "203.0.113.10:40000".parse().expect("peer");
    let peer_forgot: SocketAddr = "203.0.113.11:40000".parse().expect("peer");
    let peer_reset: SocketAddr = "203.0.113.12:40000".parse().expect("peer");

    // Invite acceptance: 10 failures allowed, 11th gets 429 + Retry-After + audit.
    for _ in 0..10 {
        let response = send(
            &app,
            Method::POST,
            "/api/v1/auth/invite/accept",
            HeaderMap::new(),
            Some(
                &json!({
                    "token": "TEST_bad_invite_token_value",
                    "display_name": "Invitee",
                    "password": PASSWORD_NEW,
                })
                .to_string(),
            ),
            Some(peer_accept),
        )
        .await;
        assert_error(
            &response,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }
    let limited_accept = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(
            &json!({
                "token": "TEST_bad_invite_token_value",
                "display_name": "Invitee",
                "password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        Some(peer_accept),
    )
    .await;
    assert_error(
        &limited_accept,
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
    );
    assert!(
        limited_accept.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .expect("retry")
            > 0
    );
    let retry_after = limited_accept
        .headers
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .expect("Retry-After header");
    assert!(retry_after.parse::<u64>().expect("seconds") >= 1);

    // Forgot password: 10 requests allowed (generic 202), 11th rate limited.
    for _ in 0..10 {
        let response = send(
            &app,
            Method::POST,
            "/api/v1/auth/password/forgot",
            HeaderMap::new(),
            Some(r#"{"email":"rl@example.test"}"#),
            Some(peer_forgot),
        )
        .await;
        assert_eq!(response.status, StatusCode::ACCEPTED, "{}", response.text);
    }
    let limited_forgot = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"rl@example.test"}"#),
        Some(peer_forgot),
    )
    .await;
    assert_error(
        &limited_forgot,
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
    );
    assert!(
        limited_forgot.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .expect("retry")
            > 0
    );

    // Reset redemption: 10 invalid token failures allowed, 11th rate limited.
    for index in 0..10 {
        let response = send(
            &app,
            Method::POST,
            "/api/v1/auth/password/reset",
            HeaderMap::new(),
            Some(
                &json!({
                    "token": format!("TEST_bad_reset_token_value_{index}"),
                    "new_password": PASSWORD_NEW,
                })
                .to_string(),
            ),
            Some(peer_reset),
        )
        .await;
        assert_error(
            &response,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }
    let limited_reset = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(
            &json!({
                "token": "TEST_bad_reset_token_value_final",
                "new_password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        Some(peer_reset),
    )
    .await;
    assert_error(
        &limited_reset,
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
    );
    assert!(
        limited_reset.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .expect("retry")
            > 0
    );

    let rate_audit = audit_rows(&app.pool, Some("auth.rate_limited")).await;
    assert_eq!(rate_audit.len(), 3);
    for row in &rate_audit {
        assert_eq!(row.outcome, AuditOutcome::Denied);
        assert!(row.metadata["scope"].is_string());
        assert!(row.metadata["retry_after_ms"].as_u64().expect("retry") > 0);
    }
    let scopes: Vec<&str> = rate_audit
        .iter()
        .filter_map(|row| row.metadata["scope"].as_str())
        .collect();
    assert!(scopes.contains(&"invite_accept"));
    assert!(scopes.contains(&"password_forgot"));
    assert!(scopes.contains(&"password_reset"));

    // Advancing the injected clock past the 15-minute window clears all three limits.
    app.clock.advance(Duration::minutes(15));
    let after_window_accept = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(
            &json!({
                "token": "TEST_bad_invite_token_value",
                "display_name": "Invitee",
                "password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        Some(peer_accept),
    )
    .await;
    assert_error(
        &after_window_accept,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let after_window_forgot = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"rl@example.test"}"#),
        Some(peer_forgot),
    )
    .await;
    assert_eq!(after_window_forgot.status, StatusCode::ACCEPTED);
    let after_window_reset = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(
            &json!({
                "token": "TEST_bad_reset_token_value_after",
                "new_password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        Some(peer_reset),
    )
    .await;
    assert_error(
        &after_window_reset,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    cleanup(db).await;
}

#[tokio::test]
async fn disabled_account_blocks_reset_login_and_disable_revokes_sessions_and_tokens() {
    let Some(db) = migrated_test_db_or_skip(
        "disabled_account_blocks_reset_login_and_disable_revokes_sessions_and_tokens",
    )
    .await
    else {
        return;
    };
    let app = standard_app(&db);
    let (_, owner_tokens) = bootstrap_owner_login(&app).await;
    let member_id = seed_account(
        &app,
        "disabled@example.test",
        PASSWORD_OLD,
        "active",
        "member",
    )
    .await;
    let member_tokens = login_tokens(&app, "disabled@example.test", PASSWORD_OLD).await;
    let issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(issue.status, StatusCode::OK, "{}", issue.text);
    let reset_token = issue.body["token"].as_str().expect("token").to_owned();
    let reset_id =
        Uuid::parse_str(issue.body["password_reset"]["id"].as_str().expect("id")).expect("uuid");

    let disable = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"status":"disabled"}"#),
        None,
    )
    .await;
    assert_eq!(disable.status, StatusCode::OK, "{}", disable.text);
    assert_eq!(disable.body["status"], "disabled");
    let revoked_row = sqlx::query("SELECT revoked_at FROM password_resets WHERE id = $1")
        .bind(reset_id)
        .fetch_one(&app.pool)
        .await
        .expect("reset row");
    assert!(
        revoked_row
            .try_get::<Option<OffsetDateTime>, _>("revoked_at")
            .expect("revoked_at")
            .is_some()
    );

    let revoked_session = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &revoked_session,
        StatusCode::UNAUTHORIZED,
        "session_expired",
    );
    let disabled_login = login(&app, "disabled@example.test", PASSWORD_OLD).await;
    assert_error(
        &disabled_login,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );

    let consume_after_disable = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":reset_token,"new_password":PASSWORD_NEW}).to_string()),
        None,
    )
    .await;
    assert_error(
        &consume_after_disable,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let disabled_forgot = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        HeaderMap::new(),
        Some(r#"{"email":"disabled@example.test"}"#),
        None,
    )
    .await;
    assert_eq!(disabled_forgot.status, StatusCode::ACCEPTED);
    let disabled_issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_error(&disabled_issue, StatusCode::CONFLICT, "conflict");

    let hash_unchanged: String =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(member_id)
            .fetch_one(&app.pool)
            .await
            .expect("hash");
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_OLD, &hash_unchanged)
            .expect("verify")
            .verified
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT status FROM accounts WHERE id = $1")
            .bind(member_id)
            .fetch_one(&app.pool)
            .await
            .expect("status"),
        "disabled"
    );

    let enable = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"status":"active"}"#),
        None,
    )
    .await;
    assert_eq!(enable.status, StatusCode::OK, "{}", enable.text);
    assert_eq!(enable.body["status"], "active");
    let old_session = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&old_session, StatusCode::UNAUTHORIZED, "session_expired");
    let _login_again = login_tokens(&app, "disabled@example.test", PASSWORD_OLD).await;
    cleanup(db).await;
}

#[tokio::test]
async fn clean_db_acceptance_smoke_persists_state_and_redacts_all_audit() {
    let Some(db) =
        migrated_test_db_or_skip("clean_db_acceptance_smoke_persists_state_and_redacts_all_audit")
            .await
    else {
        return;
    };
    let app = standard_app(&db);
    let owner = bootstrap(&app, "owner@example.test", "Owner", PASSWORD_OLD)
        .await
        .expect("bootstrap");
    let owner_tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD).await;
    let owner_session = owner_tokens.session_token.clone();
    let owner_csrf = owner_tokens.csrf_token.clone();

    let invite = send(
        &app,
        Method::POST,
        "/api/v1/invites",
        owner_tokens.csrf_headers(),
        Some(r#"{"email":"smoke@example.test"}"#),
        None,
    )
    .await;
    assert_eq!(invite.status, StatusCode::OK);
    let invite_token = invite.body["token"]
        .as_str()
        .expect("invite token")
        .to_owned();
    let accept = send(
        &app,
        Method::POST,
        "/api/v1/auth/invite/accept",
        HeaderMap::new(),
        Some(
            &json!({"token":invite_token,"display_name":"Smoke User","password":PASSWORD_NEW})
                .to_string(),
        ),
        None,
    )
    .await;
    assert_eq!(accept.status, StatusCode::OK, "{}", accept.text);
    let member_id =
        Uuid::parse_str(accept.body["account"]["id"].as_str().expect("id")).expect("uuid");
    let member_tokens = login_tokens(&app, "smoke@example.test", PASSWORD_NEW).await;
    let member_session = member_tokens.session_token.clone();
    let member_csrf = member_tokens.csrf_token.clone();

    let reset_issue = send(
        &app,
        Method::POST,
        &format!("/api/v1/accounts/{member_id}/password-reset"),
        owner_tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(reset_issue.status, StatusCode::OK);
    let reset_token = reset_issue.body["token"]
        .as_str()
        .expect("reset token")
        .to_owned();
    let reset = send(
        &app,
        Method::POST,
        "/api/v1/auth/password/reset",
        HeaderMap::new(),
        Some(&json!({"token":reset_token,"new_password":PASSWORD_OTHER}).to_string()),
        None,
    )
    .await;
    assert_eq!(reset.status, StatusCode::OK);
    assert_eq!(reset.body["ok"], true);
    let disabled_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        member_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&disabled_me, StatusCode::UNAUTHORIZED, "session_expired");

    let member_login = login_tokens(&app, "smoke@example.test", PASSWORD_OTHER).await;
    let member_login_session = member_login.session_token.clone();
    let member_login_csrf = member_login.csrf_token.clone();
    let disable = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/accounts/{member_id}"),
        owner_tokens.csrf_headers(),
        Some(r#"{"status":"disabled"}"#),
        None,
    )
    .await;
    assert_eq!(disable.status, StatusCode::OK);
    let disabled_login = login(&app, "smoke@example.test", PASSWORD_OTHER).await;
    assert_error(
        &disabled_login,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );
    assert_eq!(owner.global_role, GlobalRole::Owner);

    let audit = audit_rows(&app.pool, None).await;
    for action in [
        "account.owner_bootstrapped",
        "auth.login.succeeded",
        "invite.created",
        "invite.accepted",
        "account.created",
        "password_reset.requested",
        "password_reset.completed",
        "account.disabled",
    ] {
        assert!(
            audit.iter().any(|row| row.action == action),
            "missing audit action {action}"
        );
    }
    let stored_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(member_id)
            .fetch_one(&app.pool)
            .await
            .expect("stored hash");
    let secrets = [
        PASSWORD_OLD,
        PASSWORD_NEW,
        PASSWORD_OTHER,
        &invite_token,
        &reset_token,
        &owner_session,
        &owner_csrf,
        &member_session,
        &member_csrf,
        &member_login_session,
        &member_login_csrf,
        &stored_hash,
    ];
    assert_audit_has_no_secrets(&audit, &secrets);
    assert_audit_table_has_no_secrets(&app.pool, &secrets).await;

    let sessions = SessionRepository::new(app.pool.clone());
    let remaining = sessions
        .find_active_by_token(
            &member_login_session,
            app.clock.current(),
            Duration::days(7),
        )
        .await
        .expect("session lookup");
    assert!(remaining.is_none());
    cleanup(db).await;
}
