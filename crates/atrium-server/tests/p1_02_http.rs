//! P1-02 HTTP router tests that do not require PostgreSQL: error envelopes, request-id
//! correlation, strict JSON/content-type handling, validation and unauthenticated rejections.

use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::HEADER_REQUEST_ID;
use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use atrium_contracts::ids::{PatId, ProjectId};
use atrium_contracts::scopes::Scope;
use atrium_server::auth::{
    AccountIdentity, AuthConfig, BearerAuthFuture, BearerTokenAuthenticator, PasswordHasher,
    Principal, SystemClock,
};
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::{AppState, build_router};
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

fn test_state() -> AppState {
    let database_url = "postgres://atrium:TEST_LazySecret@127.0.0.1:1/atrium_test";
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy(database_url)
        .expect("lazy pool URL");
    let config = ServerConfig::from_lookup(|name| {
        (name == DATABASE_URL_ENV).then(|| database_url.to_owned())
    })
    .expect("valid server config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    AppState::with_auth(pool, config, auth_config, Arc::new(SystemClock))
}

struct ResponseData {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    text: String,
}

async fn send(state: AppState, request: Request<Body>) -> ResponseData {
    let response = build_router(state)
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
    ResponseData {
        status,
        headers,
        body,
        text,
    }
}

fn request(method: Method, uri: &str, content_type: Option<&str>, body: &str) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    builder.body(Body::from(body.to_owned())).expect("request")
}

fn assert_envelope(response: &ResponseData, code: &str) {
    assert_eq!(response.body["error"]["code"], code);
    assert!(response.body["error"]["message"].is_string());
    let header_value = response
        .headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .expect("x-request-id header");
    assert_eq!(response.body["error"]["request_id"], header_value);
    let parsed = Uuid::parse_str(header_value).expect("request id is a UUID");
    assert_eq!(parsed.get_version_num(), 7);
    assert_eq!(
        response
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    assert!(
        !response.text.contains("TEST_LazySecret"),
        "response leaked DB credential"
    );
}

#[tokio::test]
async fn me_without_credentials_returns_401_auth_required_envelope() {
    let response = send(
        test_state(),
        request(Method::GET, "/api/v1/auth/me", None, ""),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&response, "auth_required");
    assert_eq!(response.body["error"]["retryable"], false);
    assert_eq!(
        response
            .headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn bearer_without_installed_authenticator_returns_401_invalid_token_without_echo() {
    const TOKEN: &str = "atr_pat_TEST_token_value_never_echoed";
    let mut req = request(Method::GET, "/api/v1/auth/me", None, "");
    req.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {TOKEN}").parse().unwrap(),
    );
    let response = send(test_state(), req).await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&response, "invalid_token");
    assert_eq!(
        response
            .headers
            .get(header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok()),
        Some("Bearer realm=\"atrium\", error=\"invalid_token\"")
    );
    assert!(!response.text.contains(TOKEN));
}

#[derive(Debug)]
struct FakeBearerAuthenticator(&'static str);

impl BearerTokenAuthenticator for FakeBearerAuthenticator {
    fn authenticate<'a>(&'a self, token: &'a str, _now: OffsetDateTime) -> BearerAuthFuture<'a> {
        Box::pin(async move {
            if token != "atr_pat_TEST_token_value" {
                return Err(atrium_server::ApiError::new(
                    atrium_server::ErrorCode::InvalidToken,
                    "Invalid or expired token.",
                ));
            }
            let timestamp = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
            let account_id = Uuid::now_v7();
            let project_id = Uuid::now_v7();
            Ok(Principal::bearer(
                PrincipalKind::Pat,
                Some(AccountIdentity {
                    id: account_id,
                    email: "token@example.test".to_owned(),
                    display_name: "Token User".to_owned(),
                    global_role: GlobalRole::Member,
                    status: AccountStatus::Active,
                    created_at: timestamp,
                    updated_at: timestamp,
                }),
                vec![Scope::parse(self.0).expect("scope")],
                vec![ProjectId::from_uuid(project_id)],
                true,
                Some(PatId::from_uuid(Uuid::now_v7())),
                None,
                None,
            ))
        })
    }
}

#[tokio::test]
async fn unavailable_project_directory_cannot_look_like_a_successful_empty_session() {
    let state = test_state();
    state
        .auth()
        .install_bearer_authenticator(Arc::new(FakeBearerAuthenticator("project:read")));
    let mut req = request(Method::GET, "/api/v1/auth/me", None, "");
    req.headers_mut().insert(
        header::AUTHORIZATION,
        "Bearer atr_pat_TEST_token_value".parse().unwrap(),
    );
    let response = send(state, req).await;
    assert_eq!(response.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_envelope(&response, "internal_error");
    assert!(response.body.get("available_projects").is_none());
    assert!(!response.text.contains("token@example.test"));
    assert!(!response.text.contains("atr_pat_TEST_token_value"));
}

#[tokio::test]
async fn installed_bearer_authenticator_returns_principal_and_bypasses_cookie_csrf() {
    let state = test_state();
    // A task-only token never queries the project directory. The project:read
    // success path uses the real directory and grants in p1_05_db.
    state
        .auth()
        .install_bearer_authenticator(Arc::new(FakeBearerAuthenticator("task:read")));
    let mut req = request(Method::GET, "/api/v1/auth/me", None, "");
    req.headers_mut().insert(
        header::AUTHORIZATION,
        "Bearer atr_pat_TEST_token_value".parse().unwrap(),
    );
    let me = send(state.clone(), req).await;
    assert_eq!(me.status, StatusCode::OK, "me failed: {}", me.text);
    assert_eq!(me.body["principal"]["kind"], "pat");
    assert_eq!(me.body["principal"]["read_only"], true);
    assert_eq!(me.body["principal"]["scopes"], json!(["task:read"]));
    assert_eq!(me.body["available_projects"], json!([]));
    assert_eq!(me.body["account"]["email"], "token@example.test");
    assert!(me.body.get("csrf_token").is_none());
    assert!(me.body.get("session_id").is_none());
    assert!(!me.text.contains("atr_pat_TEST_token_value"));

    let mut change = request(
        Method::POST,
        "/api/v1/auth/change-password",
        Some("application/json"),
        r#"{"current_password":"TEST_old_password","new_password":"TEST_new_password_value"}"#,
    );
    change.headers_mut().insert(
        header::AUTHORIZATION,
        "Bearer atr_pat_TEST_token_value".parse().unwrap(),
    );
    let response = send(state, change).await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    assert_envelope(&response, "insufficient_scope");
}

#[tokio::test]
async fn malformed_json_and_unknown_fields_return_400_malformed_request() {
    let malformed = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/login",
            Some("application/json"),
            "{\"email\":",
        ),
    )
    .await;
    assert_eq!(malformed.status, StatusCode::BAD_REQUEST);
    assert_envelope(&malformed, "malformed_request");
    assert_eq!(
        malformed.body["error"]["details"]["issues"][0]["location"],
        "body"
    );

    let unknown_field = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/login",
            Some("application/json"),
            &json!({
                "email": "owner@example.test",
                "password": "TEST_password_never_echoed",
                "extra": true,
            })
            .to_string(),
        ),
    )
    .await;
    assert_eq!(unknown_field.status, StatusCode::BAD_REQUEST);
    assert_envelope(&unknown_field, "malformed_request");
    assert!(!unknown_field.text.contains("TEST_password_never_echoed"));
}

#[tokio::test]
async fn wrong_or_missing_content_type_returns_415_envelope() {
    let missing = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/login",
            None,
            r#"{"email":"owner@example.test","password":"TEST_password"}"#,
        ),
    )
    .await;
    assert_eq!(missing.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_envelope(&missing, "unsupported_media_type");

    let form = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/login",
            Some("application/x-www-form-urlencoded"),
            "email=owner%40example.test&password=TEST_password",
        ),
    )
    .await;
    assert_eq!(form.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_envelope(&form, "unsupported_media_type");
}

#[tokio::test]
async fn login_validation_returns_422_sorted_issues_without_echoing_secrets() {
    let response = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/login",
            Some("application/json; charset=utf-8"),
            r#"{"email":"not-an-email","password":""}"#,
        ),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_envelope(&response, "validation_failed");
    let issues = response.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues array");
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0]["path"], "/email");
    assert_eq!(issues[0]["location"], "body");
    assert_eq!(issues[1]["path"], "/password");
    assert!(!response.text.contains("not-an-email"));
}

#[tokio::test]
async fn incoming_uuid_request_id_is_echoed_on_errors_and_non_uuid_is_replaced() {
    let incoming = Uuid::now_v7();
    let mut req = request(Method::GET, "/api/v1/auth/me", None, "");
    req.headers_mut()
        .insert(HEADER_REQUEST_ID, incoming.to_string().parse().unwrap());
    let response = send(test_state(), req).await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&response, "auth_required");
    assert_eq!(response.body["error"]["request_id"], incoming.to_string());

    let mut req = request(Method::GET, "/api/v1/auth/me", None, "");
    req.headers_mut()
        .insert(HEADER_REQUEST_ID, "not-a-uuid".parse().unwrap());
    let response = send(test_state(), req).await;
    let header_value = response
        .headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .expect("x-request-id");
    assert_ne!(header_value, "not-a-uuid");
    assert_eq!(Uuid::parse_str(header_value).unwrap().get_version_num(), 7);
    assert_eq!(response.body["error"]["request_id"], header_value);
}

#[tokio::test]
async fn unauthenticated_logout_and_change_password_return_401_before_csrf() {
    let logout = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/logout",
            Some("application/json"),
            "{}",
        ),
    )
    .await;
    assert_eq!(logout.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&logout, "auth_required");

    let change = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/change-password",
            Some("application/json"),
            r#"{"current_password":"TEST_old","new_password":"TEST_new_password_value"}"#,
        ),
    )
    .await;
    assert_eq!(change.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&change, "auth_required");

    let alias = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/password/change",
            Some("application/json"),
            r#"{"current_password":"TEST_old","new_password":"TEST_new_password_value"}"#,
        ),
    )
    .await;
    assert_eq!(alias.status, StatusCode::UNAUTHORIZED);
    assert_envelope(&alias, "auth_required");
}
