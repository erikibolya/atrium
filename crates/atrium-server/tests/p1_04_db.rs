//! P1-04 real-PostgreSQL integration tests: project lifecycle/settings/archive, memberships,
//! role/agent records, full role matrix, 404 vs 403 isolation, last-manager concurrency, audit
//! persistence, CSRF/disabled-account behavior and worker registration schema constraints.

#![allow(clippy::too_many_lines)]

mod support;

use std::collections::BTreeSet;
use std::sync::Arc;

use atrium_contracts::projects::ProjectRole;
use atrium_server::AppState;
use atrium_server::audit::{AuditAction, AuditQuery, AuditRepository};
use atrium_server::auth::{AuthConfig, ManualClock, PasswordHasher};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

use support::db::{TestDatabase, migrated_test_db_or_skip};

const PASSWORD: &str = "TEST_P104_Password!Value";
const FIXED_START_UNIX: i64 = 1_800_000_000;

struct TestApp {
    router: Router,
    state: AppState,
    pool: PgPool,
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
        let clock = Arc::new(ManualClock::new(
            OffsetDateTime::from_unix_timestamp(FIXED_START_UNIX).expect("fixed timestamp"),
        ));
        let state = AppState::with_auth(pool.clone(), config, auth_config, clock);
        let router = build_router(state.clone());
        Self {
            router,
            state,
            pool,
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
    fn request_id(&self) -> Uuid {
        let header_value = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id header");
        Uuid::parse_str(header_value).expect("request id UUID")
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
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::from(body.unwrap_or_default().to_owned()))
        .expect("build request");
    *request.headers_mut() = headers;
    let response = app
        .router
        .clone()
        .oneshot(request)
        .await
        .expect("infallible response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 2 * 1024 * 1024)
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

fn assert_error(response: &TestResponse, status: StatusCode, code: &str) -> Uuid {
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
    let request_id = Uuid::parse_str(header_value).expect("request id UUID");
    assert_eq!(request_id.get_version_num(), 7);
    assert_eq!(
        response
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    request_id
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
    panic!("missing Set-Cookie {name} in {}", response.text);
}

async fn create_account(app: &TestApp, email: &str, global_role: &str, status: &str) -> Uuid {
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
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(email)
    .bind(format!("User {email}"))
    .bind(password_hash)
    .bind(global_role)
    .bind(status)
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

async fn create_project(app: &TestApp, session: &Session, body: Value) -> Value {
    let response = send(
        app,
        Method::POST,
        "/api/v1/projects",
        session.mutation_headers(),
        Some(&body.to_string()),
    )
    .await;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "create project failed: {}",
        response.text
    );
    response.body
}

async fn add_membership(
    app: &TestApp,
    session: &Session,
    project_id: &str,
    account_id: Uuid,
    role: ProjectRole,
) -> TestResponse {
    let role = match role {
        ProjectRole::Manager => "manager",
        ProjectRole::Member => "member",
        ProjectRole::Viewer => "viewer",
        ProjectRole::Tester => "tester",
    };
    send(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/memberships"),
        session.mutation_headers(),
        Some(&json!({"account_id": account_id, "role": role}).to_string()),
    )
    .await
}

async fn project_audit_rows(
    app: &TestApp,
    project_id: Uuid,
    action: Option<&str>,
) -> Vec<atrium_server::audit::AuditEventRow> {
    AuditRepository::new(app.pool.clone())
        .list(&AuditQuery {
            project_id: Some(project_id),
            action: action.map(str::to_owned),
            limit: Some(200),
            ..AuditQuery::default()
        })
        .await
        .expect("list audit rows")
        .events
}

#[tokio::test]
async fn project_lifecycle_settings_archive_and_visibility() {
    let Some(db) =
        migrated_test_db_or_skip("project_lifecycle_settings_archive_and_visibility").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let _owner = create_account(&app, "owner@example.test", "owner", "active").await;
    let _admin = create_account(&app, "admin@example.test", "admin", "active").await;
    let creator = create_account(&app, "creator@example.test", "member", "active").await;
    let outsider = create_account(&app, "outsider@example.test", "member", "active").await;
    let owner_session = login(&app, "owner@example.test").await;
    let admin_session = login(&app, "admin@example.test").await;
    let creator_session = login(&app, "creator@example.test").await;
    let outsider_session = login(&app, "outsider@example.test").await;

    let create_response = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        creator_session.mutation_headers(),
        Some(
            &json!({
                "name": "Alpha Build",
                "slug": "alpha-build",
                "description": "Initial description",
                "default_branch": "dev",
                "repository_url": "https://example.test/repo.git",
                "verify_command": "cargo test --all",
                "review_policy": "full_autonomy",
                "settings": {"budget": {"daily_micros": 1000}, "theme": "dark"}
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(
        create_response.status,
        StatusCode::OK,
        "{}",
        create_response.text
    );
    let project = create_response.body.clone();
    let project_id = project["id"].as_str().expect("project id").to_owned();
    assert_eq!(project["name"], "Alpha Build");
    assert_eq!(project["slug"], "alpha-build");
    assert_eq!(project["description"], "Initial description");
    assert_eq!(project["status"], "active");
    assert!(project.get("archived_at").is_none());
    assert_eq!(project["default_branch"], "dev");
    assert_eq!(project["repository_url"], "https://example.test/repo.git");
    assert_eq!(project["verify_command"], "cargo test --all");
    assert_eq!(project["review_policy"], "full_autonomy");
    assert_eq!(project["settings"]["budget"]["daily_micros"], 1000);
    assert_eq!(project["created_by"], creator.to_string());
    assert_eq!(project["revision"], 1);
    assert_eq!(
        create_response
            .headers
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok()),
        Some("W/\"1\"")
    );
    let created_request_id = create_response.request_id();

    // Persisted state: project, creator manager membership, seeded system roles and audit row.
    let stored: (String, String, String, String) = sqlx::query_as(
        "SELECT slug, review_policy, verify_command, settings->'theme' #>> '{}' \
         FROM projects WHERE id = $1",
    )
    .bind(Uuid::parse_str(&project_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .expect("stored project");
    assert_eq!(stored.0, "alpha-build");
    assert_eq!(stored.1, "full_autonomy");
    assert_eq!(stored.2, "cargo test --all");
    assert_eq!(stored.3, "dark");
    let creator_role: String = sqlx::query_scalar(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(Uuid::parse_str(&project_id).unwrap())
    .bind(creator)
    .fetch_one(&app.pool)
    .await
    .expect("creator membership");
    assert_eq!(creator_role, "manager");
    let seeded: Vec<(String, bool)> =
        sqlx::query_as("SELECT key, system FROM roles WHERE project_id = $1 ORDER BY key")
            .bind(Uuid::parse_str(&project_id).unwrap())
            .fetch_all(&app.pool)
            .await
            .expect("seeded roles");
    assert_eq!(
        seeded,
        vec![
            ("designer".to_owned(), true),
            ("orchestrator".to_owned(), true),
            ("programmer".to_owned(), true),
            ("qa".to_owned(), true),
            ("reviewer".to_owned(), true),
        ]
    );
    let audit_rows = project_audit_rows(
        &app,
        Uuid::parse_str(&project_id).unwrap(),
        Some("project.created"),
    )
    .await;
    assert_eq!(audit_rows.len(), 1);
    assert_eq!(audit_rows[0].actor_account_id, Some(creator));
    assert_eq!(audit_rows[0].request_id, Some(created_request_id));
    assert_eq!(audit_rows[0].target_type.as_deref(), Some("project"));
    assert_eq!(
        audit_rows[0].outcome,
        atrium_server::audit::AuditOutcome::Success
    );

    // Duplicate slug and validation failures.
    let duplicate = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        owner_session.mutation_headers(),
        Some(&json!({"name": "Duplicate", "slug": "alpha-build"}).to_string()),
    )
    .await;
    assert_error(&duplicate, StatusCode::CONFLICT, "conflict");
    let invalid_slug = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        owner_session.mutation_headers(),
        Some(&json!({"name": "Bad", "slug": "Bad Slug"}).to_string()),
    )
    .await;
    assert_error(
        &invalid_slug,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let invalid_branch = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        owner_session.mutation_headers(),
        Some(&json!({"name": "Bad", "default_branch": "bad branch"}).to_string()),
    )
    .await;
    assert_error(
        &invalid_branch,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let invalid_repo = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        owner_session.mutation_headers(),
        Some(&json!({"name": "Bad", "repository_url": "ftp://example.test/repo"}).to_string()),
    )
    .await;
    assert_error(
        &invalid_repo,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let invalid_verify = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        owner_session.mutation_headers(),
        Some(&json!({"name": "Bad", "verify_command": "   "}).to_string()),
    )
    .await;
    assert_error(
        &invalid_verify,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    // Derived slug defaults and explicit default branch/review policy.
    let derived = create_project(&app, &owner_session, json!({"name": "Beta Project"})).await;
    assert_eq!(derived["slug"], "beta-project");
    assert_eq!(derived["default_branch"], "dev");
    assert_eq!(derived["review_policy"], "human_approval");
    assert!(derived.get("description").is_none());
    assert_eq!(derived["settings"], json!({}));
    let derived_duplicate = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        owner_session.mutation_headers(),
        Some(&json!({"name": "Beta Project"}).to_string()),
    )
    .await;
    assert_error(&derived_duplicate, StatusCode::CONFLICT, "conflict");

    // Visibility/list policy: global admins without membership see the project; non-members 404.
    let owner_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        owner_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(owner_get.status, StatusCode::OK);
    assert_eq!(owner_get.body["id"], project_id);
    let admin_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        admin_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(admin_get.status, StatusCode::OK);
    let outsider_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    assert_error(&outsider_get, StatusCode::NOT_FOUND, "not_found");
    assert!(!outsider_get.text.contains("Alpha Build"));
    let outsider_patch = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        outsider_session.mutation_headers(),
        Some(&json!({"name": "Hijacked"}).to_string()),
    )
    .await;
    assert_error(&outsider_patch, StatusCode::NOT_FOUND, "not_found");
    let outsider_roles = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/roles"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    assert_error(&outsider_roles, StatusCode::NOT_FOUND, "not_found");
    let creator_list = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        creator_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(creator_list.status, StatusCode::OK);
    let creator_ids: Vec<&str> = creator_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert!(creator_ids.contains(&project_id.as_str()));
    assert_eq!(creator_ids.len(), 1);
    let owner_list = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        owner_session.read_headers(),
        None,
    )
    .await;
    let owner_ids: Vec<&str> = owner_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(owner_ids.len(), 2);
    assert!(owner_ids.contains(&project_id.as_str()));
    assert!(owner_ids.contains(&derived["id"].as_str().unwrap()));
    let outsider_list = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        outsider_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(outsider_list.body["items"].as_array().unwrap().len(), 0);

    // Update settings, clearing nullable fields, revision handling and audit.
    let update = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        creator_session.mutation_headers(),
        Some(
            &json!({
                "name": "Alpha Renamed",
                "description": null,
                "repository_url": null,
                "verify_command": null,
                "default_branch": "release",
                "review_policy": "human_approval",
                "settings": {"budget": {"daily_micros": 2000}},
                "expected_revision": 1
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(update.status, StatusCode::OK, "{}", update.text);
    assert_eq!(update.body["name"], "Alpha Renamed");
    assert!(update.body.get("description").is_none());
    assert!(update.body.get("repository_url").is_none());
    assert!(update.body.get("verify_command").is_none());
    assert_eq!(update.body["default_branch"], "release");
    assert_eq!(update.body["review_policy"], "human_approval");
    assert_eq!(update.body["settings"]["budget"]["daily_micros"], 2000);
    assert_eq!(update.body["revision"], 2);
    assert_eq!(
        update
            .headers
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok()),
        Some("W/\"2\"")
    );
    let updated_rows = project_audit_rows(
        &app,
        Uuid::parse_str(&project_id).unwrap(),
        Some("project.updated"),
    )
    .await;
    assert_eq!(updated_rows.len(), 1);
    assert_eq!(updated_rows[0].metadata["fields"][0], "name");

    let stale_revision = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        creator_session.mutation_headers(),
        Some(&json!({"name": "Nope", "expected_revision": 1}).to_string()),
    )
    .await;
    assert_error(&stale_revision, StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_revision.body["error"]["details"]["revision"], 2);
    let mut if_match_headers = creator_session.mutation_headers();
    if_match_headers.insert(header::IF_MATCH, HeaderValue::from_static("W/\"1\""));
    let stale_if_match = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        if_match_headers,
        Some(&json!({"name": "Nope"}).to_string()),
    )
    .await;
    assert_error(&stale_if_match, StatusCode::CONFLICT, "revision_conflict");
    let empty_update = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        creator_session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_error(
        &empty_update,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let unknown_field = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        creator_session.mutation_headers(),
        Some(&json!({"name": "X", "global_role": "owner"}).to_string()),
    )
    .await;
    assert_error(&unknown_field, StatusCode::BAD_REQUEST, "malformed_request");

    // Archive: soft archive audited, later mutations 409, reads and archived filter still work.
    let archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/archive"),
        creator_session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(archive.status, StatusCode::OK, "{}", archive.text);
    assert_eq!(archive.body["status"], "archived");
    assert_eq!(archive.body["revision"], 3);
    assert!(archive.body["archived_at"].is_string());
    let archived_rows = project_audit_rows(
        &app,
        Uuid::parse_str(&project_id).unwrap(),
        Some("project.archived"),
    )
    .await;
    assert_eq!(archived_rows.len(), 1);
    let stored_status: String = sqlx::query_scalar("SELECT status FROM projects WHERE id = $1")
        .bind(Uuid::parse_str(&project_id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(stored_status, "archived");

    let read_archived = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        creator_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(read_archived.status, StatusCode::OK);
    let patch_archived = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        creator_session.mutation_headers(),
        Some(&json!({"name": "Too late"}).to_string()),
    )
    .await;
    assert_error(&patch_archived, StatusCode::CONFLICT, "conflict");
    let archive_again = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/archive"),
        creator_session.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_error(&archive_again, StatusCode::CONFLICT, "conflict");
    let member_after_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/memberships"),
        creator_session.mutation_headers(),
        Some(&json!({"account_id": outsider, "role": "viewer"}).to_string()),
    )
    .await;
    assert_error(&member_after_archive, StatusCode::CONFLICT, "conflict");
    let role_after_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/roles"),
        creator_session.mutation_headers(),
        Some(&json!({"key": "late_role", "name": "Late"}).to_string()),
    )
    .await;
    assert_error(&role_after_archive, StatusCode::CONFLICT, "conflict");

    let active_only = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        creator_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(active_only.body["items"].as_array().unwrap().len(), 0);
    let archived_only = send(
        &app,
        Method::GET,
        "/api/v1/projects?status=archived",
        creator_session.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived_only.status, StatusCode::OK);
    assert_eq!(archived_only.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(archived_only.body["items"][0]["id"], project_id);
    let archived_outsider = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        outsider_session.read_headers(),
        None,
    )
    .await;
    assert_error(&archived_outsider, StatusCode::NOT_FOUND, "not_found");

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn role_matrix_and_project_isolation_across_endpoints() {
    let Some(db) =
        migrated_test_db_or_skip("role_matrix_and_project_isolation_across_endpoints").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let _owner = create_account(&app, "matrix-owner@example.test", "owner", "active").await;
    let _admin = create_account(&app, "matrix-admin@example.test", "admin", "active").await;
    let _manager = create_account(&app, "matrix-manager@example.test", "member", "active").await;
    let _member = create_account(&app, "matrix-member@example.test", "member", "active").await;
    let _viewer = create_account(&app, "matrix-viewer@example.test", "member", "active").await;
    let _tester = create_account(&app, "matrix-tester@example.test", "member", "active").await;
    let _outsider = create_account(&app, "matrix-outsider@example.test", "member", "active").await;
    let target1 = create_account(&app, "matrix-target1@example.test", "member", "active").await;
    let target2 = create_account(&app, "matrix-target2@example.test", "member", "active").await;

    let owner = login(&app, "matrix-owner@example.test").await;
    let admin = login(&app, "matrix-admin@example.test").await;
    let manager = login(&app, "matrix-manager@example.test").await;
    let member = login(&app, "matrix-member@example.test").await;
    let viewer = login(&app, "matrix-viewer@example.test").await;
    let tester = login(&app, "matrix-tester@example.test").await;
    let outsider = login(&app, "matrix-outsider@example.test").await;

    let project = create_project(&app, &manager, json!({"name": "Matrix Project"})).await;
    let project_id = project["id"].as_str().unwrap().to_owned();
    let member_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM accounts WHERE email = 'matrix-member@example.test'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let viewer_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM accounts WHERE email = 'matrix-viewer@example.test'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let tester_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM accounts WHERE email = 'matrix-tester@example.test'",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    for (account_id, role) in [
        (member_id, ProjectRole::Member),
        (viewer_id, ProjectRole::Viewer),
        (tester_id, ProjectRole::Tester),
    ] {
        let response = add_membership(&app, &manager, &project_id, account_id, role).await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }

    let fresh = send(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        HeaderMap::new(),
        Some(&json!({"email":"matrix-member@example.test","password":PASSWORD}).to_string()),
    )
    .await;
    assert_eq!(fresh.status, StatusCode::OK);
    assert_eq!(fresh.body["available_projects"][0]["role"], "member");
    for (session, role) in [
        (&member, "member"),
        (&tester, "tester"),
        (&viewer, "viewer"),
        (&manager, "manager"),
        (&outsider, ""),
    ] {
        let current = send(
            &app,
            Method::GET,
            "/api/v1/auth/session",
            session.read_headers(),
            None,
        )
        .await;
        assert_eq!(current.status, StatusCode::OK);
        let projects = current.body["available_projects"].as_array().unwrap();
        if role.is_empty() {
            assert_eq!(projects.len(), 0);
        } else {
            assert_eq!(projects.len(), 1);
            assert_eq!(projects[0]["id"], project_id);
            assert_eq!(projects[0]["role"], role);
        }
    }

    let project_roles: [(&str, &Session); 7] = [
        ("owner", &owner),
        ("admin", &admin),
        ("manager", &manager),
        ("member", &member),
        ("viewer", &viewer),
        ("tester", &tester),
        ("outsider", &outsider),
    ];

    // GET project/memberships/roles/agents: every project role and admins allowed; outsider 404.
    for (name, session) in project_roles {
        let expected_get = if name == "outsider" {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::OK
        };
        for path in [
            format!("/api/v1/projects/{project_id}"),
            format!("/api/v1/projects/{project_id}/memberships"),
            format!("/api/v1/projects/{project_id}/roles"),
            format!("/api/v1/projects/{project_id}/agents"),
        ] {
            let response = send(&app, Method::GET, &path, session.read_headers(), None).await;
            assert_eq!(
                response.status, expected_get,
                "{name} GET {path}: {}",
                response.text
            );
            if name == "outsider" {
                assert_error(&response, StatusCode::NOT_FOUND, "not_found");
            }
        }
    }

    // Project update: owner/admin/manager allowed; member/viewer/tester 403; outsider 404.
    for (name, session) in project_roles {
        let response = send(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project_id}"),
            session.mutation_headers(),
            Some(&json!({"description": format!("updated by {name}")}).to_string()),
        )
        .await;
        match name {
            "owner" | "admin" | "manager" => {
                assert_eq!(response.status, StatusCode::OK, "{name}: {}", response.text);
            }
            "outsider" => {
                assert_error(&response, StatusCode::NOT_FOUND, "not_found");
            }
            _ => {
                assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
            }
        }
    }

    // Membership add: manager+ allowed; member/viewer/tester 403; outsider 404.
    let target_owner =
        create_account(&app, "matrix-target-owner@example.test", "member", "active").await;
    let target_admin =
        create_account(&app, "matrix-target-admin@example.test", "member", "active").await;
    for (name, session, target, expected) in [
        ("member", &member, target1, StatusCode::FORBIDDEN),
        ("viewer", &viewer, target1, StatusCode::FORBIDDEN),
        ("tester", &tester, target1, StatusCode::FORBIDDEN),
        ("outsider", &outsider, target1, StatusCode::NOT_FOUND),
        ("owner", &owner, target_owner, StatusCode::OK),
        ("admin", &admin, target_admin, StatusCode::OK),
        ("manager", &manager, target1, StatusCode::OK),
    ] {
        let response =
            add_membership(&app, session, &project_id, target, ProjectRole::Viewer).await;
        if expected == StatusCode::OK {
            assert_eq!(response.status, StatusCode::OK, "{name}: {}", response.text);
        } else if expected == StatusCode::FORBIDDEN {
            assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
        } else {
            assert_error(&response, StatusCode::NOT_FOUND, "not_found");
        }
    }
    let duplicate_add =
        add_membership(&app, &manager, &project_id, target1, ProjectRole::Viewer).await;
    assert_error(&duplicate_add, StatusCode::CONFLICT, "conflict");
    // Manager cannot grant global roles (strict DTO rejects unknown fields).
    let grant_global = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/memberships"),
        manager.mutation_headers(),
        Some(
            &json!({
                "account_id": target2,
                "role": "member",
                "global_role": "owner"
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(&grant_global, StatusCode::BAD_REQUEST, "malformed_request");

    // Membership role update: manager+ allowed; member/viewer/tester 403; outsider 404.
    let update_targets = [
        ("owner", &owner, StatusCode::OK),
        ("admin", &admin, StatusCode::OK),
        ("manager", &manager, StatusCode::OK),
        ("member", &member, StatusCode::FORBIDDEN),
        ("viewer", &viewer, StatusCode::FORBIDDEN),
        ("tester", &tester, StatusCode::FORBIDDEN),
        ("outsider", &outsider, StatusCode::NOT_FOUND),
    ];
    for (name, session, expected) in update_targets {
        let response = send(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project_id}/memberships/{target1}"),
            session.mutation_headers(),
            Some(&json!({"role": if name == "manager" { "member" } else { "viewer" }}).to_string()),
        )
        .await;
        if expected == StatusCode::OK {
            assert_eq!(response.status, StatusCode::OK, "{name}: {}", response.text);
        } else if expected == StatusCode::FORBIDDEN {
            assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
        } else {
            assert_error(&response, StatusCode::NOT_FOUND, "not_found");
        }
    }
    // Membership remove: manager+ allowed; member/viewer/tester 403; outsider 404.
    for (name, session, expected) in update_targets {
        let response = send(
            &app,
            Method::DELETE,
            &format!("/api/v1/projects/{project_id}/memberships/{target1}"),
            session.mutation_headers(),
            None,
        )
        .await;
        if expected == StatusCode::OK {
            assert_eq!(
                response.status,
                StatusCode::NO_CONTENT,
                "{name}: {}",
                response.text
            );
            // Re-add for subsequent actors that expect success or conflict semantics.
            if name != "outsider" {
                let readd =
                    add_membership(&app, &manager, &project_id, target1, ProjectRole::Viewer).await;
                assert_eq!(readd.status, StatusCode::OK, "re-add: {}", readd.text);
            }
        } else if expected == StatusCode::FORBIDDEN {
            assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
        } else {
            assert_error(&response, StatusCode::NOT_FOUND, "not_found");
        }
    }

    // Roles create/update matrix.
    for (index, (name, session, expected)) in [
        ("owner", &owner, StatusCode::OK),
        ("admin", &admin, StatusCode::OK),
        ("manager", &manager, StatusCode::OK),
        ("member", &member, StatusCode::FORBIDDEN),
        ("viewer", &viewer, StatusCode::FORBIDDEN),
        ("tester", &tester, StatusCode::FORBIDDEN),
        ("outsider", &outsider, StatusCode::NOT_FOUND),
    ]
    .into_iter()
    .enumerate()
    {
        let response = send(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project_id}/roles"),
            session.mutation_headers(),
            Some(
                &json!({
                    "key": format!("matrix_role_{index}"),
                    "name": format!("Matrix Role {index}"),
                })
                .to_string(),
            ),
        )
        .await;
        if expected == StatusCode::OK {
            assert_eq!(response.status, StatusCode::OK, "{name}: {}", response.text);
        } else if expected == StatusCode::FORBIDDEN {
            assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
        } else {
            assert_error(&response, StatusCode::NOT_FOUND, "not_found");
        }
        if let Some(role_id) = response.body.get("id").and_then(Value::as_str) {
            let created_id = role_id.to_owned();
            let update_checks = [
                ("owner", &owner, StatusCode::OK),
                ("admin", &admin, StatusCode::OK),
                ("manager", &manager, StatusCode::OK),
                ("member", &member, StatusCode::FORBIDDEN),
                ("viewer", &viewer, StatusCode::FORBIDDEN),
                ("tester", &tester, StatusCode::FORBIDDEN),
                ("outsider", &outsider, StatusCode::NOT_FOUND),
            ];
            for (update_name, update_session, update_expected) in update_checks {
                let update = send(
                    &app,
                    Method::PATCH,
                    &format!("/api/v1/projects/{project_id}/roles/{created_id}"),
                    update_session.mutation_headers(),
                    Some(&json!({"name": format!("Renamed by {update_name}")}).to_string()),
                )
                .await;
                if update_expected == StatusCode::OK {
                    assert_eq!(
                        update.status,
                        StatusCode::OK,
                        "{update_name}: {}",
                        update.text
                    );
                } else if update_expected == StatusCode::FORBIDDEN {
                    assert_error(&update, StatusCode::FORBIDDEN, "forbidden");
                } else {
                    assert_error(&update, StatusCode::NOT_FOUND, "not_found");
                }
            }
        }
    }

    // Agents create/update matrix.
    for (index, (name, session, expected)) in [
        ("owner", &owner, StatusCode::OK),
        ("admin", &admin, StatusCode::OK),
        ("manager", &manager, StatusCode::OK),
        ("member", &member, StatusCode::FORBIDDEN),
        ("viewer", &viewer, StatusCode::FORBIDDEN),
        ("tester", &tester, StatusCode::FORBIDDEN),
        ("outsider", &outsider, StatusCode::NOT_FOUND),
    ]
    .into_iter()
    .enumerate()
    {
        let response = send(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{project_id}/agents"),
            session.mutation_headers(),
            Some(
                &json!({
                    "name": format!("Agent {index}"),
                    "role_key": "programmer",
                })
                .to_string(),
            ),
        )
        .await;
        if expected == StatusCode::OK {
            assert_eq!(response.status, StatusCode::OK, "{name}: {}", response.text);
        } else if expected == StatusCode::FORBIDDEN {
            assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
        } else {
            assert_error(&response, StatusCode::NOT_FOUND, "not_found");
        }
        if let Some(agent_id) = response.body.get("id").and_then(Value::as_str) {
            let created_id = agent_id.to_owned();
            for (update_name, update_session, update_expected) in [
                ("owner", &owner, StatusCode::OK),
                ("admin", &admin, StatusCode::OK),
                ("manager", &manager, StatusCode::OK),
                ("member", &member, StatusCode::FORBIDDEN),
                ("viewer", &viewer, StatusCode::FORBIDDEN),
                ("tester", &tester, StatusCode::FORBIDDEN),
                ("outsider", &outsider, StatusCode::NOT_FOUND),
            ] {
                let update = send(
                    &app,
                    Method::PATCH,
                    &format!("/api/v1/projects/{project_id}/agents/{created_id}"),
                    update_session.mutation_headers(),
                    Some(&json!({"status": "disabled"}).to_string()),
                )
                .await;
                if update_expected == StatusCode::OK {
                    assert_eq!(
                        update.status,
                        StatusCode::OK,
                        "{update_name}: {}",
                        update.text
                    );
                } else if update_expected == StatusCode::FORBIDDEN {
                    assert_error(&update, StatusCode::FORBIDDEN, "forbidden");
                } else {
                    assert_error(&update, StatusCode::NOT_FOUND, "not_found");
                }
            }
        }
    }

    // Archive authorization matrix on a second project: owner/admin/manager allowed; others 403/404.
    let archive_project = create_project(&app, &manager, json!({"name": "Archive Matrix"})).await;
    let archive_id = archive_project["id"].as_str().unwrap().to_owned();
    for (account_id, role) in [
        (member_id, ProjectRole::Member),
        (viewer_id, ProjectRole::Viewer),
        (tester_id, ProjectRole::Tester),
    ] {
        assert_eq!(
            add_membership(&app, &manager, &archive_id, account_id, role)
                .await
                .status,
            StatusCode::OK
        );
    }
    for (_name, session, expected) in [
        ("member", &member, StatusCode::FORBIDDEN),
        ("viewer", &viewer, StatusCode::FORBIDDEN),
        ("tester", &tester, StatusCode::FORBIDDEN),
        ("outsider", &outsider, StatusCode::NOT_FOUND),
    ] {
        let response = send(
            &app,
            Method::POST,
            &format!("/api/v1/projects/{archive_id}/archive"),
            session.mutation_headers(),
            Some("{}"),
        )
        .await;
        if expected == StatusCode::FORBIDDEN {
            assert_error(&response, StatusCode::FORBIDDEN, "forbidden");
        } else {
            assert_error(&response, StatusCode::NOT_FOUND, "not_found");
        }
    }
    let manager_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{archive_id}/archive"),
        manager.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(
        manager_archive.status,
        StatusCode::OK,
        "{}",
        manager_archive.text
    );
    let owner_archive_project =
        create_project(&app, &manager, json!({"name": "Owner Archive Matrix"})).await;
    let owner_archive_project_id = owner_archive_project["id"].as_str().unwrap().to_owned();
    let owner_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{owner_archive_project_id}/archive"),
        owner.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(
        owner_archive.status,
        StatusCode::OK,
        "{}",
        owner_archive.text
    );
    let admin_archive_project =
        create_project(&app, &manager, json!({"name": "Admin Archive Matrix"})).await;
    let admin_archive_project_id = admin_archive_project["id"].as_str().unwrap().to_owned();
    let admin_archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{admin_archive_project_id}/archive"),
        admin.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(
        admin_archive.status,
        StatusCode::OK,
        "{}",
        admin_archive.text
    );

    // Cross-project isolation: role/agent ids from project Q are 404 under project P.
    let other = create_project(
        &app,
        &manager,
        json!({"name": "Other Project", "slug": "other-project"}),
    )
    .await;
    let other_id = other["id"].as_str().unwrap().to_owned();
    let other_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{other_id}/roles"),
        manager.mutation_headers(),
        Some(&json!({"key": "other_only", "name": "Other Only"}).to_string()),
    )
    .await;
    assert_eq!(other_role.status, StatusCode::OK);
    let other_role_id = other_role.body["id"].as_str().unwrap().to_owned();
    let wrong_project_role = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/roles/{other_role_id}"),
        manager.mutation_headers(),
        Some(&json!({"name": "Wrong Project"}).to_string()),
    )
    .await;
    assert_error(&wrong_project_role, StatusCode::NOT_FOUND, "not_found");
    let other_agent = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{other_id}/agents"),
        manager.mutation_headers(),
        Some(&json!({"name": "Other Agent", "role_key": "other_only"}).to_string()),
    )
    .await;
    assert_eq!(other_agent.status, StatusCode::OK);
    let other_agent_id = other_agent.body["id"].as_str().unwrap().to_owned();
    let wrong_project_agent = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{other_agent_id}"),
        manager.mutation_headers(),
        Some(&json!({"status": "disabled"}).to_string()),
    )
    .await;
    assert_error(&wrong_project_agent, StatusCode::NOT_FOUND, "not_found");
    let outsider_other = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{other_id}"),
        outsider.read_headers(),
        None,
    )
    .await;
    assert_error(&outsider_other, StatusCode::NOT_FOUND, "not_found");

    // Persisted matrix updates: member role still exists, target membership final state.
    let target_role: String = sqlx::query_scalar(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(Uuid::parse_str(&project_id).unwrap())
    .bind(target1)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(target_role, "viewer");
    let project_description: String =
        sqlx::query_scalar("SELECT description FROM projects WHERE id = $1")
            .bind(Uuid::parse_str(&project_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(project_description, "updated by manager");

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn membership_replacement_last_manager_and_concurrency() {
    let Some(db) =
        migrated_test_db_or_skip("membership_replacement_last_manager_and_concurrency").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let manager1_id = create_account(&app, "m1@example.test", "member", "active").await;
    let manager2_id = create_account(&app, "m2@example.test", "member", "active").await;
    let member_id = create_account(&app, "member@example.test", "member", "active").await;
    let admin_id = create_account(&app, "admin@example.test", "admin", "active").await;
    let _ = admin_id;
    let manager1 = login(&app, "m1@example.test").await;
    let manager2 = login(&app, "m2@example.test").await;
    let admin = login(&app, "admin@example.test").await;

    let project = create_project(&app, &manager1, json!({"name": "Manager Guard"})).await;
    let project_id = project["id"].as_str().unwrap().to_owned();

    // Last manager cannot be demoted or removed.
    let demote_last = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/memberships/{manager1_id}"),
        manager1.mutation_headers(),
        Some(&json!({"role": "member"}).to_string()),
    )
    .await;
    assert_error(&demote_last, StatusCode::CONFLICT, "conflict");
    let remove_last = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project_id}/memberships/{manager1_id}"),
        manager1.mutation_headers(),
        None,
    )
    .await;
    assert_error(&remove_last, StatusCode::CONFLICT, "conflict");
    let manager_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM project_memberships WHERE project_id = $1 AND role = 'manager'",
    )
    .bind(Uuid::parse_str(&project_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(manager_count, 1);

    // Add second manager and member, duplicate PK conflict, nonexistent target 404.
    assert_eq!(
        add_membership(
            &app,
            &manager1,
            &project_id,
            manager2_id,
            ProjectRole::Manager
        )
        .await
        .status,
        StatusCode::OK
    );
    assert_eq!(
        add_membership(&app, &manager1, &project_id, member_id, ProjectRole::Member)
            .await
            .status,
        StatusCode::OK
    );
    let duplicate =
        add_membership(&app, &manager1, &project_id, member_id, ProjectRole::Viewer).await;
    assert_error(&duplicate, StatusCode::CONFLICT, "conflict");
    let missing_account = add_membership(
        &app,
        &manager1,
        &project_id,
        Uuid::now_v7(),
        ProjectRole::Member,
    )
    .await;
    assert_error(&missing_account, StatusCode::NOT_FOUND, "not_found");
    let missing_membership = send(
        &app,
        Method::PATCH,
        &format!(
            "/api/v1/projects/{project_id}/memberships/{}",
            Uuid::now_v7()
        ),
        manager1.mutation_headers(),
        Some(&json!({"role": "viewer"}).to_string()),
    )
    .await;
    assert_error(&missing_membership, StatusCode::NOT_FOUND, "not_found");

    // Membership replacement: demote manager2 now that manager1 remains; manager2 loses manage.
    let demote_second = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/memberships/{manager2_id}"),
        manager1.mutation_headers(),
        Some(&json!({"role": "viewer"}).to_string()),
    )
    .await;
    assert_eq!(
        demote_second.status,
        StatusCode::OK,
        "{}",
        demote_second.text
    );
    assert_eq!(demote_second.body["role"], "viewer");
    assert_eq!(demote_second.body["account"]["email"], "m2@example.test");
    let manager2_denied = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        manager2.mutation_headers(),
        Some(&json!({"name": "Should fail"}).to_string()),
    )
    .await;
    assert_error(&manager2_denied, StatusCode::FORBIDDEN, "forbidden");
    let remove_second = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project_id}/memberships/{manager2_id}"),
        manager1.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(remove_second.status, StatusCode::NO_CONTENT);

    // Same account can hold memberships in multiple projects independently.
    let other = create_project(
        &app,
        &manager1,
        json!({"name": "Second Project", "slug": "second-project"}),
    )
    .await;
    let other_id = other["id"].as_str().unwrap().to_owned();
    let add_other =
        add_membership(&app, &manager1, &other_id, member_id, ProjectRole::Viewer).await;
    assert_eq!(add_other.status, StatusCode::OK);
    let remove_from_first = send(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{project_id}/memberships/{member_id}"),
        manager1.mutation_headers(),
        None,
    )
    .await;
    assert_eq!(remove_from_first.status, StatusCode::NO_CONTENT);
    let other_member_role: String = sqlx::query_scalar(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(Uuid::parse_str(&other_id).unwrap())
    .bind(member_id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(other_member_role, "viewer");

    // Concurrency guard: admin concurrently demotes both managers; exactly one succeeds, one 409.
    let readd_manager2 = add_membership(
        &app,
        &manager1,
        &project_id,
        manager2_id,
        ProjectRole::Manager,
    )
    .await;
    assert_eq!(readd_manager2.status, StatusCode::OK);
    assert_eq!(
        send(
            &app,
            Method::DELETE,
            &format!("/api/v1/projects/{project_id}/memberships/{manager2_id}"),
            manager1.mutation_headers(),
            None,
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        add_membership(
            &app,
            &manager1,
            &project_id,
            manager2_id,
            ProjectRole::Manager
        )
        .await
        .status,
        StatusCode::OK
    );
    let uri1 = format!("/api/v1/projects/{project_id}/memberships/{manager1_id}");
    let uri2 = format!("/api/v1/projects/{project_id}/memberships/{manager2_id}");
    let demote_body = json!({"role": "member"}).to_string();
    let (first, second) = tokio::join!(
        send(
            &app,
            Method::PATCH,
            &uri1,
            admin.mutation_headers(),
            Some(demote_body.as_str()),
        ),
        send(
            &app,
            Method::PATCH,
            &uri2,
            admin.mutation_headers(),
            Some(demote_body.as_str()),
        )
    );
    let statuses = [first.status, second.status];
    assert!(
        statuses == [StatusCode::OK, StatusCode::CONFLICT]
            || statuses == [StatusCode::CONFLICT, StatusCode::OK],
        "unexpected concurrent statuses: {statuses:?} bodies: {} / {}",
        first.text,
        second.text
    );
    let conflict_response = if first.status == StatusCode::CONFLICT {
        &first
    } else {
        &second
    };
    assert_error(conflict_response, StatusCode::CONFLICT, "conflict");
    let final_managers: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM project_memberships WHERE project_id = $1 AND role = 'manager'",
    )
    .bind(Uuid::parse_str(&project_id).unwrap())
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(final_managers, 1);

    // Audit trail for membership lifecycle.
    let audit = project_audit_rows(&app, Uuid::parse_str(&project_id).unwrap(), None).await;
    let actions: BTreeSet<&str> = audit.iter().map(|row| row.action.as_str()).collect();
    assert!(actions.contains(AuditAction::MembershipAdded.as_str()));
    assert!(actions.contains(AuditAction::MembershipChanged.as_str()));
    assert!(actions.contains(AuditAction::MembershipRemoved.as_str()));

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn roles_and_agents_crud_protection_and_audit() {
    let Some(db) = migrated_test_db_or_skip("roles_and_agents_crud_protection_and_audit").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let _manager = create_account(&app, "crud-manager@example.test", "member", "active").await;
    let manager = login(&app, "crud-manager@example.test").await;

    let project = create_project(&app, &manager, json!({"name": "CRUD Project"})).await;
    let project_id = project["id"].as_str().unwrap().to_owned();
    let project_uuid = Uuid::parse_str(&project_id).unwrap();

    // Seeded system roles are listed for any project member.
    let roles_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/roles"),
        manager.read_headers(),
        None,
    )
    .await;
    assert_eq!(roles_list.status, StatusCode::OK);
    let role_items = roles_list.body["items"].as_array().unwrap();
    assert_eq!(role_items.len(), 5);
    let seeded_keys: BTreeSet<&str> = role_items
        .iter()
        .map(|item| item["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        seeded_keys,
        BTreeSet::from(["orchestrator", "designer", "programmer", "reviewer", "qa"])
    );
    assert!(role_items.iter().all(|item| item["is_system"] == true));
    let programmer_role = role_items
        .iter()
        .find(|item| item["key"] == "programmer")
        .unwrap();
    let programmer_role_id = programmer_role["id"].as_str().unwrap().to_owned();

    // Custom role create, duplicate conflict, validation failures.
    let created_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/roles"),
        manager.mutation_headers(),
        Some(&json!({"key": "security_auditor", "name": "Security Auditor", "description": "Audits"}).to_string()),
    )
    .await;
    assert_eq!(created_role.status, StatusCode::OK, "{}", created_role.text);
    let custom_role_id = created_role.body["id"].as_str().unwrap().to_owned();
    assert_eq!(created_role.body["key"], "security_auditor");
    assert_eq!(created_role.body["is_system"], false);
    assert_eq!(created_role.body["revision"], 1);
    assert_eq!(
        created_role
            .headers
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok()),
        Some("W/\"1\"")
    );
    let duplicate_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/roles"),
        manager.mutation_headers(),
        Some(&json!({"key": "security_auditor", "name": "Duplicate"}).to_string()),
    )
    .await;
    assert_error(&duplicate_role, StatusCode::CONFLICT, "conflict");
    let invalid_key = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/roles"),
        manager.mutation_headers(),
        Some(&json!({"key": "Bad Key", "name": "Bad"}).to_string()),
    )
    .await;
    assert_error(
        &invalid_key,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let blank_role_name = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/roles"),
        manager.mutation_headers(),
        Some(&json!({"key": "blank_name", "name": "   "}).to_string()),
    )
    .await;
    assert_error(
        &blank_role_name,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    // Role update, nullable description clearing, revision conflict, system role protection.
    let updated_role = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/roles/{custom_role_id}"),
        manager.mutation_headers(),
        Some(
            &json!({"name": "Renamed Auditor", "description": null, "expected_revision": 1})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(updated_role.status, StatusCode::OK, "{}", updated_role.text);
    assert_eq!(updated_role.body["name"], "Renamed Auditor");
    assert_eq!(updated_role.body["key"], "security_auditor");
    assert!(updated_role.body.get("description").is_none());
    assert_eq!(updated_role.body["revision"], 1);
    let stale_role = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/roles/{custom_role_id}"),
        manager.mutation_headers(),
        Some(&json!({"name": "Stale", "expected_revision": 2}).to_string()),
    )
    .await;
    assert_error(&stale_role, StatusCode::CONFLICT, "revision_conflict");
    assert_eq!(stale_role.body["error"]["details"]["revision"], 1);
    let system_role_update = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/roles/{programmer_role_id}"),
        manager.mutation_headers(),
        Some(&json!({"description": "Implements tasks"}).to_string()),
    )
    .await;
    assert_eq!(
        system_role_update.status,
        StatusCode::OK,
        "{}",
        system_role_update.text
    );
    assert_eq!(system_role_update.body["key"], "programmer");
    assert_eq!(system_role_update.body["is_system"], true);

    // Agents: default roster is seeded, then create with role_key, role_id+config, validation.
    let agents_default = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents_default.status, StatusCode::OK);
    let default_items = agents_default.body["items"].as_array().unwrap();
    assert_eq!(default_items.len(), atrium_core::DEFAULT_ROSTER.len());
    assert!(default_items.iter().any(|item| item["name"] == "Aria"));
    let default_roles: BTreeSet<&str> = default_items
        .iter()
        .filter_map(|item| item["role_key"].as_str())
        .collect();
    assert_eq!(
        default_roles,
        BTreeSet::from(["orchestrator", "designer", "programmer", "reviewer", "qa"])
    );

    let agent_by_key = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(&json!({"name": "Builder One", "role_key": "programmer"}).to_string()),
    )
    .await;
    assert_eq!(agent_by_key.status, StatusCode::OK, "{}", agent_by_key.text);
    let agent1_id = agent_by_key.body["id"].as_str().unwrap().to_owned();
    assert_eq!(agent_by_key.body["role_key"], "programmer");
    assert_eq!(agent_by_key.body["role_id"], programmer_role_id);
    assert_eq!(agent_by_key.body["status"], "active");
    assert_eq!(agent_by_key.body["config"], json!({}));

    let agent_by_id = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(
            &json!({
                "name": "Auditor Agent",
                "role_id": custom_role_id,
                "config": {"model": "TEST_fake_model", "temperature": 0}
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(agent_by_id.status, StatusCode::OK, "{}", agent_by_id.text);
    let agent2_id = agent_by_id.body["id"].as_str().unwrap().to_owned();
    assert_eq!(agent_by_id.body["role_key"], "security_auditor");
    assert_eq!(agent_by_id.body["config"]["model"], "TEST_fake_model");

    let mismatch_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(
            &json!({
                "name": "Mismatch",
                "role_id": programmer_role_id,
                "role_key": "reviewer"
            })
            .to_string(),
        ),
    )
    .await;
    assert_error(
        &mismatch_role,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        mismatch_role.body["error"]["details"]["issues"][0]["path"],
        "/role_key"
    );
    let unknown_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(&json!({"name": "Unknown", "role_key": "nope"}).to_string()),
    )
    .await;
    assert_error(
        &unknown_role,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        unknown_role.body["error"]["details"]["issues"][0]["path"],
        "/role_key"
    );
    let missing_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(&json!({"name": "Missing Role"}).to_string()),
    )
    .await;
    assert_error(
        &missing_role,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let invalid_config = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(&json!({"name": "Bad Config", "role_key": "programmer", "config": []}).to_string()),
    )
    .await;
    assert_error(
        &invalid_config,
        StatusCode::BAD_REQUEST,
        "malformed_request",
    );

    // Cross-project role reference must not leak or attach.
    let other = create_project(
        &app,
        &manager,
        json!({"name": "Foreign Project", "slug": "foreign-project"}),
    )
    .await;
    let other_id = other["id"].as_str().unwrap().to_owned();
    let foreign_role = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{other_id}/roles"),
        manager.mutation_headers(),
        Some(&json!({"key": "foreign_role", "name": "Foreign"}).to_string()),
    )
    .await;
    assert_eq!(foreign_role.status, StatusCode::OK);
    let foreign_role_id = foreign_role.body["id"].as_str().unwrap().to_owned();
    let foreign_agent = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.mutation_headers(),
        Some(&json!({"name": "Foreign Ref", "role_id": foreign_role_id}).to_string()),
    )
    .await;
    assert_error(
        &foreign_agent,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        foreign_agent.body["error"]["details"]["issues"][0]["path"],
        "/role_id"
    );

    // Agent update/disable/enable, config replace, revision conflict.
    let disable = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{agent1_id}"),
        manager.mutation_headers(),
        Some(&json!({"status": "disabled", "expected_revision": 1}).to_string()),
    )
    .await;
    assert_eq!(disable.status, StatusCode::OK, "{}", disable.text);
    assert_eq!(disable.body["status"], "disabled");
    assert_eq!(disable.body["revision"], 1);
    let enable = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{agent1_id}"),
        manager.mutation_headers(),
        Some(&json!({"status": "active", "name": "Builder Renamed"}).to_string()),
    )
    .await;
    assert_eq!(enable.status, StatusCode::OK, "{}", enable.text);
    assert_eq!(enable.body["status"], "active");
    assert_eq!(enable.body["name"], "Builder Renamed");
    let change_role = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{agent2_id}"),
        manager.mutation_headers(),
        Some(
            &json!({
                "role_key": "reviewer",
                "config": {"model": "TEST_other_model"}
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(change_role.status, StatusCode::OK, "{}", change_role.text);
    assert_eq!(change_role.body["role_key"], "reviewer");
    assert_eq!(change_role.body["config"]["model"], "TEST_other_model");
    let stale_agent = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{agent1_id}"),
        manager.mutation_headers(),
        Some(&json!({"name": "Stale", "expected_revision": 2}).to_string()),
    )
    .await;
    assert_error(&stale_agent, StatusCode::CONFLICT, "revision_conflict");
    let missing_agent = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}/agents/{}", Uuid::now_v7()),
        manager.mutation_headers(),
        Some(&json!({"name": "Missing"}).to_string()),
    )
    .await;
    assert_error(&missing_agent, StatusCode::NOT_FOUND, "not_found");

    // List reflects persisted agent state and role/config.
    let agents_list = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}/agents"),
        manager.read_headers(),
        None,
    )
    .await;
    assert_eq!(agents_list.status, StatusCode::OK);
    let agent_items = agents_list.body["items"].as_array().unwrap();
    assert_eq!(agent_items.len(), atrium_core::DEFAULT_ROSTER.len() + 2);
    let listed_agent1 = agent_items
        .iter()
        .find(|item| item["id"] == agent1_id)
        .expect("agent1 listed");
    assert_eq!(listed_agent1["status"], "active");
    assert_eq!(listed_agent1["name"], "Builder Renamed");
    let listed_agent2 = agent_items
        .iter()
        .find(|item| item["id"] == agent2_id)
        .expect("agent2 listed");
    assert_eq!(listed_agent2["role_key"], "reviewer");
    assert_eq!(listed_agent2["config"]["model"], "TEST_other_model");

    let stored_agent_status: String =
        sqlx::query_scalar("SELECT status FROM agent_instances WHERE id = $1")
            .bind(Uuid::parse_str(&agent1_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .unwrap();
    assert_eq!(stored_agent_status, "active");
    let stored_role: (String, bool) = sqlx::query_as("SELECT key, system FROM roles WHERE id = $1")
        .bind(Uuid::parse_str(&programmer_role_id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(stored_role, ("programmer".to_owned(), true));

    // Audit actions persisted for role and agent changes.
    let audit = project_audit_rows(&app, project_uuid, None).await;
    let actions: BTreeSet<&str> = audit.iter().map(|row| row.action.as_str()).collect();
    for expected in [
        AuditAction::ProjectCreated.as_str(),
        AuditAction::RoleCreated.as_str(),
        AuditAction::RoleUpdated.as_str(),
        AuditAction::AgentCreated.as_str(),
        AuditAction::AgentUpdated.as_str(),
        AuditAction::AgentDisabled.as_str(),
    ] {
        assert!(
            actions.contains(expected),
            "missing audit action {expected}"
        );
    }

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn project_list_pagination_search_and_cursor_binding() {
    let Some(db) =
        migrated_test_db_or_skip("project_list_pagination_search_and_cursor_binding").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let _creator = create_account(&app, "lister@example.test", "member", "active").await;
    let _owner = create_account(&app, "list-owner@example.test", "owner", "active").await;
    let lister = login(&app, "lister@example.test").await;
    let owner = login(&app, "list-owner@example.test").await;

    let alpha = create_project(&app, &lister, json!({"name": "Alpha One"})).await;
    let beta = create_project(&app, &lister, json!({"name": "Beta Two"})).await;
    let gamma = create_project(&app, &lister, json!({"name": "Gamma Three"})).await;
    let owner_project = create_project(&app, &owner, json!({"name": "Owner Private"})).await;
    let _ = owner_project;

    let search = send(
        &app,
        Method::GET,
        "/api/v1/projects?q=ALPHA",
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(search.status, StatusCode::OK);
    assert_eq!(search.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(search.body["items"][0]["name"], "Alpha One");
    let literal_wildcard = send(
        &app,
        Method::GET,
        "/api/v1/projects?q=%25",
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(literal_wildcard.status, StatusCode::OK);
    assert_eq!(literal_wildcard.body["items"].as_array().unwrap().len(), 0);

    // Newest-first pagination with opaque cursor and filter binding.
    let page1 = send(
        &app,
        Method::GET,
        "/api/v1/projects?limit=2",
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.text);
    let page1_items = page1.body["items"].as_array().unwrap();
    assert_eq!(page1_items.len(), 2);
    assert_eq!(page1.body["has_more"], true);
    let cursor = page1.body["next_cursor"]
        .as_str()
        .expect("next_cursor")
        .to_owned();
    assert_eq!(page1_items[0]["id"], gamma["id"]);
    assert_eq!(page1_items[1]["id"], beta["id"]);
    let page2 = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects?limit=2&cursor={cursor}"),
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(page2.status, StatusCode::OK, "{}", page2.text);
    let page2_items = page2.body["items"].as_array().unwrap();
    assert_eq!(page2_items.len(), 1);
    assert_eq!(page2_items[0]["id"], alpha["id"]);
    assert_eq!(page2.body["has_more"], false);
    assert!(page2.body.get("next_cursor").is_none());

    let reused_filter = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects?limit=2&q=Alpha&cursor={cursor}"),
        lister.read_headers(),
        None,
    )
    .await;
    assert_error(&reused_filter, StatusCode::BAD_REQUEST, "invalid_cursor");
    let reused_status = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects?status=archived&cursor={cursor}"),
        lister.read_headers(),
        None,
    )
    .await;
    assert_error(&reused_status, StatusCode::BAD_REQUEST, "invalid_cursor");
    let bad_cursor = send(
        &app,
        Method::GET,
        "/api/v1/projects?cursor=%%%%",
        lister.read_headers(),
        None,
    )
    .await;
    assert_error(&bad_cursor, StatusCode::BAD_REQUEST, "invalid_cursor");

    // Role and membership pagination also works and yields deterministic pages.
    let member_role = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/roles?limit=3",
            alpha["id"].as_str().unwrap()
        ),
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(member_role.status, StatusCode::OK);
    assert_eq!(member_role.body["items"].as_array().unwrap().len(), 3);
    assert_eq!(member_role.body["has_more"], true);
    let role_cursor = member_role.body["next_cursor"].as_str().unwrap().to_owned();
    let role_page2 = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/roles?limit=3&cursor={role_cursor}",
            alpha["id"].as_str().unwrap()
        ),
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(role_page2.status, StatusCode::OK);
    assert_eq!(role_page2.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(role_page2.body["has_more"], false);

    let second_account = create_account(&app, "second-list@example.test", "member", "active").await;
    assert_eq!(
        add_membership(
            &app,
            &lister,
            alpha["id"].as_str().unwrap(),
            second_account,
            ProjectRole::Member
        )
        .await
        .status,
        StatusCode::OK
    );
    let membership_page = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/memberships?limit=1",
            alpha["id"].as_str().unwrap()
        ),
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(membership_page.status, StatusCode::OK);
    assert_eq!(membership_page.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(membership_page.body["has_more"], true);
    let membership_cursor = membership_page.body["next_cursor"]
        .as_str()
        .unwrap()
        .to_owned();
    let membership_page2 = send(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{}/memberships?limit=1&cursor={membership_cursor}",
            alpha["id"].as_str().unwrap()
        ),
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(membership_page2.status, StatusCode::OK);
    assert_eq!(membership_page2.body["items"].as_array().unwrap().len(), 1);
    assert_ne!(
        membership_page.body["items"][0]["account_id"],
        membership_page2.body["items"][0]["account_id"]
    );

    // Archived filter integration with cursor scope.
    let archive = send(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{}/archive", gamma["id"].as_str().unwrap()),
        lister.mutation_headers(),
        Some("{}"),
    )
    .await;
    assert_eq!(archive.status, StatusCode::OK);
    let active_list = send(
        &app,
        Method::GET,
        "/api/v1/projects",
        lister.read_headers(),
        None,
    )
    .await;
    let active_names: Vec<&str> = active_list.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert!(!active_names.contains(&"Gamma Three"));
    let archived_list = send(
        &app,
        Method::GET,
        "/api/v1/projects?status=archived",
        lister.read_headers(),
        None,
    )
    .await;
    assert_eq!(archived_list.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(archived_list.body["items"][0]["id"], gamma["id"]);
    let owner_archived = send(
        &app,
        Method::GET,
        "/api/v1/projects?status=archived",
        owner.read_headers(),
        None,
    )
    .await;
    assert_eq!(owner_archived.body["items"].as_array().unwrap().len(), 1);

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn csrf_and_disabled_account_enforcement_on_project_routes() {
    let Some(db) =
        migrated_test_db_or_skip("csrf_and_disabled_account_enforcement_on_project_routes").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let manager_id = create_account(&app, "csrf-manager@example.test", "member", "active").await;
    let manager = login(&app, "csrf-manager@example.test").await;

    // Missing CSRF on unsafe cookie mutation is rejected and audited.
    let missing_csrf = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        manager.read_headers(),
        Some(&json!({"name": "No CSRF"}).to_string()),
    )
    .await;
    assert_error(&missing_csrf, StatusCode::FORBIDDEN, "csrf_failed");
    let audit = AuditRepository::new(app.pool.clone())
        .list(&AuditQuery {
            action: Some(AuditAction::AuthCsrfRejected.as_str().to_owned()),
            limit: Some(10),
            ..AuditQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(audit.events.len(), 1);
    assert_eq!(audit.events[0].actor_account_id, Some(manager_id));

    let mut wrong_csrf_headers = manager.mutation_headers();
    wrong_csrf_headers.insert(
        HeaderName::from_static("x-csrf-token"),
        HeaderValue::from_static("wrong-csrf-token"),
    );
    let wrong_csrf = send(
        &app,
        Method::POST,
        "/api/v1/projects",
        wrong_csrf_headers,
        Some(&json!({"name": "Wrong CSRF"}).to_string()),
    )
    .await;
    assert_error(&wrong_csrf, StatusCode::FORBIDDEN, "csrf_failed");

    // Correct CSRF works.
    let project = create_project(&app, &manager, json!({"name": "CSRF Project"})).await;
    let project_id = project["id"].as_str().unwrap().to_owned();

    // Disabled account sessions are rejected and cannot mutate.
    sqlx::query("UPDATE accounts SET status = 'disabled' WHERE id = $1")
        .bind(manager_id)
        .execute(&app.pool)
        .await
        .unwrap();
    let denied_get = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        manager.read_headers(),
        None,
    )
    .await;
    assert_error(&denied_get, StatusCode::UNAUTHORIZED, "session_expired");
    let denied_patch = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        manager.mutation_headers(),
        Some(&json!({"name": "Disabled Mutation"}).to_string()),
    )
    .await;
    assert_error(&denied_patch, StatusCode::UNAUTHORIZED, "session_expired");
    let unchanged_name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id = $1")
        .bind(Uuid::parse_str(&project_id).unwrap())
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(unchanged_name, "CSRF Project");

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn worker_registration_schema_constraints_hold() {
    let Some(db) = migrated_test_db_or_skip("worker_registration_schema_constraints_hold").await
    else {
        return;
    };
    let app = TestApp::new(&db);
    let worker_id = Uuid::now_v7();
    let capabilities = json!({
        "command_kinds": ["command", "git"],
        "sandboxes": ["bubblewrap"],
        "toolchains": [{"name": "rust", "version": "1.100.1", "path_class": "project_local"}],
        "renderers": [],
        "opencode": {"version": "0.15.2"}
    });
    let toolchains = json!([{"name": "rust", "version": "1.100.1"}]);
    sqlx::query(
        "INSERT INTO workers \
         (id, worker_key, name, version, build_commit, opencode_version, platform, arch, \
          protocol_version, capabilities, toolchains, capacity_slots, status, last_heartbeat_at) \
         VALUES ($1, 'worker-alpha', 'alpha', '0.1.0', '9f2c1ab', '0.15.2', 'linux', 'x86_64', \
          1, $2, $3, 2, 'idle', now())",
    )
    .bind(worker_id)
    .bind(sqlx::types::Json(capabilities.clone()))
    .bind(sqlx::types::Json(toolchains.clone()))
    .execute(&app.pool)
    .await
    .expect("insert valid worker registration record");
    let stored: (String, i32, i32, String, String) = sqlx::query_as(
        "SELECT worker_key, protocol_version, capacity_slots, status, \
         capabilities->'opencode'->>'version' FROM workers WHERE id = $1",
    )
    .bind(worker_id)
    .fetch_one(&app.pool)
    .await
    .expect("stored worker");
    assert_eq!(stored.0, "worker-alpha");
    assert_eq!(stored.1, 1);
    assert_eq!(stored.2, 2);
    assert_eq!(stored.3, "idle");
    assert_eq!(stored.4, "0.15.2");

    // Duplicate worker_key rejected.
    let duplicate = sqlx::query(
        "INSERT INTO workers (id, worker_key, name) VALUES ($1, 'worker-alpha', 'dup')",
    )
    .bind(Uuid::now_v7())
    .execute(&app.pool)
    .await;
    assert!(duplicate.is_err(), "duplicate worker_key must be rejected");

    // Status, protocol_version, capacity_slots, blank name/key and JSON shape constraints.
    let invalid_rows: [(&str, &str); 7] = [
        (
            "status",
            "INSERT INTO workers (id, worker_key, name, status) \
             VALUES ($1, 'worker-bad-status', 'w', 'online')",
        ),
        (
            "protocol",
            "INSERT INTO workers (id, worker_key, name, protocol_version) \
             VALUES ($1, 'worker-bad-protocol', 'w', 0)",
        ),
        (
            "capacity",
            "INSERT INTO workers (id, worker_key, name, capacity_slots) \
             VALUES ($1, 'worker-bad-capacity', 'w', 0)",
        ),
        (
            "blank_name",
            "INSERT INTO workers (id, worker_key, name) \
             VALUES ($1, 'worker-blank-name', '   ')",
        ),
        (
            "blank_key",
            "INSERT INTO workers (id, worker_key, name) \
             VALUES ($1, '   ', 'w')",
        ),
        (
            "capabilities",
            "INSERT INTO workers (id, worker_key, name, capabilities) \
             VALUES ($1, 'worker-bad-caps', 'w', '[]'::jsonb)",
        ),
        (
            "toolchains",
            "INSERT INTO workers (id, worker_key, name, toolchains) \
             VALUES ($1, 'worker-bad-toolchains', 'w', '{}'::jsonb)",
        ),
    ];
    for (label, sql) in invalid_rows {
        let result = sqlx::query(sql)
            .bind(Uuid::now_v7())
            .execute(&app.pool)
            .await;
        assert!(
            result.is_err(),
            "backend must reject invalid worker row: {label}"
        );
    }

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn project_output_language_setting_persists_and_validates_bounds() {
    let Some(db) = migrated_test_db_or_skip("project_output_language_setting").await else {
        return;
    };
    let app = TestApp::new(&db);
    let _owner = create_account(&app, "lang-owner@example.test", "owner", "active").await;
    let session = login(&app, "lang-owner@example.test").await;

    // Create with an explicit supported language and unrelated settings preserved.
    let created = create_project(
        &app,
        &session,
        json!({
            "name": "Localized Project",
            "settings": { "output_language": "cs", "agent_timeout_ms": 600_000 }
        }),
    )
    .await;
    let project_id = created["id"].as_str().expect("project id").to_owned();
    assert_eq!(created["settings"]["output_language"], "cs");
    assert_eq!(created["settings"]["agent_timeout_ms"], 600_000);
    let stored: String =
        sqlx::query_scalar("SELECT settings->>'output_language' FROM projects WHERE id = $1")
            .bind(Uuid::parse_str(&project_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("stored output language");
    assert_eq!(stored, "cs");
    let fetched = send(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project_id}"),
        session.read_headers(),
        None,
    )
    .await;
    assert_eq!(fetched.status, StatusCode::OK, "{}", fetched.text);
    assert_eq!(fetched.body["settings"]["output_language"], "cs");

    // Supported update to en persists; omitting settings leaves the setting unchanged.
    let updated = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        session.mutation_headers(),
        Some(
            &json!({
                "settings": { "output_language": "en", "agent_timeout_ms": 600_000 },
                "expected_revision": 1
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.text);
    assert_eq!(updated.body["settings"]["output_language"], "en");
    let renamed = send(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{project_id}"),
        session.mutation_headers(),
        Some(&json!({"name": "Renamed"}).to_string()),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.text);
    assert_eq!(renamed.body["settings"]["output_language"], "en");

    // Unsupported/malformed values are rejected on create and update without state changes.
    for bad_settings in [
        json!({"output_language": "de"}),
        json!({"output_language": "cs-CZ"}),
        json!({"output_language": "EN"}),
        json!({"output_language": 1}),
        json!({"output_language": "x".repeat(500)}),
    ] {
        let bad_create = send(
            &app,
            Method::POST,
            "/api/v1/projects",
            session.mutation_headers(),
            Some(&json!({"name": "Bad Language", "settings": bad_settings.clone()}).to_string()),
        )
        .await;
        assert_error(
            &bad_create,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert!(
            bad_create.body["error"]["details"]["issues"]
                .as_array()
                .is_some_and(|issues| issues
                    .iter()
                    .any(|issue| { issue["path"] == "/settings/output_language" })),
            "expected output_language validation issue: {}",
            bad_create.text
        );

        let bad_update = send(
            &app,
            Method::PATCH,
            &format!("/api/v1/projects/{project_id}"),
            session.mutation_headers(),
            Some(&json!({"settings": bad_settings}).to_string()),
        )
        .await;
        assert_error(
            &bad_update,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
    }
    let unchanged: String =
        sqlx::query_scalar("SELECT settings->>'output_language' FROM projects WHERE id = $1")
            .bind(Uuid::parse_str(&project_id).unwrap())
            .fetch_one(&app.pool)
            .await
            .expect("unchanged language");
    assert_eq!(unchanged, "en");

    db.cleanup().await.expect("cleanup");
}
