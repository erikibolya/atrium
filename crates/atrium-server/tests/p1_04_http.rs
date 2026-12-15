//! P1-04 HTTP/router tests that do not require PostgreSQL: authentication gate, error envelopes,
//! request-id correlation, strict JSON/query handling and agent-token rejection.

use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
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

const TEST_TOKEN: &str = "atr_pat_TEST_p1_04_never_echoed";

fn test_state() -> AppState {
    let database_url = "postgres://atrium:TEST_LazySecretP104@127.0.0.1:1/atrium_test";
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

struct FakeAuthenticator {
    kind: PrincipalKind,
    with_account: bool,
}

impl BearerTokenAuthenticator for FakeAuthenticator {
    fn authenticate<'a>(&'a self, token: &'a str, _now: OffsetDateTime) -> BearerAuthFuture<'a> {
        Box::pin(async move {
            if token != TEST_TOKEN {
                return Err(atrium_server::ApiError::new(
                    atrium_server::ErrorCode::InvalidToken,
                    "Invalid or expired token.",
                ));
            }
            let timestamp = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
            let account = self.with_account.then(|| AccountIdentity {
                id: Uuid::now_v7(),
                email: "token@example.test".to_owned(),
                display_name: "Token User".to_owned(),
                global_role: GlobalRole::Member,
                status: AccountStatus::Active,
                created_at: timestamp,
                updated_at: timestamp,
            });
            Ok(Principal::bearer(
                self.kind,
                account,
                Vec::new(),
                Vec::new(),
                false,
                None,
                None,
                None,
            ))
        })
    }
}

struct ResponseData {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
    text: String,
}

impl ResponseData {
    fn assert_envelope(&self, status: StatusCode, code: &str) {
        assert_eq!(self.status, status, "body: {}", self.text);
        assert_eq!(self.body["error"]["code"], code);
        assert!(
            self.body["error"]["message"]
                .as_str()
                .is_some_and(|message| !message.is_empty())
        );
        let header_value = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id header");
        assert_eq!(self.body["error"]["request_id"], header_value);
        Uuid::parse_str(header_value).expect("request id UUID");
        assert_eq!(
            self.headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/json")
        );
        assert!(!self.text.contains(TEST_TOKEN));
        assert!(!self.text.contains("TEST_LazySecretP104"));
    }
}

async fn send(state: AppState, mut request: Request<Body>) -> ResponseData {
    request
        .headers_mut()
        .entry("user-agent")
        .or_insert_with(|| "AtriumTest/1.0".parse().unwrap());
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

fn bearer_request(
    method: Method,
    uri: &str,
    content_type: Option<&str>,
    body: &str,
) -> Request<Body> {
    let mut request = request(method, uri, content_type, body);
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {TEST_TOKEN}").parse().unwrap(),
    );
    request
}

fn state_with_authenticator(kind: PrincipalKind, with_account: bool) -> AppState {
    let state = test_state();
    state
        .auth()
        .install_bearer_authenticator(Arc::new(FakeAuthenticator { kind, with_account }));
    state
}

#[tokio::test]
async fn unauthenticated_project_routes_return_401_auth_required() {
    let response = send(
        test_state(),
        request(Method::GET, "/api/v1/projects", None, ""),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    response.assert_envelope(StatusCode::UNAUTHORIZED, "auth_required");
    assert_eq!(
        response
            .headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );

    let create = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/projects",
            Some("application/json"),
            r#"{"name":"Test Project"}"#,
        ),
    )
    .await;
    assert_eq!(create.status, StatusCode::UNAUTHORIZED);
    create.assert_envelope(StatusCode::UNAUTHORIZED, "auth_required");

    let memberships = send(
        test_state(),
        request(
            Method::GET,
            "/api/v1/projects/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00/memberships",
            None,
            "",
        ),
    )
    .await;
    assert_eq!(memberships.status, StatusCode::UNAUTHORIZED);
    memberships.assert_envelope(StatusCode::UNAUTHORIZED, "auth_required");
}

#[tokio::test]
async fn agent_token_principal_is_rejected_on_project_routes_with_insufficient_scope() {
    let state = state_with_authenticator(PrincipalKind::AgentToken, false);
    let response = send(
        state,
        bearer_request(Method::GET, "/api/v1/projects", None, ""),
    )
    .await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    response.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");
}

#[tokio::test]
async fn malformed_project_path_is_not_found_without_touching_database() {
    let state = state_with_authenticator(PrincipalKind::Pat, true);
    let response = send(
        state,
        bearer_request(Method::GET, "/api/v1/projects/not-a-uuid", None, ""),
    )
    .await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    response.assert_envelope(StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn project_create_rejects_bad_requests_before_database() {
    let state = state_with_authenticator(PrincipalKind::Pat, true);

    let unknown_field = send(
        state.clone(),
        bearer_request(
            Method::POST,
            "/api/v1/projects",
            Some("application/json"),
            &json!({"name": "Test", "extra": true}).to_string(),
        ),
    )
    .await;
    assert_eq!(unknown_field.status, StatusCode::BAD_REQUEST);
    unknown_field.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");

    let blank_name = send(
        state.clone(),
        bearer_request(
            Method::POST,
            "/api/v1/projects",
            Some("application/json"),
            r#"{"name":"   "}"#,
        ),
    )
    .await;
    assert_eq!(blank_name.status, StatusCode::UNPROCESSABLE_ENTITY);
    blank_name.assert_envelope(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        blank_name.body["error"]["details"]["issues"][0]["path"],
        "/name"
    );

    let invalid_slug = send(
        state.clone(),
        bearer_request(
            Method::POST,
            "/api/v1/projects",
            Some("application/json"),
            r#"{"name":"Test","slug":"Bad Slug"}"#,
        ),
    )
    .await;
    assert_eq!(invalid_slug.status, StatusCode::UNPROCESSABLE_ENTITY);
    invalid_slug.assert_envelope(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        invalid_slug.body["error"]["details"]["issues"][0]["path"],
        "/slug"
    );

    let unsupported = send(
        state,
        bearer_request(
            Method::POST,
            "/api/v1/projects",
            Some("text/plain"),
            r#"{"name":"Test"}"#,
        ),
    )
    .await;
    assert_eq!(unsupported.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    unsupported.assert_envelope(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
}

#[tokio::test]
async fn project_list_query_errors_return_contract_envelopes_before_database() {
    let state = state_with_authenticator(PrincipalKind::Pat, true);

    let invalid_limit = send(
        state.clone(),
        bearer_request(Method::GET, "/api/v1/projects?limit=0", None, ""),
    )
    .await;
    assert_eq!(invalid_limit.status, StatusCode::UNPROCESSABLE_ENTITY);
    invalid_limit.assert_envelope(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        invalid_limit.body["error"]["details"]["issues"][0]["location"],
        "query"
    );
    assert_eq!(
        invalid_limit.body["error"]["details"]["issues"][0]["path"],
        "/limit"
    );

    let unknown_param = send(
        state.clone(),
        bearer_request(Method::GET, "/api/v1/projects?bogus=1", None, ""),
    )
    .await;
    assert_eq!(unknown_param.status, StatusCode::BAD_REQUEST);
    unknown_param.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");

    let invalid_cursor = send(
        state,
        bearer_request(
            Method::GET,
            "/api/v1/projects?cursor=not-a-cursor",
            None,
            "",
        ),
    )
    .await;
    assert_eq!(invalid_cursor.status, StatusCode::BAD_REQUEST);
    invalid_cursor.assert_envelope(StatusCode::BAD_REQUEST, "invalid_cursor");
}

#[tokio::test]
async fn error_request_id_correlation_honors_valid_client_request_id() {
    let state = state_with_authenticator(PrincipalKind::Pat, true);
    let request_id = Uuid::now_v7();
    let mut request = bearer_request(Method::GET, "/api/v1/projects/not-a-uuid", None, "");
    request
        .headers_mut()
        .insert("x-request-id", request_id.to_string().parse().unwrap());
    let response = send(state, request).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    response.assert_envelope(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(response.body["error"]["request_id"], request_id.to_string());
}
