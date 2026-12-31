//! P1-02 real-PostgreSQL authentication tests: session repository, HTTP login/logout/me/password
//! change, cookies, CSRF, rate limiting, audit persistence and secret redaction.
//!
//! These tests use the isolated database fixture from `tests/support/db.rs` and skip cleanly when
//! no PostgreSQL URL is configured locally. CI runs them against PostgreSQL 17.

#![allow(clippy::too_many_lines)]

mod support;

use std::net::SocketAddr;
use std::sync::Arc;

use atrium_server::AppState;
use atrium_server::audit::{AuditActorType, AuditEventRow, AuditQuery, AuditRepository};
use atrium_server::auth::{
    Argon2Config, AuthConfig, ManualClock, NewSession, PasswordHasher, SessionRepository,
    hash_secret,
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

struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    text: String,
}

impl TestResponse {
    fn request_id(&self) -> Uuid {
        let header_value = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id header");
        Uuid::parse_str(header_value).expect("request id uuid")
    }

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

async fn send(
    app: &TestApp,
    method: Method,
    uri: &str,
    mut headers: HeaderMap,
    body: Option<&str>,
    peer: Option<SocketAddr>,
) -> TestResponse {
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
    let response = app
        .router
        .clone()
        .oneshot(request)
        .await
        .expect("infallible response");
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

struct LoginTokens {
    session_token: String,
    csrf_token: String,
    session_set_cookie: String,
    csrf_set_cookie: String,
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

    fn session_only_headers(&self) -> HeaderMap {
        header_map(&[("cookie", &format!("atrium_session={}", self.session_token))])
    }
}

fn extract_tokens(response: &TestResponse) -> LoginTokens {
    assert_eq!(
        response.status,
        StatusCode::OK,
        "login failed: {}",
        response.text
    );
    let (session_token, session_set_cookie) = response
        .set_cookie("atrium_session")
        .expect("atrium_session Set-Cookie");
    let (csrf_cookie, csrf_set_cookie) = response
        .set_cookie("atrium_csrf")
        .expect("atrium_csrf Set-Cookie");
    let csrf_body = response.body["csrf_token"]
        .as_str()
        .expect("csrf_token in response body");
    assert_eq!(csrf_cookie, csrf_body);
    assert_eq!(session_token.len(), 43);
    assert_eq!(csrf_cookie.len(), 43);
    assert!(!response.text.contains(&session_token));
    LoginTokens {
        session_token,
        csrf_token: csrf_cookie,
        session_set_cookie,
        csrf_set_cookie,
    }
}

fn login_body(email: &str, password: &str) -> String {
    json!({ "email": email, "password": password }).to_string()
}

async fn login(
    app: &TestApp,
    email: &str,
    password: &str,
    headers: HeaderMap,
    peer: Option<SocketAddr>,
) -> TestResponse {
    let body = login_body(email, password);
    send(
        app,
        Method::POST,
        "/api/v1/auth/login",
        headers,
        Some(&body),
        peer,
    )
    .await
}

async fn login_tokens(
    app: &TestApp,
    email: &str,
    password: &str,
    peer: Option<SocketAddr>,
) -> LoginTokens {
    let response = login(app, email, password, HeaderMap::new(), peer).await;
    extract_tokens(&response)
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
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, status, global_role) \
         VALUES ($1, $2, 'Test User', $3, $4, $5)",
    )
    .bind(id)
    .bind(email)
    .bind(password_hash)
    .bind(status)
    .bind(global_role)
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

struct StoredSession {
    id: Uuid,
    token_hash: String,
    csrf_token_hash: String,
    expires_at: OffsetDateTime,
    last_seen_at: OffsetDateTime,
    revoked_at: Option<OffsetDateTime>,
    ip_address: Option<String>,
    user_agent: Option<String>,
}

async fn stored_session_by_token(pool: &PgPool, token: &str) -> Option<StoredSession> {
    let token_hash = hash_secret(token);
    let row = sqlx::query(
        "SELECT id, token_hash, csrf_token_hash, expires_at, last_seen_at, revoked_at, \
         ip_address, user_agent FROM sessions WHERE token_hash = $1",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await
    .expect("query session")?;
    Some(StoredSession {
        id: row.try_get("id").expect("id"),
        token_hash: row.try_get("token_hash").expect("token_hash"),
        csrf_token_hash: row.try_get("csrf_token_hash").expect("csrf_token_hash"),
        expires_at: row.try_get("expires_at").expect("expires_at"),
        last_seen_at: row.try_get("last_seen_at").expect("last_seen_at"),
        revoked_at: row.try_get("revoked_at").expect("revoked_at"),
        ip_address: row.try_get("ip_address").expect("ip_address"),
        user_agent: row.try_get("user_agent").expect("user_agent"),
    })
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
        for secret in secrets {
            assert!(
                !serialized.contains(secret),
                "audit row {} leaked a secret",
                row.action
            );
        }
    }
}

#[tokio::test]
async fn login_me_logout_flow_persists_hashes_cookies_and_audit() {
    let Some(db) =
        migrated_test_db_or_skip("login_me_logout_flow_persists_hashes_cookies_and_audit").await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    let account_id =
        seed_account(&app, "Owner@Example.Test", PASSWORD_OLD, "active", "owner").await;
    let peer: SocketAddr = "203.0.113.7:50000".parse().expect("peer address");
    let incoming_request_id = Uuid::now_v7();
    let headers = header_map(&[
        ("user-agent", "AtriumTest/1.0"),
        ("x-request-id", &incoming_request_id.to_string()),
    ]);
    let response = login(
        &app,
        "Owner@Example.Test",
        PASSWORD_OLD,
        headers,
        Some(peer),
    )
    .await;
    let tokens = extract_tokens(&response);

    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.body["account"]["id"], account_id.to_string());
    assert_eq!(response.body["account"]["email"], "Owner@Example.Test");
    assert_eq!(response.body["account"]["global_role"], "owner");
    assert_eq!(response.body["account"]["status"], "active");
    assert_eq!(response.body["principal"]["kind"], "session");
    assert_eq!(
        response.body["principal"]["account_id"],
        account_id.to_string()
    );
    assert_eq!(response.body["principal"]["read_only"], false);
    assert_eq!(response.body["principal"]["scopes"], json!([]));
    let server_time = response.body["server_time"].as_str().expect("server_time");
    assert_eq!(server_time, "2027-01-15T08:00:00.000Z");
    assert_eq!(response.request_id(), incoming_request_id);

    assert!(tokens.session_set_cookie.contains("HttpOnly"));
    assert!(tokens.session_set_cookie.contains("Secure"));
    assert!(tokens.session_set_cookie.contains("SameSite=Lax"));
    assert!(tokens.session_set_cookie.contains("Path=/"));
    assert!(!tokens.session_set_cookie.contains("HttpOnly=;"));
    assert!(!tokens.session_set_cookie.contains("Domain="));
    assert!(!tokens.csrf_set_cookie.contains("HttpOnly"));
    assert!(tokens.csrf_set_cookie.contains("Secure"));
    assert!(tokens.csrf_set_cookie.contains("SameSite=Lax"));
    assert!(tokens.csrf_set_cookie.contains("Path=/"));

    let stored = stored_session_by_token(&app.pool, &tokens.session_token)
        .await
        .expect("stored session");
    assert_eq!(
        stored.id.to_string(),
        response.body["session_id"].as_str().expect("session_id")
    );
    assert_eq!(stored.token_hash, hash_secret(&tokens.session_token));
    assert_ne!(stored.token_hash, tokens.session_token);
    assert_eq!(stored.csrf_token_hash, hash_secret(&tokens.csrf_token));
    assert_ne!(stored.csrf_token_hash, tokens.csrf_token);
    assert_eq!(stored.expires_at, fixed_start() + Duration::days(7));
    assert_eq!(stored.last_seen_at, fixed_start());
    assert!(stored.revoked_at.is_none());
    assert_eq!(stored.ip_address.as_deref(), Some("203.0.113.7"));
    assert_eq!(stored.user_agent.as_deref(), Some("AtriumTest/1.0"));

    let password_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
            .bind(account_id)
            .fetch_one(&app.pool)
            .await
            .expect("password hash");
    assert!(password_hash.starts_with("$argon2id$v=19$"));
    assert_ne!(password_hash, PASSWORD_OLD);

    let login_audit = audit_rows(&app.pool, Some("auth.login.succeeded")).await;
    assert_eq!(login_audit.len(), 1);
    let login_row = &login_audit[0];
    assert_eq!(login_row.actor_type, AuditActorType::User);
    assert_eq!(login_row.actor_account_id, Some(account_id));
    assert_eq!(login_row.target_type.as_deref(), Some("account"));
    assert_eq!(login_row.target_id, Some(account_id));
    assert_eq!(login_row.request_id, Some(incoming_request_id));
    assert_eq!(login_row.metadata["session_id"], stored.id.to_string());
    assert_audit_has_no_secrets(
        &login_audit,
        &[PASSWORD_OLD, &tokens.session_token, &tokens.csrf_token],
    );

    app.clock.advance(Duration::seconds(10));
    let me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["account"]["id"], account_id.to_string());
    assert_eq!(me.body["principal"]["kind"], "session");
    assert_eq!(me.body["csrf_token"], tokens.csrf_token);
    assert_eq!(me.body["session_id"], stored.id.to_string());
    assert_eq!(me.headers.get_all(header::SET_COOKIE).iter().count(), 0);
    let touched = stored_session_by_token(&app.pool, &tokens.session_token)
        .await
        .expect("touched session");
    assert_eq!(touched.last_seen_at, fixed_start() + Duration::seconds(10));

    let alias = send(
        &app,
        Method::GET,
        "/api/v1/auth/session",
        tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(alias.status, StatusCode::OK);
    assert_eq!(alias.body["account"]["id"], account_id.to_string());

    // CSRF missing/wrong on cookie-authenticated unsafe methods is 403 + audit; session survives.
    let missing_csrf = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        tokens.auth_headers(),
        Some("{}"),
        None,
    )
    .await;
    let missing_request_id = assert_error(&missing_csrf, StatusCode::FORBIDDEN, "csrf_failed");
    let csrf_audit = audit_rows(&app.pool, Some("auth.csrf_rejected")).await;
    assert_eq!(csrf_audit.len(), 1);
    assert_eq!(csrf_audit[0].actor_account_id, Some(account_id));
    assert_eq!(csrf_audit[0].target_id, Some(stored.id));
    assert_eq!(csrf_audit[0].metadata["reason"], "missing_csrf_header");
    assert_eq!(csrf_audit[0].request_id, Some(missing_request_id));
    assert!(
        stored_session_by_token(&app.pool, &tokens.session_token)
            .await
            .expect("session")
            .revoked_at
            .is_none()
    );

    let wrong_csrf = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        with_csrf(tokens.auth_headers(), "TEST_wrong_csrf_token"),
        Some("{}"),
        None,
    )
    .await;
    let wrong_request_id = assert_error(&wrong_csrf, StatusCode::FORBIDDEN, "csrf_failed");
    let csrf_audit = audit_rows(&app.pool, Some("auth.csrf_rejected")).await;
    assert_eq!(csrf_audit.len(), 2);
    let latest = csrf_audit
        .iter()
        .find(|row| row.request_id == Some(wrong_request_id))
        .expect("csrf audit for wrong token");
    assert_eq!(latest.metadata["reason"], "csrf_mismatch");

    let logout = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        tokens.csrf_headers(),
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(
        logout.status,
        StatusCode::OK,
        "logout failed: {}",
        logout.text
    );
    assert_eq!(logout.body["logged_out"], true);
    let cleared_session = logout
        .set_cookie("atrium_session")
        .expect("cleared session cookie");
    assert_eq!(cleared_session.0, "");
    assert!(cleared_session.1.contains("Max-Age=0"));
    let cleared_csrf = logout
        .set_cookie("atrium_csrf")
        .expect("cleared csrf cookie");
    assert_eq!(cleared_csrf.0, "");
    assert!(cleared_csrf.1.contains("Max-Age=0"));
    let revoked = stored_session_by_token(&app.pool, &tokens.session_token)
        .await
        .expect("revoked session");
    assert_eq!(
        revoked.revoked_at,
        Some(fixed_start() + Duration::seconds(10))
    );
    let logout_audit = audit_rows(&app.pool, Some("auth.logout")).await;
    assert_eq!(logout_audit.len(), 1);
    assert_eq!(logout_audit[0].actor_account_id, Some(account_id));
    assert_eq!(logout_audit[0].target_id, Some(stored.id));
    assert_eq!(logout_audit[0].request_id, Some(logout.request_id()));

    let after_logout = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&after_logout, StatusCode::UNAUTHORIZED, "session_expired");

    let all_audit = audit_rows(&app.pool, None).await;
    assert_audit_has_no_secrets(
        &all_audit,
        &[
            PASSWORD_OLD,
            &tokens.session_token,
            &tokens.csrf_token,
            "TEST_wrong_csrf_token",
        ],
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn login_transparently_rehashes_outdated_password_hash() {
    let Some(db) =
        migrated_test_db_or_skip("login_transparently_rehashes_outdated_password_hash").await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    let account_id = Uuid::now_v7();
    let outdated_hasher = PasswordHasher::new(Argon2Config {
        memory_kib: 512,
        iterations: 1,
        parallelism: 1,
        output_len: 32,
    });
    let outdated_hash = outdated_hasher
        .hash(PASSWORD_OLD)
        .expect("hash outdated password");
    assert!(outdated_hash.starts_with("$argon2id$v=19$m=512,t=1,p=1$"));
    sqlx::query(
        "INSERT INTO accounts (id, email, display_name, password_hash, status, global_role) \
         VALUES ($1, 'rehash@example.test', 'Rehash User', $2, 'active', 'member')",
    )
    .bind(account_id)
    .bind(&outdated_hash)
    .execute(&app.pool)
    .await
    .expect("insert account with outdated hash");

    let response = login(
        &app,
        "rehash@example.test",
        PASSWORD_OLD,
        HeaderMap::new(),
        None,
    )
    .await;
    let tokens = extract_tokens(&response);
    assert_eq!(response.status, StatusCode::OK);
    let new_hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(account_id)
        .fetch_one(&app.pool)
        .await
        .expect("rehashed password");
    assert_ne!(new_hash, outdated_hash);
    assert!(new_hash.starts_with("$argon2id$v=19$m=1024,t=1,p=1$"));
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_OLD, &new_hash)
            .expect("verify rehashed")
            .verified
    );
    let audit = audit_rows(&app.pool, Some("auth.login.succeeded")).await;
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].metadata["rehashed"], true);
    assert_audit_has_no_secrets(
        &audit,
        &[
            PASSWORD_OLD,
            &outdated_hash,
            &new_hash,
            &tokens.session_token,
            &tokens.csrf_token,
        ],
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn dev_insecure_cookie_flag_and_origin_policy_are_enforced() {
    let Some(db) =
        migrated_test_db_or_skip("dev_insecure_cookie_flag_and_origin_policy_are_enforced").await
    else {
        return;
    };
    let server = server_config(db.url(), true, Some("https://app.atrium.test"));
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    seed_account(&app, "owner@example.test", PASSWORD_OLD, "active", "owner").await;
    let tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD, None).await;
    assert!(!tokens.session_set_cookie.contains("Secure"));
    assert!(!tokens.csrf_set_cookie.contains("Secure"));
    assert!(tokens.session_set_cookie.contains("HttpOnly"));
    assert!(!tokens.csrf_set_cookie.contains("HttpOnly"));

    let mut evil = tokens.csrf_headers();
    evil.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://evil.example.test"),
    );
    let rejected = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        evil,
        Some("{}"),
        None,
    )
    .await;
    assert_error(&rejected, StatusCode::FORBIDDEN, "csrf_failed");
    let csrf_audit = audit_rows(&app.pool, Some("auth.csrf_rejected")).await;
    assert_eq!(csrf_audit[0].metadata["reason"], "origin_rejected");

    let mut cross_site = tokens.csrf_headers();
    cross_site.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
    let cross_site_response = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        cross_site,
        Some("{}"),
        None,
    )
    .await;
    assert_error(&cross_site_response, StatusCode::FORBIDDEN, "csrf_failed");
    let csrf_audit = audit_rows(&app.pool, Some("auth.csrf_rejected")).await;
    assert!(
        csrf_audit
            .iter()
            .any(|row| row.metadata["reason"] == "cross_site_rejected")
    );

    let mut allowed = tokens.csrf_headers();
    allowed.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://app.atrium.test"),
    );
    let logout = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        allowed,
        Some("{}"),
        None,
    )
    .await;
    assert_eq!(
        logout.status,
        StatusCode::OK,
        "logout failed: {}",
        logout.text
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn disabled_account_and_unknown_or_bad_password_fail_uniformly() {
    let Some(db) =
        migrated_test_db_or_skip("disabled_account_and_unknown_or_bad_password_fail_uniformly")
            .await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    let account_id =
        seed_account(&app, "owner@example.test", PASSWORD_OLD, "active", "owner").await;
    let tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD, None).await;

    sqlx::query("UPDATE accounts SET status = 'disabled' WHERE id = $1")
        .bind(account_id)
        .execute(&app.pool)
        .await
        .expect("disable account");

    let me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&me, StatusCode::UNAUTHORIZED, "session_expired");

    let disabled_login = login(
        &app,
        "owner@example.test",
        PASSWORD_OLD,
        HeaderMap::new(),
        None,
    )
    .await;
    let disabled_request = assert_error(
        &disabled_login,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );
    let unknown_login = login(
        &app,
        "missing@example.test",
        PASSWORD_OLD,
        HeaderMap::new(),
        None,
    )
    .await;
    let unknown_request = assert_error(
        &unknown_login,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );
    let wrong_password = login(
        &app,
        "owner@example.test",
        "TEST_WrongPassword!Value",
        HeaderMap::new(),
        None,
    )
    .await;
    assert_error(
        &wrong_password,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );

    assert_eq!(
        disabled_login.body["error"]["message"],
        unknown_login.body["error"]["message"]
    );
    assert_eq!(
        disabled_login.body["error"]["message"],
        wrong_password.body["error"]["message"]
    );
    assert_eq!(
        disabled_login.body["error"]["message"],
        "Invalid email or password."
    );
    assert!(!disabled_login.text.contains(PASSWORD_OLD));

    let failed_audit = audit_rows(&app.pool, Some("auth.login.failed")).await;
    assert_eq!(failed_audit.len(), 3);
    let disabled_row = failed_audit
        .iter()
        .find(|row| row.request_id == Some(disabled_request))
        .expect("disabled login audit");
    assert_eq!(disabled_row.actor_account_id, Some(account_id));
    assert_eq!(disabled_row.metadata["reason"], "account_disabled");
    let unknown_row = failed_audit
        .iter()
        .find(|row| row.request_id == Some(unknown_request))
        .expect("unknown login audit");
    assert_eq!(unknown_row.actor_type, AuditActorType::Anonymous);
    assert_eq!(unknown_row.actor_account_id, None);
    assert_eq!(unknown_row.metadata["reason"], "unknown_account");
    let wrong_row = failed_audit
        .iter()
        .find(|row| row.request_id == Some(wrong_password.request_id()))
        .expect("wrong password audit");
    assert_eq!(wrong_row.metadata["reason"], "invalid_password");
    assert_audit_has_no_secrets(
        &failed_audit,
        &[
            PASSWORD_OLD,
            "TEST_WrongPassword!Value",
            &tokens.session_token,
            &tokens.csrf_token,
        ],
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn login_rate_limit_locks_out_and_refills_with_injected_clock() {
    let Some(db) =
        migrated_test_db_or_skip("login_rate_limit_locks_out_and_refills_with_injected_clock")
            .await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    seed_account(&app, "owner@example.test", PASSWORD_OLD, "active", "owner").await;

    for attempt in 0..5 {
        let response = login(
            &app,
            "owner@example.test",
            "TEST_WrongPassword!Value",
            HeaderMap::new(),
            None,
        )
        .await;
        assert_error(&response, StatusCode::UNAUTHORIZED, "invalid_credentials");
        assert_eq!(
            audit_rows(&app.pool, Some("auth.login.failed")).await.len(),
            attempt + 1
        );
    }

    let limited = login(
        &app,
        "owner@example.test",
        PASSWORD_OLD,
        HeaderMap::new(),
        None,
    )
    .await;
    let limited_request = assert_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert_eq!(limited.body["error"]["retryable"], true);
    assert_eq!(limited.body["error"]["details"]["retry_after_ms"], 900_000);
    assert_eq!(
        limited
            .headers
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok()),
        Some("900")
    );
    assert_eq!(
        audit_rows(&app.pool, Some("auth.login.succeeded"))
            .await
            .len(),
        0
    );
    let rate_audit = audit_rows(&app.pool, Some("auth.rate_limited")).await;
    assert_eq!(rate_audit.len(), 1);
    assert_eq!(rate_audit[0].metadata["scope"], "account");
    assert_eq!(rate_audit[0].metadata["retry_after_ms"], 900_000);
    assert_eq!(rate_audit[0].request_id, Some(limited_request));

    app.clock
        .advance(Duration::minutes(15) + Duration::seconds(1));
    let refreshed = login(
        &app,
        "owner@example.test",
        PASSWORD_OLD,
        HeaderMap::new(),
        None,
    )
    .await;
    let tokens = extract_tokens(&refreshed);
    assert_eq!(
        audit_rows(&app.pool, Some("auth.login.succeeded"))
            .await
            .len(),
        1
    );
    assert_audit_has_no_secrets(
        &audit_rows(&app.pool, None).await,
        &[
            PASSWORD_OLD,
            "TEST_WrongPassword!Value",
            &tokens.session_token,
            &tokens.csrf_token,
        ],
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn login_rate_limit_blocks_ip_across_usernames() {
    let Some(db) = migrated_test_db_or_skip("login_rate_limit_blocks_ip_across_usernames").await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    let peer: SocketAddr = "203.0.113.20:41000".parse().expect("peer");
    for index in 0..5 {
        let email = format!("user{index}@example.test");
        let response = login(
            &app,
            &email,
            "TEST_WrongPassword!Value",
            HeaderMap::new(),
            Some(peer),
        )
        .await;
        assert_error(&response, StatusCode::UNAUTHORIZED, "invalid_credentials");
    }
    let limited = login(
        &app,
        "another@example.test",
        "TEST_WrongPassword!Value",
        HeaderMap::new(),
        Some(peer),
    )
    .await;
    let limited_request = assert_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let rate_audit = audit_rows(&app.pool, Some("auth.rate_limited")).await;
    assert_eq!(rate_audit.len(), 1);
    assert_eq!(rate_audit[0].metadata["scope"], "ip");
    assert_eq!(rate_audit[0].request_id, Some(limited_request));
    assert_eq!(rate_audit[0].ip_address.as_deref(), Some("203.0.113.20"));

    let other_peer: SocketAddr = "203.0.113.21:41000".parse().expect("other peer");
    let not_limited = login(
        &app,
        "other@example.test",
        "TEST_WrongPassword!Value",
        HeaderMap::new(),
        Some(other_peer),
    )
    .await;
    assert_error(
        &not_limited,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn password_change_verifies_current_rotates_session_revokes_others_and_audits() {
    let Some(db) = migrated_test_db_or_skip(
        "password_change_verifies_current_rotates_session_revokes_others_and_audits",
    )
    .await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    let account_a = seed_account(&app, "a@example.test", PASSWORD_OLD, "active", "member").await;
    let account_b = seed_account(&app, "b@example.test", PASSWORD_OTHER, "active", "member").await;
    let tokens_a1 = login_tokens(&app, "a@example.test", PASSWORD_OLD, None).await;
    app.clock.advance(Duration::seconds(1));
    let tokens_a2 = login_tokens(&app, "a@example.test", PASSWORD_OLD, None).await;
    let tokens_b = login_tokens(&app, "b@example.test", PASSWORD_OTHER, None).await;
    let session_a1 = stored_session_by_token(&app.pool, &tokens_a1.session_token)
        .await
        .expect("session a1");

    let no_csrf = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens_a1.auth_headers(),
        Some(
            &json!({
                "current_password": PASSWORD_OLD,
                "new_password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_error(&no_csrf, StatusCode::FORBIDDEN, "csrf_failed");

    let wrong_current = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens_a1.csrf_headers(),
        Some(
            &json!({
                "current_password": "TEST_WrongCurrent!Value",
                "new_password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_error(
        &wrong_current,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );

    let weak_new = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens_a1.csrf_headers(),
        Some(
            &json!({
                "current_password": PASSWORD_OLD,
                "new_password": "short",
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_error(
        &weak_new,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        weak_new.body["error"]["details"]["issues"][0]["path"],
        "/new_password"
    );
    assert_eq!(
        weak_new.body["error"]["details"]["issues"][0]["code"],
        "too_short"
    );

    let same_new = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens_a1.csrf_headers(),
        Some(
            &json!({
                "current_password": PASSWORD_OLD,
                "new_password": PASSWORD_OLD,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    assert_error(
        &same_new,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        same_new.body["error"]["details"]["issues"][0]["path"],
        "/new_password"
    );

    app.clock.advance(Duration::seconds(5));
    let changed = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens_a1.csrf_headers(),
        Some(
            &json!({
                "current_password": PASSWORD_OLD,
                "new_password": PASSWORD_NEW,
            })
            .to_string(),
        ),
        None,
    )
    .await;
    let changed_tokens = extract_tokens(&changed);
    assert_ne!(changed_tokens.session_token, tokens_a1.session_token);
    assert_ne!(changed_tokens.csrf_token, tokens_a1.csrf_token);
    assert_eq!(changed.body["account"]["id"], account_a.to_string());
    assert_eq!(changed.body["principal"]["kind"], "session");
    let new_session_id = stored_session_by_token(&app.pool, &changed_tokens.session_token)
        .await
        .expect("new session")
        .id
        .to_string();
    assert_eq!(
        changed.body["session_id"].as_str(),
        Some(new_session_id.as_str())
    );

    let old_a1 = stored_session_by_token(&app.pool, &tokens_a1.session_token)
        .await
        .expect("old a1 session");
    assert_eq!(old_a1.revoked_at, Some(app.clock.current()));
    assert_eq!(old_a1.id, session_a1.id);
    let old_a2 = stored_session_by_token(&app.pool, &tokens_a2.session_token)
        .await
        .expect("old a2 session");
    assert_eq!(old_a2.revoked_at, Some(app.clock.current()));
    let new_a = stored_session_by_token(&app.pool, &changed_tokens.session_token)
        .await
        .expect("new a session");
    assert!(new_a.revoked_at.is_none());
    assert_eq!(new_a.expires_at, app.clock.current() + Duration::days(7));
    let b_session = stored_session_by_token(&app.pool, &tokens_b.session_token)
        .await
        .expect("b session");
    assert!(b_session.revoked_at.is_none());

    let new_hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(account_a)
        .fetch_one(&app.pool)
        .await
        .expect("new password hash");
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_NEW, &new_hash)
            .expect("verify new")
            .verified
    );
    assert!(
        !app.auth()
            .password_hasher()
            .verify(PASSWORD_OLD, &new_hash)
            .expect("verify old")
            .verified
    );
    let b_hash: String = sqlx::query_scalar("SELECT password_hash FROM accounts WHERE id = $1")
        .bind(account_b)
        .fetch_one(&app.pool)
        .await
        .expect("b hash");
    assert!(
        app.auth()
            .password_hasher()
            .verify(PASSWORD_OTHER, &b_hash)
            .expect("verify b")
            .verified
    );

    let old_session_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens_a1.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&old_session_me, StatusCode::UNAUTHORIZED, "session_expired");
    let old_session_a2_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens_a2.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &old_session_a2_me,
        StatusCode::UNAUTHORIZED,
        "session_expired",
    );
    let new_session_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        changed_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(new_session_me.status, StatusCode::OK);
    let b_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens_b.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(b_me.status, StatusCode::OK);
    assert_eq!(b_me.body["account"]["id"], account_b.to_string());

    let old_login = login(&app, "a@example.test", PASSWORD_OLD, HeaderMap::new(), None).await;
    assert_error(&old_login, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let new_login_response =
        login(&app, "a@example.test", PASSWORD_NEW, HeaderMap::new(), None).await;
    let new_login_tokens = extract_tokens(&new_login_response);

    let changed_audit = audit_rows(&app.pool, Some("auth.password_changed")).await;
    let success_row = changed_audit
        .iter()
        .find(|row| row.outcome == atrium_server::audit::AuditOutcome::Success)
        .expect("password changed audit row");
    assert_eq!(success_row.actor_account_id, Some(account_a));
    assert_eq!(success_row.request_id, Some(changed.request_id()));
    assert_eq!(success_row.metadata["revoked_sessions"], 2);
    let failure_rows: Vec<_> = changed_audit
        .iter()
        .filter(|row| row.outcome == atrium_server::audit::AuditOutcome::Failure)
        .collect();
    assert_eq!(failure_rows.len(), 1);
    assert_eq!(
        failure_rows[0].metadata["reason"],
        "invalid_current_password"
    );
    assert_audit_has_no_secrets(
        &audit_rows(&app.pool, None).await,
        &[
            PASSWORD_OLD,
            PASSWORD_NEW,
            PASSWORD_OTHER,
            "TEST_WrongCurrent!Value",
            &tokens_a1.session_token,
            &tokens_a1.csrf_token,
            &changed_tokens.session_token,
            &changed_tokens.csrf_token,
            &new_login_tokens.session_token,
            &new_login_tokens.csrf_token,
        ],
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn password_change_is_rate_limited_after_repeated_wrong_current_password() {
    let Some(db) = migrated_test_db_or_skip(
        "password_change_is_rate_limited_after_repeated_wrong_current_password",
    )
    .await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    seed_account(&app, "owner@example.test", PASSWORD_OLD, "active", "owner").await;
    let tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD, None).await;
    let body = json!({
        "current_password": "TEST_WrongCurrent!Value",
        "new_password": PASSWORD_NEW,
    })
    .to_string();
    for _ in 0..5 {
        let response = send(
            &app,
            Method::POST,
            "/api/v1/auth/change-password",
            tokens.csrf_headers(),
            Some(&body),
            None,
        )
        .await;
        assert_error(&response, StatusCode::UNAUTHORIZED, "invalid_credentials");
    }
    let valid_body = json!({
        "current_password": PASSWORD_OLD,
        "new_password": PASSWORD_NEW,
    })
    .to_string();
    let limited = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens.csrf_headers(),
        Some(&valid_body),
        None,
    )
    .await;
    let limited_request = assert_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let rate_audit = audit_rows(&app.pool, Some("auth.rate_limited")).await;
    assert_eq!(rate_audit.len(), 1);
    assert_eq!(rate_audit[0].metadata["scope"], "password_change");
    assert_eq!(rate_audit[0].request_id, Some(limited_request));

    app.clock
        .advance(Duration::minutes(15) + Duration::seconds(1));
    let changed = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        tokens.csrf_headers(),
        Some(&valid_body),
        None,
    )
    .await;
    assert_eq!(
        changed.status,
        StatusCode::OK,
        "change failed: {}",
        changed.text
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn session_idle_and_absolute_expiry_are_enforced() {
    let Some(db) = migrated_test_db_or_skip("session_idle_and_absolute_expiry_are_enforced").await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let idle_config = auth_config(&server)
        .with_session_ttl(Duration::hours(1))
        .with_session_idle_timeout(Duration::minutes(30))
        .with_session_touch_interval(Duration::seconds(0));
    let app = TestApp::new(&db, server.clone(), idle_config, fixed_start());
    seed_account(&app, "owner@example.test", PASSWORD_OLD, "active", "owner").await;
    let idle_tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD, None).await;

    app.clock.advance(Duration::minutes(10));
    let active = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        idle_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(active.status, StatusCode::OK);
    app.clock.advance(Duration::minutes(30));
    let idle_expired = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        idle_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(&idle_expired, StatusCode::UNAUTHORIZED, "session_expired");

    let fresh_tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD, None).await;
    app.clock.advance(Duration::hours(1) + Duration::seconds(1));
    let absolute_expired = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        fresh_tokens.auth_headers(),
        None,
        None,
    )
    .await;
    assert_error(
        &absolute_expired,
        StatusCode::UNAUTHORIZED,
        "session_expired",
    );

    // Direct repository expiry/disable check: disabled account invalidates active sessions.
    let account_id = seed_account(
        &app,
        "second@example.test",
        PASSWORD_OLD,
        "disabled",
        "member",
    )
    .await;
    let repository = SessionRepository::new(app.pool.clone());
    let now = app.clock.current();
    let raw_token = "TEST_repository_token_value";
    let new_session = NewSession {
        id: Uuid::now_v7(),
        account_id,
        token_hash: hash_secret(raw_token),
        csrf_token_hash: hash_secret("TEST_repository_csrf_value"),
        expires_at: now + Duration::hours(1),
        last_seen_at: now,
        ip_address: None,
        user_agent: None,
        created_at: now,
    };
    let created = repository
        .create(&new_session)
        .await
        .expect("create session");
    assert!(
        repository
            .find_active_by_token(raw_token, now, Duration::minutes(30))
            .await
            .expect("lookup")
            .is_none()
    );
    let found = repository
        .find_by_token_hash(&created.token_hash)
        .await
        .expect("find")
        .expect("stored row");
    assert_eq!(found.session.id, created.id);
    assert_eq!(
        found.account.status,
        atrium_contracts::auth::AccountStatus::Disabled
    );

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn session_repository_create_lookup_extend_rotate_and_revoke() {
    let Some(db) =
        migrated_test_db_or_skip("session_repository_create_lookup_extend_rotate_and_revoke").await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    let account_id =
        seed_account(&app, "repo@example.test", PASSWORD_OLD, "active", "member").await;
    let repository = SessionRepository::new(app.pool.clone());
    let now = fixed_start();
    let raw_one = "TEST_repository_session_one";
    let raw_two = "TEST_repository_session_two";
    let csrf_one = "TEST_repository_csrf_one";
    let session_one = repository
        .create(&NewSession {
            id: Uuid::now_v7(),
            account_id,
            token_hash: hash_secret(raw_one),
            csrf_token_hash: hash_secret(csrf_one),
            expires_at: now + Duration::hours(1),
            last_seen_at: now,
            ip_address: Some("203.0.113.50".to_owned()),
            user_agent: Some("RepositoryTest/1.0".to_owned()),
            created_at: now,
        })
        .await
        .expect("create session one");
    let session_two = repository
        .create(&NewSession {
            id: Uuid::now_v7(),
            account_id,
            token_hash: hash_secret(raw_two),
            csrf_token_hash: hash_secret("TEST_repository_csrf_two"),
            expires_at: now + Duration::hours(1),
            last_seen_at: now,
            ip_address: None,
            user_agent: None,
            created_at: now,
        })
        .await
        .expect("create session two");
    assert_ne!(session_one.id, session_two.id);
    assert_ne!(session_one.token_hash, raw_one);
    assert_eq!(
        repository
            .find_active_by_token(raw_one, now, Duration::minutes(30))
            .await
            .expect("lookup")
            .expect("active one")
            .session
            .id,
        session_one.id
    );
    assert!(
        repository
            .find_active_by_token(raw_one, now + Duration::hours(2), Duration::minutes(30))
            .await
            .expect("lookup expired")
            .is_none()
    );
    assert!(
        repository
            .mark_seen(session_one.id, now + Duration::minutes(5))
            .await
            .expect("mark seen")
    );
    let touched = stored_session_by_token(&app.pool, raw_one)
        .await
        .expect("touched");
    assert_eq!(touched.last_seen_at, now + Duration::minutes(5));
    // An older request may finish authentication after a newer request.
    assert!(
        !repository
            .mark_seen(session_one.id, now + Duration::minutes(3))
            .await
            .expect("stale touch")
    );
    let mut revoke = app.pool.begin().await.expect("begin pending revocation");
    sqlx::query("UPDATE sessions SET revoked_at = $2 WHERE id = $1")
        .bind(session_one.id)
        .bind(now + Duration::minutes(6))
        .execute(revoke.as_mut())
        .await
        .unwrap();
    let touch = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        repository.mark_seen(session_one.id, now + Duration::minutes(7)),
    )
    .await
    .expect("activity must not wait on a pending session writer")
    .expect("contended touch");
    assert!(!touch);
    revoke
        .rollback()
        .await
        .expect("rollback pending revocation");
    assert_eq!(
        stored_session_by_token(&app.pool, raw_one)
            .await
            .expect("same activity")
            .last_seen_at,
        touched.last_seen_at
    );
    let new_csrf = "TEST_repository_csrf_one_rotated";
    assert!(
        repository
            .update_csrf_hash(session_one.id, &hash_secret(new_csrf))
            .await
            .expect("update csrf")
    );
    let updated = stored_session_by_token(&app.pool, raw_one)
        .await
        .expect("updated csrf");
    assert_eq!(updated.csrf_token_hash, hash_secret(new_csrf));

    let mut tx = app.pool.begin().await.expect("begin");
    let revoked_others = SessionRepository::revoke_other_for_account_in_tx(
        &mut tx,
        account_id,
        session_one.id,
        now + Duration::minutes(6),
    )
    .await
    .expect("revoke other");
    tx.commit().await.expect("commit");
    assert_eq!(revoked_others, 1);
    assert!(
        repository
            .find_active_by_token(raw_two, now + Duration::minutes(6), Duration::minutes(30))
            .await
            .expect("revoked two")
            .is_none()
    );
    assert!(
        repository
            .find_active_by_token(raw_one, now + Duration::minutes(6), Duration::minutes(30))
            .await
            .expect("active one")
            .is_some()
    );

    let mut tx = app.pool.begin().await.expect("begin");
    let revoked_all = SessionRepository::revoke_all_for_account_in_tx(
        &mut tx,
        account_id,
        now + Duration::minutes(7),
    )
    .await
    .expect("revoke all");
    tx.commit().await.expect("commit");
    assert_eq!(revoked_all, 1);
    assert!(
        repository
            .find_active_by_token(raw_one, now + Duration::minutes(7), Duration::minutes(30))
            .await
            .expect("revoked one")
            .is_none()
    );
    assert!(
        !repository
            .revoke(session_one.id, now + Duration::minutes(8))
            .await
            .expect("idempotent revoke")
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE account_id = $1")
        .bind(account_id)
        .fetch_one(&app.pool)
        .await
        .expect("count");
    assert_eq!(count, 2);

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn me_rotates_missing_or_mismatched_csrf_cookie_and_sets_fresh_cookie() {
    let Some(db) = migrated_test_db_or_skip(
        "me_rotates_missing_or_mismatched_csrf_cookie_and_sets_fresh_cookie",
    )
    .await
    else {
        return;
    };
    let server = server_config(db.url(), false, None);
    let app = TestApp::new(&db, server.clone(), auth_config(&server), fixed_start());
    seed_account(&app, "owner@example.test", PASSWORD_OLD, "active", "owner").await;
    let tokens = login_tokens(&app, "owner@example.test", PASSWORD_OLD, None).await;

    let rotated = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        tokens.session_only_headers(),
        None,
        None,
    )
    .await;
    assert_eq!(
        rotated.status,
        StatusCode::OK,
        "me failed: {}",
        rotated.text
    );
    let new_csrf = rotated.body["csrf_token"]
        .as_str()
        .expect("rotated csrf token")
        .to_owned();
    assert_ne!(new_csrf, tokens.csrf_token);
    assert_eq!(new_csrf.len(), 43);
    let (cookie_value, cookie_header) = rotated
        .set_cookie("atrium_csrf")
        .expect("fresh csrf cookie");
    assert_eq!(cookie_value, new_csrf);
    assert!(!cookie_header.contains("HttpOnly"));
    assert!(cookie_header.contains("Secure"));
    let stored = stored_session_by_token(&app.pool, &tokens.session_token)
        .await
        .expect("session");
    assert_eq!(stored.csrf_token_hash, hash_secret(&new_csrf));

    let old_cookie_and_header = tokens.auth_headers();
    let old_logout = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        with_csrf(old_cookie_and_header, &tokens.csrf_token),
        Some("{}"),
        None,
    )
    .await;
    assert_error(&old_logout, StatusCode::FORBIDDEN, "csrf_failed");

    let attacker_headers = header_map(&[(
        "cookie",
        &format!(
            "atrium_session={}; atrium_csrf=TEST_attacker_csrf",
            tokens.session_token
        ),
    )]);
    let attacker_me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        attacker_headers,
        None,
        None,
    )
    .await;
    assert_eq!(attacker_me.status, StatusCode::OK);
    let server_rotated = attacker_me.body["csrf_token"]
        .as_str()
        .expect("server rotated csrf")
        .to_owned();
    assert_ne!(server_rotated, "TEST_attacker_csrf");

    let new_headers = header_map(&[(
        "cookie",
        &format!(
            "atrium_session={}; atrium_csrf={server_rotated}",
            tokens.session_token
        ),
    )]);
    let logout = send(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        with_csrf(new_headers, &server_rotated),
        None,
        None,
    )
    .await;
    assert_eq!(
        logout.status,
        StatusCode::OK,
        "logout failed: {}",
        logout.text
    );

    db.cleanup().await.expect("cleanup test database");
}
