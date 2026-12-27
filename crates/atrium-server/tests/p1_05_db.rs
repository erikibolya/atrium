//! P1-05 real-PostgreSQL integration tests: PAT and agent-token storage, one-time plaintext,
//! hashed-at-rest storage, list/rotate/revoke lifecycle, expiry/disabled-account rejection,
//! bearer authentication and CSRF bypass, PAT scopes/read-only/project allowlist enforcement,
//! agent-token worker-only route restriction, `last_used_at`, owner/manager admin rules,
//! rate limiting and audit redaction.

#![allow(clippy::too_many_lines)]

mod support;

use std::sync::Arc;

use atrium_server::AppState;
use atrium_server::audit::{AuditEventRow, AuditOutcome, AuditQuery, AuditRepository};
use atrium_server::auth::{AuthConfig, ManualClock, PasswordHasher, hash_secret};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::tokens::{TokenKind, generate_token};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

use support::db::{TestDatabase, migrated_test_db_or_skip};

const PASSWORD: &str = "TEST_P105_Password!Value";
const FIXED_START_UNIX: i64 = 1_800_000_000;

fn fixed_start() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(FIXED_START_UNIX).expect("fixed timestamp")
}

fn format_timestamp(value: OffsetDateTime) -> String {
    let millis = i64::try_from(value.unix_timestamp_nanos() / 1_000_000).expect("millis");
    atrium_contracts::time::Timestamp::from_unix_millis(millis)
        .expect("timestamp")
        .to_string()
}

struct TestApp {
    router: Router,
    state: AppState,
    pool: PgPool,
    clock: Arc<ManualClock>,
}

impl TestApp {
    fn new(db: &TestDatabase) -> Self {
        let pool = db.pool().clone();
        let config = ServerConfig::from_lookup(|name| {
            (name == DATABASE_URL_ENV).then(|| db.url().to_owned())
        })
        .expect("valid server config");
        let auth_config =
            AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
        let clock = Arc::new(ManualClock::new(fixed_start()));
        let state = AppState::with_auth(pool.clone(), config, auth_config, clock.clone());
        let router = build_router(state.clone());
        Self {
            router,
            state,
            pool,
            clock,
        }
    }
}

struct TestResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    text: String,
}

impl TestResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

#[derive(Clone)]
struct Session {
    cookie: String,
    csrf: String,
}

impl Session {
    fn read_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&self.cookie).expect("cookie header"),
        );
        headers
    }

    fn mutation_headers(&self) -> HeaderMap {
        let mut headers = self.read_headers();
        headers.insert(
            HeaderName::from_static("x-csrf-token"),
            HeaderValue::from_str(&self.csrf).expect("csrf header"),
        );
        headers
    }
}

fn bearer_headers(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {token}")).expect("authorization header"),
    );
    headers
}

async fn send(
    app: &TestApp,
    method: Method,
    uri: &str,
    mut headers: HeaderMap,
    body: Option<&str>,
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
            HeaderValue::from_static("AtriumTest/1.0"),
        );
    }
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in &headers {
        builder = builder.header(name, value);
    }
    let request = builder
        .body(Body::from(body.unwrap_or_default().to_owned()))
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

fn assert_error(response: &TestResponse, status: StatusCode, code: &str) {
    assert_eq!(response.status, status, "body: {}", response.text);
    assert_eq!(
        response.body["error"]["code"], code,
        "body: {}",
        response.text
    );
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
    Uuid::parse_str(header_value).expect("request id UUID");
    assert_eq!(
        response
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
}

fn parse_set_cookie(response: &TestResponse, name: &str) -> String {
    for value in response.headers.get_all(header::SET_COOKIE) {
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
            return cookie_value.trim().to_owned();
        }
    }
    panic!("missing Set-Cookie {name}: {}", response.text);
}

async fn create_account(app: &TestApp, email: &str, global_role: &str) -> Uuid {
    let id = Uuid::now_v7();
    let password_hash = app
        .state
        .auth()
        .password_hasher()
        .hash(PASSWORD)
        .expect("hash password");
    sqlx::query(
        "INSERT INTO accounts \
         (id, email, display_name, password_hash, global_role, status) \
         VALUES ($1, $2, $3, $4, $5, 'active')",
    )
    .bind(id)
    .bind(email)
    .bind(format!("User {email}"))
    .bind(password_hash)
    .bind(global_role)
    .execute(&app.pool)
    .await
    .expect("insert account");
    id
}

async fn login(app: &TestApp, email: &str) -> Session {
    let body = json!({"email": email, "password": PASSWORD}).to_string();
    let response = send(
        app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&body),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "login failed: {}",
        response.text
    );
    let session_token = parse_set_cookie(&response, "atrium_session");
    let csrf_cookie = parse_set_cookie(&response, "atrium_csrf");
    let csrf_body = response.body["csrf_token"]
        .as_str()
        .expect("csrf token in login response");
    assert_eq!(csrf_cookie, csrf_body);
    Session {
        cookie: format!("atrium_session={session_token}; atrium_csrf={csrf_cookie}"),
        csrf: csrf_cookie,
    }
}

async fn create_project(app: &TestApp, session: &Session, name: &str, slug: &str) -> String {
    let response = send(
        app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&json!({"name": name, "slug": slug}).to_string()),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "create project failed: {}",
        response.text
    );
    response.body["id"].as_str().expect("project id").to_owned()
}

async fn add_membership(
    app: &TestApp,
    session: &Session,
    project_id: &str,
    account_id: Uuid,
    role: &str,
) {
    let response = send(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/memberships"),
        session.mutation_headers(),
        Some(&json!({"account_id": account_id, "role": role}).to_string()),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "add membership failed: {}",
        response.text
    );
}

async fn create_pat(
    app: &TestApp,
    session: &Session,
    name: &str,
    scopes: &[&str],
    project_ids: &[&str],
    read_only: Option<bool>,
    expires_at: Option<&str>,
) -> TestResponse {
    let mut body = json!({
        "name": name,
        "scopes": scopes,
        "project_ids": project_ids,
    });
    if let Some(read_only) = read_only {
        body["read_only"] = Value::Bool(read_only);
    }
    if let Some(expires_at) = expires_at {
        body["expires_at"] = Value::String(expires_at.to_owned());
    }
    send(
        app,
        Method::POST,
        "/api/v1/tokens",
        session.mutation_headers(),
        Some(&body.to_string()),
    )
    .await
}

async fn create_agent_token(
    app: &TestApp,
    session: &Session,
    name: &str,
    scopes: &[&str],
    project_ids: &[&str],
) -> TestResponse {
    let body = json!({
        "name": name,
        "scopes": scopes,
        "project_ids": project_ids,
    });
    send(
        app,
        Method::POST,
        "/api/v1/agent-tokens",
        session.mutation_headers(),
        Some(&body.to_string()),
    )
    .await
}

async fn audit_rows(app: &TestApp, action: &str) -> Vec<AuditEventRow> {
    AuditRepository::new(app.pool.clone())
        .list(&AuditQuery {
            action: Some(action.to_owned()),
            limit: Some(200),
            ..AuditQuery::default()
        })
        .await
        .expect("list audit rows")
        .events
}

fn metadata_text(row: &AuditEventRow) -> String {
    row.metadata.to_string()
}

fn assert_audit_secret_absent(rows: &[AuditEventRow], secret: &str) {
    for row in rows {
        assert!(
            !metadata_text(row).contains(secret),
            "audit metadata leaked secret: {}",
            metadata_text(row)
        );
    }
}

#[tokio::test]
async fn acceptance_verifier_requires_interactive_owner_and_one_project_for_issuance_and_rotation()
{
    let Some(db) = migrated_test_db_or_skip("acceptance_verifier_pat").await else {
        return;
    };
    let app = TestApp::new(&db);
    create_account(&app, "verifier@example.test", "owner").await;
    let manager = create_account(&app, "manager@example.test", "member").await;
    let session = login(&app, "verifier@example.test").await;
    let other = login(&app, "manager@example.test").await;
    let first = create_project(&app, &session, "Project A", "project-a").await;
    let second = create_project(&app, &session, "Project B", "project-b").await;
    add_membership(&app, &session, &first, manager, "manager").await;
    let single = &[first.as_str()];
    let verify = "acceptance:verify";
    let wildcard = create_pat(
        &app,
        &session,
        "Wildcard",
        &["acceptance:*"],
        single,
        Some(false),
        None,
    )
    .await;
    assert!(wildcard.status.is_client_error());
    for (actor, projects, scopes, read_only) in [
        (&other, single.as_slice(), vec![verify], false),
        (&session, single, vec![verify, "task:read"], false),
        (
            &session,
            &[first.as_str(), second.as_str()],
            vec![verify],
            false,
        ),
        (&session, single, vec![verify], true),
    ] {
        let refused = create_pat(
            &app,
            actor,
            "Invalid verifier",
            &scopes,
            projects,
            Some(read_only),
            None,
        )
        .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN);
    }
    let valid = create_pat(
        &app,
        &session,
        "Verifier",
        &[verify],
        single,
        Some(false),
        None,
    )
    .await;
    assert_eq!(valid.status, StatusCode::OK);
    let id = valid.body["pat"]["id"].as_str().unwrap();
    let manage = create_pat(
        &app,
        &session,
        "Manager",
        &["token:manage"],
        single,
        Some(false),
        None,
    )
    .await;
    assert_eq!(manage.status, StatusCode::OK);
    let path = format!("/api/v1/tokens/{id}/rotate");
    let refused = send(
        &app,
        Method::POST,
        &path,
        bearer_headers(manage.body["token"].as_str().unwrap()),
        Some("{}"),
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    let rotated = send(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(rotated.status, StatusCode::OK);
    assert_eq!(rotated.body["pat"]["scopes"], json!([verify]));
    let queue = format!("/api/v1/projects/{first}/acceptance");
    for (credential, status) in [
        (&valid, StatusCode::UNAUTHORIZED),
        (&rotated, StatusCode::OK),
    ] {
        let read = send(
            &app,
            Method::GET,
            &queue,
            bearer_headers(credential.body["token"].as_str().unwrap()),
            None,
        )
        .await;
        assert_eq!(read.status, status);
    }
    let persisted: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM personal_access_tokens WHERE scopes @> ARRAY['acceptance:verify']",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(persisted, 1);
    db.cleanup().await.unwrap();
}

#[tokio::test]
async fn pat_create_returns_plaintext_once_and_stores_only_hash_prefix() {
    let Some(db) =
        migrated_test_db_or_skip("pat_create_returns_plaintext_once_and_stores_only_hash_prefix")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let owner_id = create_account(&app, "owner@example.test", "owner").await;
    let owner_session = login(&app, "owner@example.test").await;
    let project_a = create_project(&app, &owner_session, "Project A", "project-a").await;

    let response = create_pat(
        &app,
        &owner_session,
        "Build bot",
        &["project:read", "project:write"],
        &[&project_a],
        Some(false),
        None,
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "create PAT: {}",
        response.text
    );
    let token = response.body["token"].as_str().expect("plaintext token");
    assert!(token.starts_with("atr_pat_"));
    assert_eq!(token.len(), "atr_pat_".len() + 43);
    let pat_id = response.body["pat"]["id"].as_str().expect("pat id");
    let token_prefix = response.body["pat"]["token_prefix"]
        .as_str()
        .expect("token prefix");
    assert!(token_prefix.starts_with("atr_pat_"));
    assert!(token_prefix.len() <= 32);
    assert!(token.starts_with(token_prefix));
    assert_ne!(token_prefix, token);
    assert_eq!(response.body["pat"]["account_id"], owner_id.to_string());
    assert_eq!(response.body["pat"]["name"], "Build bot");
    assert_eq!(
        response.body["pat"]["scopes"],
        json!(["project:read", "project:write"])
    );
    assert_eq!(response.body["pat"]["project_ids"], json!([project_a]));
    assert_eq!(response.body["pat"]["read_only"], false);
    assert!(response.body["pat"].get("token").is_none());
    assert!(response.body["pat"].get("token_hash").is_none());
    assert_eq!(
        response.header(header::CACHE_CONTROL.as_str()),
        Some("no-store")
    );

    let pat_uuid = Uuid::parse_str(pat_id).expect("pat uuid");
    let row = sqlx::query(
        "SELECT account_id, token_hash, token_prefix, scopes, read_only \
         FROM personal_access_tokens WHERE id = $1",
    )
    .bind(pat_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("pat row");
    let stored_hash: String = row.get("token_hash");
    let stored_prefix: String = row.get("token_prefix");
    let stored_scopes: Vec<String> = row.get("scopes");
    let stored_read_only: bool = row.get("read_only");
    let stored_account: Uuid = row.get("account_id");
    assert_eq!(stored_account, owner_id);
    assert_eq!(stored_hash, hash_secret(token));
    assert_ne!(stored_hash, token);
    assert_eq!(stored_prefix, token_prefix);
    assert_eq!(stored_scopes, vec!["project:read", "project:write"]);
    assert!(!stored_read_only);
    let raw_row: String = sqlx::query_scalar(
        "SELECT row_to_json(t)::text FROM personal_access_tokens t WHERE t.id = $1",
    )
    .bind(pat_uuid)
    .fetch_one(&app.pool)
    .await
    .expect("raw row");
    assert!(
        !raw_row.contains(token),
        "plaintext token leaked into DB row"
    );
    let allowlist_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM personal_access_token_projects WHERE token_id = $1 AND project_id = $2",
    )
    .bind(pat_uuid)
    .bind(Uuid::parse_str(&project_a).expect("project uuid"))
    .fetch_one(&app.pool)
    .await
    .expect("allowlist count");
    assert_eq!(allowlist_count, 1);

    let created_audit = audit_rows(&app, "token.created").await;
    assert_eq!(created_audit.len(), 1);
    let event = &created_audit[0];
    assert_eq!(event.outcome, AuditOutcome::Success);
    assert_eq!(event.actor_account_id, Some(owner_id));
    assert_eq!(event.target_type.as_deref(), Some("token"));
    assert_eq!(event.target_id, Some(pat_uuid));
    assert_eq!(event.metadata["kind"], "pat");
    assert_eq!(event.metadata["token_id"], pat_id);
    // `token_prefix` is present in metadata; the shared redaction primitive scrubs any string
    // matching the `atr_pat_` token pattern before persistence.
    assert!(event.metadata.get("token_prefix").is_some());
    assert_audit_secret_absent(&created_audit, token);
    assert_audit_secret_absent(&created_audit, &stored_hash);

    let list = send(
        &app,
        Method::GET,
        "/api/v1/tokens",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.body["items"].as_array().expect("items").len(), 1);
    assert_eq!(list.body["items"][0]["id"], pat_id);
    assert_eq!(list.body["items"][0]["token_prefix"], token_prefix);
    assert!(list.body["items"][0].get("token").is_none());
    assert!(list.body["items"][0].get("token_hash").is_none());
    assert!(!list.text.contains(token));
    assert!(!list.text.contains(&stored_hash));

    let alias_list = send(
        &app,
        Method::GET,
        "/api/v1/me/tokens",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(alias_list.status, StatusCode::OK, "{}", alias_list.text);
    assert_eq!(alias_list.body["items"].as_array().expect("items").len(), 1);

    let bad_worker_scope = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        owner_session.mutation_headers(),
        Some(
            &json!({
                "name": "Bad",
                "scopes": ["worker:claim"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(
        &bad_worker_scope,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        bad_worker_scope.body["error"]["details"]["issues"][0]["path"],
        "/scopes/0"
    );

    let empty_projects = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        owner_session.mutation_headers(),
        Some(
            &json!({
                "name": "Bad",
                "scopes": ["project:read"],
                "project_ids": []
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(
        &empty_projects,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        empty_projects.body["error"]["details"]["issues"][0]["path"],
        "/project_ids"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM personal_access_tokens")
        .fetch_one(&app.pool)
        .await
        .expect("count");
    assert_eq!(count, 1);
}

#[tokio::test]
async fn pat_authentication_scopes_read_only_allowlist_visibility_and_csrf_bypass() {
    let Some(db) = migrated_test_db_or_skip(
        "pat_authentication_scopes_read_only_allowlist_visibility_and_csrf_bypass",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let owner_id = create_account(&app, "owner@example.test", "owner").await;
    let member_id = create_account(&app, "member@example.test", "member").await;
    let owner_session = login(&app, "owner@example.test").await;
    let member_session = login(&app, "member@example.test").await;
    let project_a = create_project(&app, &owner_session, "Project A", "project-a").await;
    let project_b = create_project(&app, &owner_session, "Project B", "project-b").await;
    add_membership(&app, &owner_session, &project_a, member_id, "viewer").await;

    let create_read = create_pat(
        &app,
        &owner_session,
        "Read A",
        &["project:read"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(create_read.status, StatusCode::OK, "{}", create_read.text);
    let read_token = create_read.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let read_pat_id = create_read.body["pat"]["id"]
        .as_str()
        .expect("pat id")
        .to_owned();
    let read_uuid = Uuid::parse_str(&read_pat_id).expect("uuid");

    let get_a = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&read_token),
        None,
    )
    .await;
    assert_eq!(get_a.status, StatusCode::OK, "{}", get_a.text);
    assert!(!get_a.text.contains(&read_token));

    let last_used: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT last_used_at FROM personal_access_tokens WHERE id = $1")
            .bind(read_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("last_used_at");
    assert!(last_used.is_some());

    let get_b = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_b}"),
        bearer_headers(&read_token),
        None,
    )
    .await;
    assert_error(&get_b, StatusCode::NOT_FOUND, "not_found");

    let list = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        bearer_headers(&read_token),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let items = list.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], project_a);
    assert!(!list.text.contains(&project_b));

    let me = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers(&read_token),
        None,
    )
    .await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.text);
    assert_eq!(me.body["principal"]["kind"], "pat");
    assert_eq!(me.body["account"]["id"], owner_id.to_string());
    assert_eq!(me.body["principal"]["token_id"], read_pat_id);
    assert_eq!(me.body["principal"]["scopes"], json!(["project:read"]));
    assert_eq!(me.body["principal"]["project_ids"], json!([project_a]));
    assert_eq!(me.body["principal"]["read_only"], false);
    assert_eq!(me.body["available_projects"].as_array().unwrap().len(), 1);
    assert_eq!(me.body["available_projects"][0]["id"], project_a);
    assert!(!me.text.contains(&project_b));
    assert!(me.body.get("csrf_token").is_none());
    assert!(me.body.get("session_id").is_none());
    assert!(!me.text.contains(&read_token));

    let patch_missing_scope = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&read_token),
        Some(&json!({"name": "Should Fail"}).to_string()),
    )
    .await;
    assert_error(
        &patch_missing_scope,
        StatusCode::FORBIDDEN,
        "insufficient_scope",
    );

    let create_write = create_pat(
        &app,
        &owner_session,
        "Write A",
        &["project:read", "project:write"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(create_write.status, StatusCode::OK, "{}", create_write.text);
    let write_token = create_write.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let patch_ok = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&write_token),
        Some(&json!({"name": "Renamed By Bearer"}).to_string()),
    )
    .await;
    assert_eq!(patch_ok.status, StatusCode::OK, "{}", patch_ok.text);
    assert_eq!(patch_ok.body["name"], "Renamed By Bearer");

    let create_read_only = create_pat(
        &app,
        &owner_session,
        "Read Only",
        &["project:read", "project:write"],
        &[&project_a],
        Some(true),
        None,
    )
    .await;
    assert_eq!(
        create_read_only.status,
        StatusCode::OK,
        "{}",
        create_read_only.text
    );
    let read_only_token = create_read_only.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let read_only_patch = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&read_only_token),
        Some(&json!({"name": "No"}).to_string()),
    )
    .await;
    assert_error(
        &read_only_patch,
        StatusCode::FORBIDDEN,
        "insufficient_scope",
    );
    let read_only_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_a}/archive"),
        bearer_headers(&read_only_token),
        Some("{}"),
    )
    .await;
    assert_error(
        &read_only_archive,
        StatusCode::FORBIDDEN,
        "insufficient_scope",
    );
    let read_only_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&read_only_token),
        None,
    )
    .await;
    assert_eq!(
        read_only_get.status,
        StatusCode::OK,
        "{}",
        read_only_get.text
    );

    let hidden_creation = create_pat(
        &app,
        &member_session,
        "Hidden",
        &["project:read"],
        &[&project_b],
        None,
        None,
    )
    .await;
    assert_error(&hidden_creation, StatusCode::NOT_FOUND, "not_found");
    let denied_audit = audit_rows(&app, "token.created").await;
    assert!(
        denied_audit
            .iter()
            .any(|row| row.outcome == AuditOutcome::Denied
                && row.metadata["reason"] == "project_not_visible"),
        "denied PAT creation must be audited: {denied_audit:?}"
    );
    let member_pat_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM personal_access_tokens WHERE account_id = $1")
            .bind(member_id)
            .fetch_one(&app.pool)
            .await
            .expect("member pat count");
    assert_eq!(member_pat_count, 0);

    let viewer_pat = create_pat(
        &app,
        &member_session,
        "Read granted projects",
        &["project:read"],
        &[&project_a],
        Some(true),
        None,
    )
    .await;
    assert_eq!(viewer_pat.status, StatusCode::OK);
    let viewer_token = viewer_pat.body["token"].as_str().unwrap();
    let viewer = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers(viewer_token),
        None,
    )
    .await;
    assert_eq!(viewer.status, StatusCode::OK);
    assert_eq!(viewer.body["principal"]["kind"], "pat");
    assert_eq!(viewer.body["principal"]["read_only"], true);
    assert_eq!(viewer.body["principal"]["scopes"], json!(["project:read"]));
    assert_eq!(viewer.body["account"]["email"], "member@example.test");
    assert_eq!(
        viewer.body["available_projects"].as_array().unwrap().len(),
        1
    );
    assert_eq!(viewer.body["available_projects"][0]["id"], project_a);
    assert_eq!(viewer.body["available_projects"][0]["role"], "viewer");
    assert!(viewer.body.get("session_id").is_none());
    assert!(viewer.body.get("csrf_token").is_none());
    assert!(!viewer.text.contains(viewer_token));
    let password = send(
        &app,
        Method::POST,
        "/api/v1/auth/change-password",
        bearer_headers(viewer_token),
        Some(
            r#"{"current_password":"TEST_old_password","new_password":"TEST_new_password_value"}"#,
        ),
    )
    .await;
    assert_error(&password, StatusCode::FORBIDDEN, "insufficient_scope");

    let member_pat = create_pat(
        &app,
        &member_session,
        "Member A",
        &["project:write"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(member_pat.status, StatusCode::OK, "{}", member_pat.text);
    let member_token = member_pat.body["token"].as_str().expect("token").to_owned();
    let role_denied = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&member_token),
        Some(&json!({"name": "Role Denied"}).to_string()),
    )
    .await;
    assert_error(&role_denied, StatusCode::FORBIDDEN, "forbidden");

    let session_without_csrf = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        owner_session.read_headers(),
        Some(
            &json!({
                "name": "No CSRF",
                "scopes": ["project:read"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(&session_without_csrf, StatusCode::FORBIDDEN, "csrf_failed");

    let member_admin_scope = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        member_session.mutation_headers(),
        Some(
            &json!({
                "name": "Escalation",
                "scopes": ["ops:admin"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(&member_admin_scope, StatusCode::FORBIDDEN, "forbidden");

    let manager_pat = create_pat(
        &app,
        &owner_session,
        "Token Manager",
        &["token:manage", "project:read"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(manager_pat.status, StatusCode::OK, "{}", manager_pat.text);
    let manager_token = manager_pat.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let via_pat_ok = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        bearer_headers(&manager_token),
        Some(
            &json!({
                "name": "Child Read",
                "scopes": ["project:read"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(via_pat_ok.status, StatusCode::OK, "{}", via_pat_ok.text);
    let via_pat_scope_escalation = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        bearer_headers(&manager_token),
        Some(
            &json!({
                "name": "Child Write",
                "scopes": ["project:write"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(
        &via_pat_scope_escalation,
        StatusCode::FORBIDDEN,
        "insufficient_scope",
    );
    let via_pat_project_escalation = send(
        &app,
        Method::POST,
        "/api/v1/tokens",
        bearer_headers(&manager_token),
        Some(
            &json!({
                "name": "Child Hidden",
                "scopes": ["project:read"],
                "project_ids": [project_b]
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(
        &via_pat_project_escalation,
        StatusCode::NOT_FOUND,
        "not_found",
    );
}

#[tokio::test]
async fn pat_rotation_revocation_expiry_disabled_account_and_auth_failure_audits() {
    let Some(db) = migrated_test_db_or_skip(
        "pat_rotation_revocation_expiry_disabled_account_and_auth_failure_audits",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let _owner_id = create_account(&app, "owner@example.test", "owner").await;
    let member_id = create_account(&app, "member@example.test", "member").await;
    let owner_session = login(&app, "owner@example.test").await;
    let member_session = login(&app, "member@example.test").await;
    let project_a = create_project(&app, &owner_session, "Project A", "project-a").await;
    add_membership(&app, &owner_session, &project_a, member_id, "member").await;

    let created = create_pat(
        &app,
        &owner_session,
        "Rotating",
        &["project:read"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let old_token = created.body["token"].as_str().expect("token").to_owned();
    let pat_id = created.body["pat"]["id"]
        .as_str()
        .expect("pat id")
        .to_owned();
    let pat_uuid = Uuid::parse_str(&pat_id).expect("uuid");
    let old_hash = hash_secret(&old_token);

    let rotated = send(
        &app,
        Method::POST,
        &format!("/api/v1/tokens/{pat_id}/rotate"),
        owner_session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(rotated.status, StatusCode::OK, "{}", rotated.text);
    let new_token = rotated.body["token"]
        .as_str()
        .expect("new token")
        .to_owned();
    assert_ne!(new_token, old_token);
    assert!(new_token.starts_with("atr_pat_"));
    assert_eq!(rotated.body["pat"]["id"], pat_id);
    assert!(!rotated.text.contains(&old_token));
    let new_hash: String =
        sqlx::query_scalar("SELECT token_hash FROM personal_access_tokens WHERE id = $1")
            .bind(pat_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("hash");
    assert_eq!(new_hash, hash_secret(&new_token));
    assert_ne!(new_hash, old_hash);

    let old_use = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&old_token),
        None,
    )
    .await;
    assert_error(&old_use, StatusCode::UNAUTHORIZED, "invalid_token");
    let new_use = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&new_token),
        None,
    )
    .await;
    assert_eq!(new_use.status, StatusCode::OK, "{}", new_use.text);

    let rotated_audit = audit_rows(&app, "token.rotated").await;
    assert_eq!(rotated_audit.len(), 1);
    assert_eq!(rotated_audit[0].metadata["kind"], "pat");
    assert_eq!(rotated_audit[0].metadata["token_id"], pat_id);
    assert_audit_secret_absent(&rotated_audit, &old_token);
    assert_audit_secret_absent(&rotated_audit, &new_token);

    let revoked = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{pat_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::OK, "{}", revoked.text);
    let revoked_at = revoked.body["pat"]["revoked_at"]
        .as_str()
        .expect("revoked_at")
        .to_owned();
    let revoked_use = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&new_token),
        None,
    )
    .await;
    assert_error(&revoked_use, StatusCode::UNAUTHORIZED, "invalid_token");

    let revoked_again = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{pat_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        revoked_again.status,
        StatusCode::OK,
        "{}",
        revoked_again.text
    );
    assert_eq!(revoked_again.body["pat"]["revoked_at"], revoked_at);
    let revoked_audit = audit_rows(&app, "token.revoked").await;
    assert_eq!(revoked_audit.len(), 1);
    assert_audit_secret_absent(&revoked_audit, &new_token);

    let list_default = send(
        &app,
        Method::GET,
        "/api/v1/tokens",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_default.status, StatusCode::OK, "{}", list_default.text);
    assert_eq!(
        list_default.body["items"].as_array().expect("items").len(),
        0
    );
    let list_revoked = send(
        &app,
        Method::GET,
        "/api/v1/tokens?include_revoked=true",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_revoked.status, StatusCode::OK, "{}", list_revoked.text);
    assert_eq!(
        list_revoked.body["items"].as_array().expect("items").len(),
        1
    );
    assert_eq!(list_revoked.body["items"][0]["id"], pat_id);

    let auth_failed = audit_rows(&app, "token.auth_failed").await;
    assert!(auth_failed.iter().any(|row| {
        row.metadata["reason"] == "revoked"
            && row.metadata["kind"] == "pat"
            && row.metadata["token_id"] == pat_id
    }));
    assert_audit_secret_absent(&auth_failed, &new_token);
    assert_audit_secret_absent(&auth_failed, &old_token);

    let cross_created = create_pat(
        &app,
        &owner_session,
        "Cross",
        &["project:read"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(
        cross_created.status,
        StatusCode::OK,
        "{}",
        cross_created.text
    );
    let cross_id = cross_created.body["pat"]["id"]
        .as_str()
        .expect("cross id")
        .to_owned();
    let cross_revoke = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/tokens/{cross_id}"),
        member_session.mutation_headers(),
        None,
    )
    .await;
    assert_error(&cross_revoke, StatusCode::NOT_FOUND, "not_found");

    let expires_at = format_timestamp(fixed_start() + Duration::hours(1));
    let expiring = create_pat(
        &app,
        &owner_session,
        "Expiring",
        &["project:read"],
        &[&project_a],
        None,
        Some(&expires_at),
    )
    .await;
    assert_eq!(expiring.status, StatusCode::OK, "{}", expiring.text);
    let exp_token = expiring.body["token"].as_str().expect("token").to_owned();
    let before_expiry = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&exp_token),
        None,
    )
    .await;
    assert_eq!(
        before_expiry.status,
        StatusCode::OK,
        "{}",
        before_expiry.text
    );
    app.clock.advance(Duration::hours(2));
    let expired_use = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&exp_token),
        None,
    )
    .await;
    assert_error(&expired_use, StatusCode::UNAUTHORIZED, "invalid_token");
    let auth_failed = audit_rows(&app, "token.auth_failed").await;
    assert!(auth_failed.iter().any(|row| {
        row.metadata["reason"] == "expired"
            && row.metadata["kind"] == "pat"
            && row.metadata.get("token_prefix").is_some()
    }));
    assert_audit_secret_absent(&auth_failed, &exp_token);

    let member_created = create_pat(
        &app,
        &member_session,
        "Member",
        &["project:read"],
        &[&project_a],
        None,
        None,
    )
    .await;
    assert_eq!(
        member_created.status,
        StatusCode::OK,
        "{}",
        member_created.text
    );
    let member_token = member_created.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    sqlx::query("UPDATE accounts SET status = 'disabled' WHERE id = $1")
        .bind(member_id)
        .execute(&app.pool)
        .await
        .expect("disable member");
    let disabled_use = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_a}"),
        bearer_headers(&member_token),
        None,
    )
    .await;
    assert_error(&disabled_use, StatusCode::UNAUTHORIZED, "invalid_token");
    let auth_failed = audit_rows(&app, "token.auth_failed").await;
    assert!(auth_failed.iter().any(|row| {
        row.metadata["reason"] == "account_disabled" && row.metadata["kind"] == "pat"
    }));
    assert_audit_secret_absent(&auth_failed, &member_token);

    let unknown_token = generate_token(TokenKind::Pat)
        .expect("generate unknown token")
        .token;
    let unknown_use = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers(&unknown_token),
        None,
    )
    .await;
    assert_error(&unknown_use, StatusCode::UNAUTHORIZED, "invalid_token");
    assert!(!unknown_use.text.contains(&unknown_token));
    assert_eq!(
        unknown_use.header(header::WWW_AUTHENTICATE.as_str()),
        Some("Bearer realm=\"atrium\", error=\"invalid_token\"")
    );
    let auth_failed = audit_rows(&app, "token.auth_failed").await;
    assert!(
        auth_failed
            .iter()
            .any(|row| row.metadata["reason"] == "unknown_token")
    );
    assert_audit_secret_absent(&auth_failed, &unknown_token);

    let malformed_use = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers("atr_pat_short"),
        None,
    )
    .await;
    assert_error(&malformed_use, StatusCode::UNAUTHORIZED, "invalid_token");
    let auth_failed = audit_rows(&app, "token.auth_failed").await;
    assert!(
        auth_failed
            .iter()
            .any(|row| row.metadata["reason"] == "malformed_token")
    );
}

#[tokio::test]
async fn agent_token_admin_worker_route_restriction_rotation_and_last_used() {
    let Some(db) = migrated_test_db_or_skip(
        "agent_token_admin_worker_route_restriction_rotation_and_last_used",
    )
    .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let owner_id = create_account(&app, "owner@example.test", "owner").await;
    let manager_id = create_account(&app, "manager@example.test", "member").await;
    let member_id = create_account(&app, "member@example.test", "member").await;
    let owner_session = login(&app, "owner@example.test").await;
    let manager_session = login(&app, "manager@example.test").await;
    let member_session = login(&app, "member@example.test").await;
    let project_a = create_project(&app, &owner_session, "Project A", "project-a").await;
    let project_b = create_project(&app, &owner_session, "Project B", "project-b").await;
    add_membership(&app, &owner_session, &project_a, manager_id, "manager").await;
    add_membership(&app, &owner_session, &project_a, member_id, "member").await;

    let created = create_agent_token(
        &app,
        &owner_session,
        "Worker 1",
        &["worker:claim", "worker:heartbeat"],
        &[&project_a],
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    let token_a = created.body["token"].as_str().expect("token").to_owned();
    assert!(token_a.starts_with("atr_agt_"));
    assert_eq!(token_a.len(), "atr_agt_".len() + 43);
    let agent_token_id = created.body["agent_token"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let agent_token_uuid = Uuid::parse_str(&agent_token_id).expect("uuid");
    let token_prefix = created.body["agent_token"]["token_prefix"]
        .as_str()
        .expect("prefix");
    assert!(token_prefix.starts_with("atr_agt_"));
    assert!(token_a.starts_with(token_prefix));
    assert_eq!(
        created.body["agent_token"]["created_by"],
        owner_id.to_string()
    );
    assert_eq!(
        created.body["agent_token"]["project_ids"],
        json!([project_a])
    );
    assert_eq!(
        created.body["agent_token"]["scopes"],
        json!(["worker:claim", "worker:heartbeat"])
    );
    assert!(created.body["agent_token"].get("token").is_none());
    let stored_hash: String =
        sqlx::query_scalar("SELECT token_hash FROM agent_tokens WHERE id = $1")
            .bind(agent_token_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("hash");
    assert_eq!(stored_hash, hash_secret(&token_a));
    let raw_row: String =
        sqlx::query_scalar("SELECT row_to_json(t)::text FROM agent_tokens t WHERE t.id = $1")
            .bind(agent_token_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("raw");
    assert!(!raw_row.contains(&token_a));
    let created_audit = audit_rows(&app, "token.created").await;
    assert!(
        created_audit
            .iter()
            .any(|row| row.metadata["kind"] == "agent_token"
                && row.metadata["token_id"] == agent_token_id)
    );
    assert_audit_secret_absent(&created_audit, &token_a);

    let owner_list = send(
        &app,
        Method::GET,
        "/api/v1/agent-tokens",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(owner_list.status, StatusCode::OK, "{}", owner_list.text);
    assert_eq!(owner_list.body["items"].as_array().expect("items").len(), 1);
    assert_eq!(owner_list.body["items"][0]["id"], agent_token_id);
    assert!(!owner_list.text.contains(&token_a));
    let alias_list = send(
        &app,
        Method::GET,
        "/api/v1/admin/agent-tokens",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(alias_list.status, StatusCode::OK, "{}", alias_list.text);
    assert_eq!(alias_list.body["items"].as_array().expect("items").len(), 1);

    let member_create = create_agent_token(
        &app,
        &member_session,
        "Nope",
        &["worker:claim"],
        &[&project_a],
    )
    .await;
    assert_error(&member_create, StatusCode::FORBIDDEN, "forbidden");
    let created_audit = audit_rows(&app, "token.created").await;
    assert!(created_audit.iter().any(|row| {
        row.outcome == AuditOutcome::Denied && row.metadata["reason"] == "forbidden"
    }));

    let manager_create = create_agent_token(
        &app,
        &manager_session,
        "Manager Worker",
        &["worker:claim"],
        &[&project_a],
    )
    .await;
    assert_eq!(
        manager_create.status,
        StatusCode::OK,
        "{}",
        manager_create.text
    );
    let token_manager = manager_create.body["token"]
        .as_str()
        .expect("token")
        .to_owned();
    let manager_token_id = manager_create.body["agent_token"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let manager_hidden = create_agent_token(
        &app,
        &manager_session,
        "Hidden Worker",
        &["worker:claim"],
        &[&project_b],
    )
    .await;
    assert_error(&manager_hidden, StatusCode::NOT_FOUND, "not_found");

    let token_b_response = create_agent_token(
        &app,
        &owner_session,
        "Worker B",
        &["worker:claim", "worker:heartbeat"],
        &[&project_b],
    )
    .await;
    assert_eq!(
        token_b_response.status,
        StatusCode::OK,
        "{}",
        token_b_response.text
    );
    let token_b_id = token_b_response.body["agent_token"]["id"]
        .as_str()
        .expect("id")
        .to_owned();

    let manager_list = send(
        &app,
        Method::GET,
        "/api/v1/agent-tokens",
        manager_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(manager_list.status, StatusCode::OK, "{}", manager_list.text);
    let ids: Vec<&str> = manager_list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(ids.contains(&agent_token_id.as_str()));
    assert!(ids.contains(&manager_token_id.as_str()));
    assert!(!ids.contains(&token_b_id.as_str()));

    let me_denied = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers(&token_a),
        None,
    )
    .await;
    assert_error(&me_denied, StatusCode::FORBIDDEN, "insufficient_scope");
    let projects_denied = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        bearer_headers(&token_a),
        None,
    )
    .await;
    assert_error(
        &projects_denied,
        StatusCode::FORBIDDEN,
        "insufficient_scope",
    );
    let worker_stub = send(
        &app,
        Method::GET,
        "/api/v1/worker/stub",
        bearer_headers(&token_a),
        None,
    )
    .await;
    assert_error(&worker_stub, StatusCode::NOT_FOUND, "not_found");
    let last_used: Option<OffsetDateTime> =
        sqlx::query_scalar("SELECT last_used_at FROM agent_tokens WHERE id = $1")
            .bind(agent_token_uuid)
            .fetch_one(&app.pool)
            .await
            .expect("last_used_at");
    assert!(last_used.is_some());
    let route_denied = audit_rows(&app, "agent_token.route_denied").await;
    assert!(route_denied.len() >= 2);
    assert!(
        route_denied
            .iter()
            .all(|row| row.outcome == AuditOutcome::Denied)
    );
    assert!(
        route_denied
            .iter()
            .any(|row| row.metadata["path"] == "/api/v1/auth/me")
    );
    assert!(
        route_denied
            .iter()
            .any(|row| row.metadata["path"] == "/api/v1/projects")
    );
    assert_audit_secret_absent(&route_denied, &token_a);

    let wrong_worker_scope = send(
        &app,
        Method::POST,
        "/api/v1/worker/heartbeat",
        bearer_headers(&token_manager),
        Some("{}"),
    )
    .await;
    assert_error(
        &wrong_worker_scope,
        StatusCode::FORBIDDEN,
        "insufficient_scope",
    );

    let rotated = send(
        &app,
        Method::POST,
        &format!("/api/v1/agent-tokens/{agent_token_id}/rotate"),
        owner_session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(rotated.status, StatusCode::OK, "{}", rotated.text);
    let rotated_token = rotated.body["token"].as_str().expect("token").to_owned();
    assert!(rotated_token.starts_with("atr_agt_"));
    assert_ne!(rotated_token, token_a);
    assert_eq!(rotated.body["agent_token"]["id"], agent_token_id);
    let old_use = send(
        &app,
        Method::GET,
        "/api/v1/worker/stub",
        bearer_headers(&token_a),
        None,
    )
    .await;
    assert_error(&old_use, StatusCode::UNAUTHORIZED, "invalid_token");
    let new_use = send(
        &app,
        Method::GET,
        "/api/v1/worker/stub",
        bearer_headers(&rotated_token),
        None,
    )
    .await;
    assert_error(&new_use, StatusCode::NOT_FOUND, "not_found");
    let rotated_audit = audit_rows(&app, "token.rotated").await;
    assert_eq!(rotated_audit.len(), 1);
    assert_audit_secret_absent(&rotated_audit, &token_a);
    assert_audit_secret_absent(&rotated_audit, &rotated_token);

    let manager_rotate_hidden = send(
        &app,
        Method::POST,
        &format!("/api/v1/agent-tokens/{token_b_id}/rotate"),
        manager_session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_error(&manager_rotate_hidden, StatusCode::NOT_FOUND, "not_found");

    let revoked = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/agent-tokens/{agent_token_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(revoked.status, StatusCode::OK, "{}", revoked.text);
    let revoked_at = revoked.body["agent_token"]["revoked_at"]
        .as_str()
        .expect("revoked_at")
        .to_owned();
    let revoked_use = send(
        &app,
        Method::GET,
        "/api/v1/worker/stub",
        bearer_headers(&rotated_token),
        None,
    )
    .await;
    assert_error(&revoked_use, StatusCode::UNAUTHORIZED, "invalid_token");
    let revoked_again = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/agent-tokens/{agent_token_id}"),
        owner_session.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(
        revoked_again.status,
        StatusCode::OK,
        "{}",
        revoked_again.text
    );
    assert_eq!(revoked_again.body["agent_token"]["revoked_at"], revoked_at);
    let revoked_audit = audit_rows(&app, "token.revoked").await;
    let revoked_for_token: Vec<_> = revoked_audit
        .iter()
        .filter(|row| row.target_id == Some(agent_token_uuid))
        .collect();
    assert_eq!(revoked_for_token.len(), 1);
    assert_audit_secret_absent(&revoked_audit, &rotated_token);

    let list_default = send(
        &app,
        Method::GET,
        "/api/v1/agent-tokens",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_default.status, StatusCode::OK, "{}", list_default.text);
    let default_ids: Vec<&str> = list_default.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(!default_ids.contains(&agent_token_id.as_str()));
    let list_revoked = send(
        &app,
        Method::GET,
        "/api/v1/agent-tokens?include_revoked=true",
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(list_revoked.status, StatusCode::OK, "{}", list_revoked.text);
    let revoked_ids: Vec<&str> = list_revoked.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["id"].as_str())
        .collect();
    assert!(revoked_ids.contains(&agent_token_id.as_str()));

    let bad_scope = send(
        &app,
        Method::POST,
        "/api/v1/agent-tokens",
        owner_session.mutation_headers(),
        Some(
            &json!({
                "name": "Bad",
                "scopes": ["project:read"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(
        &bad_scope,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        bad_scope.body["error"]["details"]["issues"][0]["path"],
        "/scopes/0"
    );
    let alias_created = send(
        &app,
        Method::POST,
        "/api/v1/admin/agent-tokens",
        owner_session.mutation_headers(),
        Some(
            &json!({
                "name": "Alias Worker",
                "scopes": ["worker:claim"],
                "project_ids": [project_a]
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(
        alias_created.status,
        StatusCode::OK,
        "{}",
        alias_created.text
    );
    assert!(
        alias_created.body["token"]
            .as_str()
            .is_some_and(|token| token.starts_with("atr_agt_"))
    );
}

#[tokio::test]
async fn token_auth_failure_rate_limit_returns_429_with_retry_after() {
    let Some(db) =
        migrated_test_db_or_skip("token_auth_failure_rate_limit_returns_429_with_retry_after")
            .await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let unknown_token = generate_token(TokenKind::Pat)
        .expect("generate unknown token")
        .token;
    for attempt in 0..10 {
        let response = send(
            &app,
            Method::GET,
            "/api/v1/auth/me",
            bearer_headers(&unknown_token),
            None,
        )
        .await;
        assert_eq!(
            response.status,
            StatusCode::UNAUTHORIZED,
            "attempt {attempt}: {}",
            response.text
        );
        assert_error(&response, StatusCode::UNAUTHORIZED, "invalid_token");
    }
    let limited = send(
        &app,
        Method::GET,
        "/api/v1/auth/me",
        bearer_headers(&unknown_token),
        None,
    )
    .await;
    assert_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(limited.header(header::RETRY_AFTER.as_str()).is_some());
    assert!(
        limited.body["error"]["details"]["retry_after_ms"]
            .as_u64()
            .is_some_and(|value| value > 0)
    );
    assert!(!limited.text.contains(&unknown_token));
    let rate_audit = audit_rows(&app, "auth.rate_limited").await;
    assert!(
        rate_audit
            .iter()
            .any(|row| row.outcome == AuditOutcome::Denied
                && row.metadata["scope"] == "token_auth")
    );
    assert_audit_secret_absent(&rate_audit, &unknown_token);
    let failed_audit = audit_rows(&app, "token.auth_failed").await;
    assert_eq!(failed_audit.len(), 10);
    assert_audit_secret_absent(&failed_audit, &unknown_token);
}
