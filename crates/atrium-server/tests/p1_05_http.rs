//! P1-05 HTTP/router tests that do not require PostgreSQL: auth gates, error envelopes,
//! request-id correlation, strict JSON/query validation, worker-route class policy and PAT
//! read-only/scope/route enforcement through the installed policy middleware.

use std::sync::Arc;
use std::time::Duration;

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

const TEST_TOKEN: &str = "atr_pat_TEST_p105_http_never_echoed";

fn test_state() -> AppState {
    let database_url = "postgres://atrium:TEST_LazySecretP105@127.0.0.1:1/atrium_test";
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
    principal: Principal,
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
            Ok(self.principal.clone())
        })
    }
}

fn account_identity() -> AccountIdentity {
    let timestamp = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
    AccountIdentity {
        id: Uuid::now_v7(),
        email: "token@example.test".to_owned(),
        display_name: "Token User".to_owned(),
        global_role: GlobalRole::Owner,
        status: AccountStatus::Active,
        created_at: timestamp,
        updated_at: timestamp,
    }
}

fn pat_principal(scopes: &[&str], read_only: bool) -> Principal {
    let project_id = Uuid::now_v7();
    Principal::bearer(
        PrincipalKind::Pat,
        Some(account_identity()),
        scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        vec![ProjectId::from_uuid(project_id)],
        read_only,
        Some(PatId::from_uuid(Uuid::now_v7())),
        None,
        None,
    )
}

fn agent_principal(scopes: &[&str]) -> Principal {
    Principal::bearer(
        PrincipalKind::AgentToken,
        None,
        scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        vec![ProjectId::from_uuid(Uuid::now_v7())],
        false,
        None,
        Some(atrium_contracts::ids::AgentTokenId::from_uuid(
            Uuid::now_v7(),
        )),
        None,
    )
}

fn state_with_principal(principal: Principal) -> AppState {
    let state = test_state();
    state
        .auth()
        .install_bearer_authenticator(Arc::new(FakeAuthenticator { principal }));
    state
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
        assert!(!self.text.contains("TEST_LazySecretP105"));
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

#[tokio::test]
async fn unauthenticated_token_management_routes_return_401_auth_required() {
    for (method, uri) in [
        (Method::GET, "/api/v1/tokens"),
        (Method::POST, "/api/v1/tokens"),
        (
            Method::DELETE,
            "/api/v1/tokens/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00",
        ),
        (Method::GET, "/api/v1/agent-tokens"),
        (Method::POST, "/api/v1/agent-tokens"),
        (Method::GET, "/api/v1/me/tokens"),
        (Method::GET, "/api/v1/admin/agent-tokens"),
    ] {
        let response = send(test_state(), request(method.clone(), uri, None, "")).await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        response.assert_envelope(StatusCode::UNAUTHORIZED, "auth_required");
    }
}

#[tokio::test]
async fn malformed_bearer_token_returns_401_invalid_token_with_www_authenticate() {
    let response = send(
        test_state(),
        bearer_request(Method::GET, "/api/v1/tokens", None, ""),
    )
    .await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    response.assert_envelope(StatusCode::UNAUTHORIZED, "invalid_token");
    assert_eq!(
        response
            .headers
            .get(header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok()),
        Some("Bearer realm=\"atrium\", error=\"invalid_token\"")
    );
    assert_eq!(
        response
            .headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
}

#[tokio::test]
async fn agent_token_is_denied_on_non_worker_routes_including_me_projects_and_tokens() {
    for uri in [
        "/api/v1/auth/me",
        "/api/v1/projects",
        "/api/v1/tokens",
        "/api/v1/agent-tokens",
        "/api/v1/not-a-route",
    ] {
        let state = state_with_principal(agent_principal(&["worker:claim"]));
        let response = send(state, bearer_request(Method::GET, uri, None, "")).await;
        assert_eq!(response.status, StatusCode::FORBIDDEN, "GET {uri}");
        response.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");
    }
}

#[tokio::test]
async fn agent_token_is_accepted_only_on_worker_route_class() {
    let state = state_with_principal(agent_principal(&["worker:claim"]));
    let stub = send(
        state,
        bearer_request(Method::GET, "/api/v1/worker/stub", None, ""),
    )
    .await;
    assert_eq!(stub.status, StatusCode::NOT_FOUND);
    stub.assert_envelope(StatusCode::NOT_FOUND, "not_found");

    let wrong_scope = send(
        state_with_principal(agent_principal(&["worker:claim"])),
        bearer_request(Method::POST, "/api/v1/worker/heartbeat", None, ""),
    )
    .await;
    assert_eq!(wrong_scope.status, StatusCode::FORBIDDEN);
    wrong_scope.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");

    let right_scope = send(
        state_with_principal(agent_principal(&["worker:heartbeat"])),
        bearer_request(
            Method::POST,
            "/api/v1/worker/heartbeat",
            Some("application/json"),
            "{}",
        ),
    )
    .await;
    assert_eq!(right_scope.status, StatusCode::NOT_FOUND);
    right_scope.assert_envelope(StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn worker_routes_reject_pat_and_session_credentials() {
    let pat_on_worker = send(
        state_with_principal(pat_principal(&["project:read"], false)),
        bearer_request(Method::GET, "/api/v1/worker/stub", None, ""),
    )
    .await;
    assert_eq!(pat_on_worker.status, StatusCode::FORBIDDEN);
    pat_on_worker.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");

    let mut cookie_request = request(Method::GET, "/api/v1/worker/stub", None, "");
    cookie_request.headers_mut().insert(
        header::COOKIE,
        "atrium_session=TEST_session_cookie_value".parse().unwrap(),
    );
    let session_on_worker = send(test_state(), cookie_request).await;
    assert_eq!(session_on_worker.status, StatusCode::FORBIDDEN);
    session_on_worker.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");

    let anonymous_worker = send(
        test_state(),
        request(Method::GET, "/api/v1/worker/stub", None, ""),
    )
    .await;
    assert_eq!(anonymous_worker.status, StatusCode::UNAUTHORIZED);
    anonymous_worker.assert_envelope(StatusCode::UNAUTHORIZED, "auth_required");
}

#[tokio::test]
async fn read_only_and_missing_scope_pat_denials_return_403_insufficient_scope() {
    let read_only = send(
        state_with_principal(pat_principal(&["token:manage"], true)),
        bearer_request(
            Method::POST,
            "/api/v1/tokens",
            Some("application/json"),
            "{}",
        ),
    )
    .await;
    assert_eq!(read_only.status, StatusCode::FORBIDDEN);
    read_only.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");

    let missing_scope = send(
        state_with_principal(pat_principal(&["project:read"], false)),
        bearer_request(Method::GET, "/api/v1/tokens", None, ""),
    )
    .await;
    assert_eq!(missing_scope.status, StatusCode::FORBIDDEN);
    missing_scope.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");

    let read_only_project = send(
        state_with_principal(pat_principal(&["project:write"], true)),
        bearer_request(
            Method::POST,
            "/api/v1/projects",
            Some("application/json"),
            r#"{"name":"Test"}"#,
        ),
    )
    .await;
    assert_eq!(read_only_project.status, StatusCode::FORBIDDEN);
    read_only_project.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");

    let missing_scope_project = send(
        state_with_principal(pat_principal(&["task:read"], false)),
        bearer_request(Method::GET, "/api/v1/projects", None, ""),
    )
    .await;
    assert_eq!(missing_scope_project.status, StatusCode::FORBIDDEN);
    missing_scope_project.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");
}

#[tokio::test]
async fn pat_token_management_validates_body_and_query_before_database() {
    let state = state_with_principal(pat_principal(&["token:manage"], false));
    let validation = send(
        state.clone(),
        bearer_request(
            Method::POST,
            "/api/v1/tokens",
            Some("application/json"),
            &json!({"name": "", "scopes": [], "project_ids": []}).to_string(),
        ),
    )
    .await;
    assert_eq!(validation.status, StatusCode::UNPROCESSABLE_ENTITY);
    validation.assert_envelope(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let issues = validation.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues");
    assert_eq!(issues.len(), 3);
    assert_eq!(issues[0]["path"], "/name");
    assert_eq!(issues[1]["path"], "/project_ids");
    assert_eq!(issues[2]["path"], "/scopes");

    let unknown_field = send(
        state.clone(),
        bearer_request(
            Method::POST,
            "/api/v1/tokens",
            Some("application/json"),
            &json!({"name": "Test", "scopes": ["project:read"], "project_ids": [], "extra": 1})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(unknown_field.status, StatusCode::BAD_REQUEST);
    unknown_field.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");

    let bad_media = send(
        state.clone(),
        bearer_request(Method::POST, "/api/v1/tokens", Some("text/plain"), "{}"),
    )
    .await;
    assert_eq!(bad_media.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    bad_media.assert_envelope(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");

    let bad_limit = send(
        state.clone(),
        bearer_request(Method::GET, "/api/v1/tokens?limit=0", None, ""),
    )
    .await;
    assert_eq!(bad_limit.status, StatusCode::UNPROCESSABLE_ENTITY);
    bad_limit.assert_envelope(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad_limit.body["error"]["details"]["issues"][0]["location"],
        "query"
    );
    assert_eq!(
        bad_limit.body["error"]["details"]["issues"][0]["path"],
        "/limit"
    );

    let unknown_param = send(
        state.clone(),
        bearer_request(Method::GET, "/api/v1/tokens?bogus=1", None, ""),
    )
    .await;
    assert_eq!(unknown_param.status, StatusCode::BAD_REQUEST);
    unknown_param.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");

    let invalid_cursor = send(
        state,
        bearer_request(Method::GET, "/api/v1/tokens?cursor=nope", None, ""),
    )
    .await;
    assert_eq!(invalid_cursor.status, StatusCode::BAD_REQUEST);
    invalid_cursor.assert_envelope(StatusCode::BAD_REQUEST, "invalid_cursor");
}

#[tokio::test]
async fn malformed_token_path_ids_return_404_and_mutations_reject_wrong_body_shape() {
    let state = state_with_principal(pat_principal(&["token:manage"], false));
    let rotate = send(
        state.clone(),
        bearer_request(
            Method::POST,
            "/api/v1/tokens/not-a-uuid/rotate",
            Some("application/json"),
            "{}",
        ),
    )
    .await;
    assert_eq!(rotate.status, StatusCode::NOT_FOUND);
    rotate.assert_envelope(StatusCode::NOT_FOUND, "not_found");

    let revoke = send(
        state.clone(),
        bearer_request(Method::DELETE, "/api/v1/agent-tokens/not-a-uuid", None, ""),
    )
    .await;
    assert_eq!(revoke.status, StatusCode::NOT_FOUND);
    revoke.assert_envelope(StatusCode::NOT_FOUND, "not_found");

    let unknown_rotate_field = send(
        state,
        bearer_request(
            Method::POST,
            "/api/v1/tokens/0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00/rotate",
            Some("application/json"),
            r#"{"extra":true}"#,
        ),
    )
    .await;
    assert_eq!(unknown_rotate_field.status, StatusCode::BAD_REQUEST);
    unknown_rotate_field.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");
}

#[tokio::test]
async fn error_request_id_correlation_honors_valid_client_request_id() {
    let state = state_with_principal(agent_principal(&["worker:claim"]));
    let request_id = Uuid::now_v7();
    let mut req = bearer_request(Method::GET, "/api/v1/auth/me", None, "");
    req.headers_mut()
        .insert("x-request-id", request_id.to_string().parse().unwrap());
    let response = send(state, req).await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    response.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");
    assert_eq!(response.body["error"]["request_id"], request_id.to_string());
}
