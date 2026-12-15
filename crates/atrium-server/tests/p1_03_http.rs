//! P1-03 HTTP router tests that do not require PostgreSQL: unauthenticated admin rejections,
//! strict JSON/content-type handling, query/body validation envelopes and secret non-echoing.

#![allow(clippy::too_many_lines)]

use std::sync::Arc;
use std::time::Duration;

use atrium_server::auth::{AuthConfig, PasswordHasher, SystemClock};
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::{AppState, build_router};
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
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

fn assert_envelope(response: &ResponseData, status: StatusCode, code: &str) {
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
    let parsed = Uuid::parse_str(header_value).expect("request id is a UUID");
    assert_eq!(parsed.get_version_num(), 7);
    assert_eq!(
        response
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    assert_eq!(
        response
            .headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
    assert!(!response.text.contains("TEST_LazySecret"));
}

#[tokio::test]
async fn admin_endpoints_require_authentication_with_401_envelope() {
    let account_id = Uuid::now_v7();
    let reset_id = Uuid::now_v7();
    let invite_id = Uuid::now_v7();
    let cases = [
        (Method::GET, "/api/v1/accounts".to_owned(), None),
        (
            Method::POST,
            "/api/v1/accounts".to_owned(),
            Some(
                r#"{"email":"a@example.test","display_name":"A","password":"TEST_password_value"}"#,
            ),
        ),
        (Method::GET, format!("/api/v1/accounts/{account_id}"), None),
        (
            Method::PATCH,
            format!("/api/v1/accounts/{account_id}"),
            Some(r#"{"display_name":"B"}"#),
        ),
        (
            Method::POST,
            format!("/api/v1/accounts/{account_id}/password-reset"),
            Some("{}"),
        ),
        (
            Method::GET,
            format!("/api/v1/accounts/{account_id}/password-resets"),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/v1/accounts/{account_id}/password-resets/{reset_id}"),
            None,
        ),
        (Method::GET, "/api/v1/invites".to_owned(), None),
        (
            Method::POST,
            "/api/v1/invites".to_owned(),
            Some(r#"{"email":"invite@example.test"}"#),
        ),
        (Method::DELETE, format!("/api/v1/invites/{invite_id}"), None),
    ];
    for (method, uri, body) in cases {
        let req = request(
            method,
            &uri,
            body.map(|_| "application/json"),
            body.unwrap_or_default(),
        );
        let response = send(test_state(), req).await;
        assert_envelope(&response, StatusCode::UNAUTHORIZED, "auth_required");
    }
}

#[tokio::test]
async fn public_endpoints_reject_malformed_bodies_and_unknown_fields() {
    let cases = [
        ("/api/v1/auth/invite/accept", "{\"token\":"),
        ("/api/v1/auth/password/forgot", "{\"email\":"),
        ("/api/v1/auth/password/reset", "{\"token\":"),
    ];
    for (uri, body) in cases {
        let response = send(
            test_state(),
            request(Method::POST, uri, Some("application/json"), body),
        )
        .await;
        assert_envelope(&response, StatusCode::BAD_REQUEST, "malformed_request");
    }

    let unknown = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/invite/accept",
            Some("application/json"),
            &json!({
                "token": "TEST_invite_token_never_echoed",
                "display_name": "Invitee",
                "password": "TEST_password_never_echoed",
                "extra": true,
            })
            .to_string(),
        ),
    )
    .await;
    assert_envelope(&unknown, StatusCode::BAD_REQUEST, "malformed_request");
    assert!(!unknown.text.contains("TEST_invite_token_never_echoed"));
    assert!(!unknown.text.contains("TEST_password_never_echoed"));

    let missing_type = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/password/forgot",
            None,
            r#"{"email":"user@example.test"}"#,
        ),
    )
    .await;
    assert_envelope(
        &missing_type,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
    );

    let form = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some("application/x-www-form-urlencoded"),
            "email=user%40example.test",
        ),
    )
    .await;
    assert_envelope(
        &form,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
    );
}

#[tokio::test]
async fn public_endpoint_validation_returns_sorted_issues_without_echoing_secrets() {
    let invite = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/invite/accept",
            Some("application/json; charset=utf-8"),
            &json!({
                "token": "",
                "display_name": "   ",
                "password": "",
                "extra": true,
            })
            .to_string(),
        ),
    )
    .await;
    assert_envelope(&invite, StatusCode::BAD_REQUEST, "malformed_request");

    let invite = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/invite/accept",
            Some("application/json"),
            &json!({
                "token": "",
                "display_name": "",
                "password": "",
            })
            .to_string(),
        ),
    )
    .await;
    assert_envelope(
        &invite,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let issues = invite.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues array");
    assert_eq!(issues.len(), 3);
    assert_eq!(issues[0]["path"], "/display_name");
    assert_eq!(issues[1]["path"], "/password");
    assert_eq!(issues[2]["path"], "/token");

    let weak_accept = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/invite/accept",
            Some("application/json"),
            &json!({
                "token": "TEST_invite_token_never_echoed",
                "display_name": "Invitee",
                "password": "tiny-SECRET",
            })
            .to_string(),
        ),
    )
    .await;
    assert_envelope(
        &weak_accept,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        weak_accept.body["error"]["details"]["issues"][0]["path"],
        "/password"
    );
    assert_eq!(
        weak_accept.body["error"]["details"]["issues"][0]["code"],
        "too_short"
    );
    assert!(!weak_accept.text.contains("tiny-SECRET"));
    assert!(!weak_accept.text.contains("TEST_invite_token_never_echoed"));

    let forgot = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some("application/json"),
            r#"{"email":"not-an-email"}"#,
        ),
    )
    .await;
    assert_envelope(
        &forgot,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        forgot.body["error"]["details"]["issues"][0]["path"],
        "/email"
    );
    assert!(!forgot.text.contains("not-an-email"));

    let reset = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/password/reset",
            Some("application/json"),
            &json!({
                "token": "",
                "new_password": "",
                "extra": true,
            })
            .to_string(),
        ),
    )
    .await;
    assert_envelope(&reset, StatusCode::BAD_REQUEST, "malformed_request");

    let reset = send(
        test_state(),
        request(
            Method::POST,
            "/api/v1/auth/password/reset",
            Some("application/json"),
            &json!({
                "token": "",
                "new_password": "",
            })
            .to_string(),
        ),
    )
    .await;
    assert_envelope(
        &reset,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    let issues = reset.body["error"]["details"]["issues"]
        .as_array()
        .expect("issues array");
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0]["path"], "/new_password");
    assert_eq!(issues[1]["path"], "/token");
    assert!(!reset.text.contains("TEST_"));
}
