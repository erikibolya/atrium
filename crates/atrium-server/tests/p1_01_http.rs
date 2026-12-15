//! P1-01 HTTP skeleton tests: health endpoints, JSON fallback envelope and secret-free responses.

mod support;

use std::time::Duration;

use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use atrium_server::{AppState, build_router};
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, StatusCode, header};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

fn test_config(database_url: &str) -> ServerConfig {
    ServerConfig::from_lookup(|name| (name == DATABASE_URL_ENV).then(|| database_url.to_owned()))
        .expect("valid test config")
}

fn lazy_state(database_url: &str, acquire_timeout: Duration) -> AppState {
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(acquire_timeout)
        .connect_lazy(database_url)
        .expect("lazy pool URL");
    AppState::new(pool, test_config(database_url))
}

fn pool_state(pool: PgPool, database_url: &str) -> AppState {
    AppState::new(pool, test_config(database_url))
}

async fn send(state: AppState, uri: &str) -> (StatusCode, HeaderMap, Value, String) {
    let request = Request::builder()
        .uri(uri)
        .body(Body::empty())
        .expect("build request");
    let response = build_router(state)
        .oneshot(request)
        .await
        .expect("infallible response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("read response body");
    let text = String::from_utf8(bytes.to_vec()).expect("UTF-8 body");
    let json: Value = serde_json::from_str(&text).expect("JSON response body");
    (status, headers, json, text)
}

fn assert_request_id_matches_header(headers: &HeaderMap, body: &Value) {
    let header_value = headers
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .expect("x-request-id header");
    let body_value = body["error"]["request_id"]
        .as_str()
        .expect("error.request_id string");
    assert_eq!(header_value, body_value);
    let parsed = Uuid::parse_str(body_value).expect("request_id is UUID");
    assert_eq!(parsed.get_version_num(), 7, "request_id is UUIDv7");
}

#[tokio::test]
async fn health_live_returns_ok_without_database_connection() {
    const SECRET: &str = "TEST_LiveDbSecret";
    let database_url = format!("postgres://atrium:{SECRET}@127.0.0.1:1/atrium_test");
    let state = lazy_state(&database_url, Duration::from_millis(100));

    let (status, headers, body, text) = send(state, "/health/live").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"status": "ok"}));
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    assert!(!text.contains(SECRET));
}

#[tokio::test]
async fn health_ready_returns_503_envelope_when_database_unreachable_and_hides_secrets() {
    const SECRET: &str = "TEST_ReadyDbSecret";
    let database_url = format!("postgres://atrium:{SECRET}@127.0.0.1:1/atrium_test");
    let state = lazy_state(&database_url, Duration::from_millis(150));

    let (status, headers, body, text) = send(state, "/health/ready").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "dependency_unavailable");
    assert_eq!(body["error"]["message"], "Service temporarily unavailable.");
    assert_eq!(body["error"]["retryable"], true);
    assert_eq!(body["error"]["details"]["retry_after_ms"], 1000);
    assert_eq!(
        headers
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok()),
        Some("1")
    );
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    assert_request_id_matches_header(&headers, &body);
    assert!(!text.contains(SECRET));
    assert!(!text.contains("postgres://"));
}

#[tokio::test]
async fn health_ready_returns_200_against_migrated_database() {
    let Some(db) =
        support::db::migrated_test_db_or_skip("health_ready_returns_200_against_migrated_database")
            .await
    else {
        return;
    };
    let state = pool_state(db.pool().clone(), db.url());

    let (status, _, body, _) = send(state, "/health/ready").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"status": "ready"}));

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn health_ready_returns_503_when_migrations_are_pending() {
    let Some(db) =
        support::db::empty_test_db_or_skip("health_ready_returns_503_when_migrations_are_pending")
            .await
    else {
        return;
    };
    let state = pool_state(db.pool().clone(), db.url());

    let (status, headers, body, text) = send(state, "/health/ready").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "dependency_unavailable");
    assert_request_id_matches_header(&headers, &body);
    assert!(!text.contains("postgres://"));

    db.cleanup().await.expect("cleanup test database");
}

#[tokio::test]
async fn unknown_api_route_returns_json_404_envelope() {
    const SECRET: &str = "TEST_UnknownRouteSecret";
    let database_url = format!("postgres://atrium:{SECRET}@127.0.0.1:1/atrium_test");
    let state = lazy_state(&database_url, Duration::from_millis(100));

    let (status, headers, body, text) = send(state, "/api/v1/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    assert_eq!(body["error"]["code"], "not_found");
    assert_eq!(body["error"]["message"], "Resource not found.");
    assert_eq!(body["error"]["retryable"], false);
    assert!(body["error"].get("details").is_none());
    assert_request_id_matches_header(&headers, &body);
    assert!(!text.contains("<html"));
    assert!(!text.contains(SECRET));
}
