//! P2-07 HTTP/router tests that do not require PostgreSQL: auth gates, agent-token restriction,
//! PAT events scope and strict SSE query/Last-Event-ID validation with the contract envelope.

#![allow(clippy::too_many_lines)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use atrium_contracts::ids::{AgentTokenId, PatId, ProjectId};
use atrium_contracts::scopes::Scope;
use atrium_server::auth::{
    AccountIdentity, AuthConfig, BearerAuthFuture, BearerTokenAuthenticator, PasswordHasher,
    Principal, SystemClock,
};
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::{AppState, build_router};
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use time::OffsetDateTime;
use tower::ServiceExt;
use uuid::Uuid;

const TEST_TOKEN: &str = "atr_pat_TEST_p207_http_never_echoed";

fn test_state() -> AppState {
    let database_url = "postgres://atrium:TEST_LazySecretP207@127.0.0.1:1/atrium_test";
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy(database_url)
        .expect("lazy pool");
    let config = ServerConfig::from_lookup(|name| {
        (name == DATABASE_URL_ENV).then(|| database_url.to_owned())
    })
    .expect("config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    AppState::with_auth(pool, config, auth_config, Arc::new(SystemClock))
}

struct FakeAuthenticator {
    principal: Option<Principal>,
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
            self.principal.clone().ok_or_else(|| {
                atrium_server::ApiError::new(
                    atrium_server::ErrorCode::InvalidToken,
                    "Invalid or expired token.",
                )
            })
        })
    }
}

fn account_identity(role: GlobalRole) -> AccountIdentity {
    let timestamp = OffsetDateTime::from_unix_timestamp(1_800_000_000).expect("timestamp");
    AccountIdentity {
        id: Uuid::now_v7(),
        email: "p207@example.test".to_owned(),
        display_name: "P207 Token User".to_owned(),
        global_role: role,
        status: AccountStatus::Active,
        created_at: timestamp,
        updated_at: timestamp,
    }
}

fn pat_principal(scopes: &[&str]) -> Principal {
    Principal::bearer(
        PrincipalKind::Pat,
        Some(account_identity(GlobalRole::Member)),
        scopes
            .iter()
            .map(|scope| Scope::parse(scope).expect("scope"))
            .collect(),
        vec![ProjectId::from_uuid(Uuid::now_v7())],
        false,
        Some(PatId::from_uuid(Uuid::now_v7())),
        None,
        None,
    )
}

fn agent_principal() -> Principal {
    Principal::bearer(
        PrincipalKind::AgentToken,
        None,
        vec![Scope::parse("worker:claim").expect("scope")],
        vec![ProjectId::from_uuid(Uuid::now_v7())],
        false,
        None,
        Some(AgentTokenId::from_uuid(Uuid::now_v7())),
        None,
    )
}

fn state_with_principal(principal: Principal) -> AppState {
    let state = test_state();
    state
        .auth()
        .install_bearer_authenticator(Arc::new(FakeAuthenticator {
            principal: Some(principal),
        }));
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
        let header_value = self
            .headers
            .get("x-request-id")
            .and_then(|value| value.to_str().ok())
            .expect("x-request-id");
        assert_eq!(self.body["error"]["request_id"], header_value);
        Uuid::parse_str(header_value).expect("uuid request id");
        assert_eq!(
            self.headers
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/json")
        );
        assert!(!self.text.contains(TEST_TOKEN));
        assert!(!self.text.contains("TEST_LazySecretP207"));
    }
}

async fn send(state: AppState, mut request: Request<Body>) -> ResponseData {
    request
        .headers_mut()
        .entry("user-agent")
        .or_insert_with(|| "AtriumP207Test/1.0".parse().unwrap());
    let response = build_router(state)
        .oneshot(request)
        .await
        .expect("infallible response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    let text = String::from_utf8(bytes.to_vec()).expect("utf8");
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
async fn p2_routes_require_auth_and_return_json_envelopes() {
    let id = Uuid::now_v7();
    for (method, uri) in [
        (Method::GET, format!("/api/v1/tasks/{id}")),
        (Method::POST, format!("/api/v1/tasks/{id}/queue")),
        (Method::POST, format!("/api/v1/tasks/{id}/cancel")),
        (Method::GET, format!("/api/v1/projects/{id}/tasks")),
        (Method::POST, format!("/api/v1/projects/{id}/tasks")),
        (Method::GET, format!("/api/v1/runs/{id}")),
        (Method::GET, format!("/api/v1/runs/{id}/evidence")),
        (Method::GET, format!("/api/v1/runs/{id}/events")),
        (Method::POST, format!("/api/v1/runs/{id}/review")),
        (Method::POST, format!("/api/v1/runs/{id}/cancel")),
        (Method::POST, format!("/api/v1/runs/{id}/artifacts")),
        (Method::GET, format!("/api/v1/artifacts/{id}")),
        (Method::GET, format!("/api/v1/projects/{id}/loop")),
        (Method::POST, format!("/api/v1/projects/{id}/loop/pause")),
        (Method::GET, "/api/v1/events".to_owned()),
        (Method::GET, format!("/api/v1/projects/{id}/events")),
    ] {
        let response = send(test_state(), request(method.clone(), &uri, None, "")).await;
        assert_eq!(response.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
        response.assert_envelope(StatusCode::UNAUTHORIZED, "auth_required");
    }
}

#[tokio::test]
async fn invalid_bearer_token_returns_www_authenticate_and_agent_tokens_are_restricted() {
    let invalid = send(
        test_state(),
        request(Method::GET, "/api/v1/events", None, ""),
    )
    .await;
    assert_eq!(invalid.status, StatusCode::UNAUTHORIZED);

    let mut bad_bearer = request(Method::GET, "/api/v1/events", None, "");
    bad_bearer.headers_mut().insert(
        header::AUTHORIZATION,
        "Bearer atr_pat_TEST_invalid_token_value".parse().unwrap(),
    );
    let response = send(test_state(), bad_bearer).await;
    assert_eq!(response.status, StatusCode::UNAUTHORIZED);
    response.assert_envelope(StatusCode::UNAUTHORIZED, "invalid_token");
    assert_eq!(
        response
            .headers
            .get(header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok()),
        Some("Bearer realm=\"atrium\", error=\"invalid_token\"")
    );
    assert!(!response.text.contains("atr_pat_TEST_invalid_token_value"));

    let id = Uuid::now_v7();
    for uri in [
        format!("/api/v1/tasks/{id}"),
        format!("/api/v1/runs/{id}"),
        format!("/api/v1/projects/{id}/loop"),
        "/api/v1/events".to_owned(),
    ] {
        let state = state_with_principal(agent_principal());
        let response = send(state, bearer_request(Method::GET, &uri, None, "")).await;
        assert_eq!(response.status, StatusCode::FORBIDDEN, "GET {uri}");
        response.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");
    }
}

#[tokio::test]
async fn pat_without_events_scope_is_denied_before_database_access() {
    let state = state_with_principal(pat_principal(&["task:read"]));
    let response = send(
        state,
        bearer_request(Method::GET, "/api/v1/events", None, ""),
    )
    .await;
    assert_eq!(response.status, StatusCode::FORBIDDEN);
    response.assert_envelope(StatusCode::FORBIDDEN, "insufficient_scope");
}

#[tokio::test]
async fn sse_query_and_last_event_id_validation_returns_typed_400_before_database() {
    let state = state_with_principal(pat_principal(&["events:read"]));
    let invalid_header = send(state, {
        let mut request = bearer_request(Method::GET, "/api/v1/events", None, "");
        request
            .headers_mut()
            .insert("last-event-id", "not-a-seq".parse().unwrap());
        request
    })
    .await;
    invalid_header.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");
    assert_eq!(
        invalid_header.body["error"]["details"]["issues"][0]["location"],
        "header"
    );
    assert_eq!(
        invalid_header.body["error"]["details"]["issues"][0]["path"],
        "/Last-Event-ID"
    );

    let state = state_with_principal(pat_principal(&["events:read"]));
    let negative_query = send(
        state,
        bearer_request(Method::GET, "/api/v1/events?last_event_id=-1", None, ""),
    )
    .await;
    negative_query.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");
    assert_eq!(
        negative_query.body["error"]["details"]["issues"][0]["location"],
        "query"
    );

    let state = state_with_principal(pat_principal(&["events:read"]));
    let unknown_query = send(
        state,
        bearer_request(Method::GET, "/api/v1/events?bogus=1", None, ""),
    )
    .await;
    unknown_query.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");

    let state = state_with_principal(pat_principal(&["events:read"]));
    let repeated_query = send(
        state,
        bearer_request(
            Method::GET,
            "/api/v1/events?last_event_id=1&last_event_id=2",
            None,
            "",
        ),
    )
    .await;
    repeated_query.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");

    let state = state_with_principal(pat_principal(&["events:read"]));
    let bad_event_type = send(
        state,
        bearer_request(Method::GET, "/api/v1/events?event_type=BAD", None, ""),
    )
    .await;
    bad_event_type.assert_envelope(StatusCode::BAD_REQUEST, "malformed_request");
}
