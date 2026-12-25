//! P9-13 AI role assistant native provider adapter coverage:
//! config validation/redaction, native provider draft generation through a fake HTTP
//! OpenAI-compatible endpoint, prompt redaction/bounds, strict output validation and typed
//! provider failures without persistence.

#![allow(clippy::too_many_lines, clippy::similar_names)]

#[path = "p7_03_support/mod.rs"]
mod p7_03_support;
#[path = "support/mod.rs"]
mod support;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use atrium_server::AppState;
use atrium_server::ai::{
    AI_API_KEY_ENV, AI_BASE_URL_ENV, AI_MODEL_ENV, AI_PROVIDER_ENV, AI_TIMEOUT_MS_ENV,
};
use atrium_server::artifacts::{ArtifactConfig, ArtifactStore};
use atrium_server::auth::{AuthConfig, Clock, ManualClock, PasswordHasher};
use atrium_server::build_router;
use atrium_server::config::{DATABASE_URL_ENV, ServerConfig};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::routing::post;
use axum::{Router, serve};
use p7_03_support::{TestApp, login, seed_account, seed_project, send_json};
use serde_json::{Value, json};
use support::db::migrated_test_db_or_skip;
use time::OffsetDateTime;
use tokio::net::TcpListener;
use uuid::Uuid;

fn fixed_time() -> OffsetDateTime {
    atrium_contracts::time::Timestamp::parse("2026-07-15T10:00:00.000Z")
        .map(|ts| {
            OffsetDateTime::from_unix_timestamp_nanos(i128::from(ts.unix_millis()) * 1_000_000)
                .expect("convert timestamp")
        })
        .expect("timestamp")
}

type ProviderRequests = Arc<Mutex<Vec<(Option<String>, Value)>>>;

struct FakeProvider {
    base_url: String,
    requests: ProviderRequests,
}

#[derive(Clone)]
struct FakeProviderState {
    requests: ProviderRequests,
}

async fn fake_chat_completion(
    State(state): State<FakeProviderState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    state
        .requests
        .lock()
        .expect("requests lock")
        .push((auth, body.clone()));
    let user = body["messages"][1]["content"].as_str().unwrap_or("");
    if user.contains("PROVIDER_ERROR") {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "provider failed with TEST_ProviderBodySecret"})),
        );
    }
    let content = if user.contains("INVALID_OUTPUT") {
        "this is not json".to_owned()
    } else {
        r#"```json
{"name":"Security Auditor","key":"security_auditor","agent_name":"security-auditor","model":"openai/gpt-5","prompt":"You are Security Auditor. Inspect risks, verify evidence and report honestly.","permissions":{"edit":"deny","shell":"ask","subagent":"deny"}}
```"#
            .to_owned()
    };
    (
        StatusCode::OK,
        Json(json!({
            "choices": [{ "message": { "role": "assistant", "content": content } }]
        })),
    )
}

async fn spawn_fake_provider() -> FakeProvider {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let router = Router::new()
        .route("/v1/chat/completions", post(fake_chat_completion))
        .with_state(FakeProviderState {
            requests: Arc::clone(&requests),
        });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fake provider");
    let address = listener.local_addr().expect("fake provider address");
    tokio::spawn(async move {
        let _ = serve(listener, router).await;
    });
    FakeProvider {
        base_url: format!("http://{address}/v1"),
        requests,
    }
}

fn app_with_env(db: &support::db::TestDatabase, pairs: &[(&str, &str)]) -> TestApp {
    let pool = db.pool().clone();
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    let config =
        ServerConfig::from_lookup(|name| map.get(name).cloned()).expect("valid test server config");
    let auth_config =
        AuthConfig::from_server_config(&config).with_password_hasher(PasswordHasher::testing());
    let artifact_root: PathBuf =
        std::env::temp_dir().join(format!("atrium-p913-{}", Uuid::now_v7()));
    let clock = Arc::new(ManualClock::new(fixed_time()));
    let dyn_clock: Arc<dyn Clock> = clock.clone();
    let state =
        AppState::with_auth(pool.clone(), config, auth_config, dyn_clock).with_artifact_store(
            ArtifactStore::new(ArtifactConfig::new(artifact_root.clone(), 1024 * 1024)),
        );
    let router = build_router(state.clone());
    TestApp {
        router,
        state,
        pool,
        artifact_root,
        clock,
    }
}

#[test]
fn ai_provider_config_defaults_disabled_validates_and_redacts_key() {
    let db_url = "postgres://atrium:atrium@localhost:5432/atrium_dev";
    let default =
        ServerConfig::from_lookup(|name| (name == DATABASE_URL_ENV).then(|| db_url.to_owned()))
            .expect("default config");
    assert!(!default.ai_provider().is_enabled());
    assert_eq!(default.ai_provider().mode().as_str(), "disabled");

    let enabled = ServerConfig::from_lookup(|name| match name {
        DATABASE_URL_ENV => Some(db_url.to_owned()),
        AI_PROVIDER_ENV => Some("openai_compatible".to_owned()),
        AI_BASE_URL_ENV => Some("https://provider.example.test/v1/".to_owned()),
        AI_MODEL_ENV => Some("test-model".to_owned()),
        AI_API_KEY_ENV => Some("TEST_ConfigProviderSecret_123".to_owned()),
        AI_TIMEOUT_MS_ENV => Some("15000".to_owned()),
        _ => None,
    })
    .expect("enabled config");
    assert!(enabled.ai_provider().is_enabled());
    assert_eq!(
        enabled.ai_provider().chat_completions_url().as_deref(),
        Some("https://provider.example.test/v1/chat/completions")
    );
    assert_eq!(enabled.ai_provider().timeout().as_millis(), 15_000);
    let debug = format!("{enabled:?}");
    assert!(!debug.contains("TEST_ConfigProviderSecret_123"));
    assert!(debug.contains("[REDACTED]"));

    for (pairs, expected) in [
        (
            vec![(AI_PROVIDER_ENV, "unknown")],
            atrium_server::config::ConfigError::InvalidAiProviderMode,
        ),
        (
            vec![
                (AI_PROVIDER_ENV, "openai_compatible"),
                (AI_BASE_URL_ENV, "ftp://provider.example.test"),
                (AI_MODEL_ENV, "m"),
            ],
            atrium_server::config::ConfigError::InvalidAiProviderBaseUrl,
        ),
        (
            vec![
                (AI_PROVIDER_ENV, "openai_compatible"),
                (AI_BASE_URL_ENV, "https://provider.example.test/v1"),
            ],
            atrium_server::config::ConfigError::InvalidAiProviderModel,
        ),
    ] {
        let mut map: HashMap<&str, &str> = HashMap::new();
        map.insert(DATABASE_URL_ENV, db_url);
        for (key, value) in pairs {
            map.insert(key, value);
        }
        let error =
            ServerConfig::from_lookup(|name| map.get(name).map(|value| (*value).to_owned()))
                .expect_err("invalid provider config");
        assert_eq!(error, expected);
    }
}

#[tokio::test]
async fn draft_assistant_uses_native_provider_validates_output_and_redacts_secrets() {
    let Some(db) = migrated_test_db_or_skip("p913_role_assistant_provider").await else {
        return;
    };
    let provider = spawn_fake_provider().await;
    let app = app_with_env(
        &db,
        &[
            (DATABASE_URL_ENV, db.url()),
            (AI_PROVIDER_ENV, "openai_compatible"),
            (AI_BASE_URL_ENV, &provider.base_url),
            (AI_MODEL_ENV, "test-model"),
            (AI_API_KEY_ENV, "TEST_ProviderKey_456"),
            (AI_TIMEOUT_MS_ENV, "2000"),
        ],
    );
    let owner = seed_account(&app.pool, "p913-ai-owner@example.test", "owner").await;
    let project = seed_project(&app.pool, "p913-ai", "P913 AI Project", owner).await;
    let session = login(&app, "p913-ai-owner@example.test").await;
    let role_count_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM roles WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("role count");
    let path = format!("/api/v1/projects/{project}/roles/draft-assistant");

    // Native provider draft: request carries bearer key and redacted prompt; response is strict.
    let response = send_json(
        &app,
        Method::POST,
        &path,
        session.mutation_headers(),
        Some(&json!({
            "name": "Security Auditor",
            "brief": "Audit API security and include token=TEST_BriefSecret_999 from the brief."
        })),
    )
    .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    assert_eq!(response.body["source"], "native_provider");
    assert_eq!(response.body["name"], "Security Auditor");
    assert_eq!(response.body["key"], "security_auditor");
    assert_eq!(response.body["agent_name"], "security-auditor");
    assert_eq!(response.body["model"], "openai/gpt-5");
    assert_eq!(
        response.body["prompt"],
        "You are Security Auditor. Inspect risks, verify evidence and report honestly."
    );
    assert_eq!(response.body["permissions"]["edit"], "deny");
    assert_eq!(response.body["permissions"]["shell"], "ask");
    assert_eq!(response.body["permissions"]["subagent"], "deny");
    assert_eq!(response.body["requires_human_confirmation"], true);
    assert!(!response.text.contains("TEST_BriefSecret_999"));
    assert!(!response.text.contains("TEST_ProviderKey_456"));
    let role_count_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM roles WHERE project_id = $1")
            .bind(project)
            .fetch_one(&app.pool)
            .await
            .expect("role count");
    assert_eq!(role_count_before, role_count_after);

    {
        let requests = provider.requests.lock().expect("requests lock");
        let (auth, body) = requests.last().expect("provider request");
        assert_eq!(auth.as_deref(), Some("Bearer TEST_ProviderKey_456"));
        assert_eq!(body["model"], "test-model");
        let system = body["messages"][0]["content"].as_str().unwrap_or("");
        let user = body["messages"][1]["content"].as_str().unwrap_or("");
        assert!(system.contains("JSON object"));
        assert!(user.contains("P913 AI Project"));
        assert!(user.contains("[REDACTED]"));
        assert!(!user.contains("TEST_BriefSecret_999"));
    }

    // Invalid provider output and provider HTTP errors map to typed 503 without leaking bodies.
    for brief in ["INVALID_OUTPUT", "PROVIDER_ERROR"] {
        let failed = send_json(
            &app,
            Method::POST,
            &path,
            session.mutation_headers(),
            Some(&json!({ "name": "Broken Role", "brief": brief })),
        )
        .await;
        failed.assert_error(StatusCode::SERVICE_UNAVAILABLE, "dependency_unavailable");
        assert!(!failed.text.contains("TEST_ProviderBodySecret"));
        assert!(!failed.text.contains("TEST_ProviderKey_456"));
    }
}
