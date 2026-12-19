#![allow(clippy::field_reassign_with_default, clippy::too_many_lines)]

//! P2-05 `OpenCode` adapter integration tests against a local fake HTTP+SSE server
//! (`tokio::net::TcpListener`) and the deterministic fake runtime. No external network is used.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use atrium_core::redaction::REDACTED;
use atrium_core::{FailureClass, FailureReason};
use atrium_worker::exec::{CancelToken, CommandRunner, ExecPolicy};
use atrium_worker::opencode::{
    CompletionSignal, EventMode, FakeOpenCodeServer, FakeRuntime, FakeScript, FakeServerConfig,
    FakeServerScenario, OpenCodeClient, OpenCodeConfig, OpenCodeError, OpenCodeEvent,
    OpenCodeEventKind, OpenCodeProcessConfig, OpenCodeRuntime, PromptRunRequest, RuntimeScope,
    SessionOutcome, StreamOptions, run_agent_prompt,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "atrium-p2-05-{label}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        let path = fs::canonicalize(&path).expect("canonical temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn client_for(base_url: &str) -> OpenCodeClient {
    OpenCodeClient::new(OpenCodeConfig::new(base_url)).expect("client config")
}

fn request_for(dir: &Path, prompt: &str) -> PromptRunRequest {
    PromptRunRequest {
        working_directory: dir.to_path_buf(),
        title: "run:test".to_owned(),
        prompt: prompt.to_owned(),
        agent: Some("builder".to_owned()),
        model: Some("anthropic/claude-test#high".to_owned()),
        timeout: None,
        idle_timeout: None,
    }
}

#[tokio::test]
async fn live_probe_reports_online_sessions_and_offline_honestly() {
    let server = FakeOpenCodeServer::start(FakeServerConfig::default())
        .await
        .expect("start fake server");
    let client = client_for(server.base_url());
    let live = client.probe_live().await;
    assert!(live.online);
    assert_eq!(live.version.as_deref(), Some("0.15.2"));
    assert_eq!(live.message, "OpenCode API reachable.");
    assert_eq!(live.sessions.len(), 1);
    assert_eq!(live.sessions[0].session_id, "ses_fake_1");
    assert_eq!(live.sessions[0].status.as_deref(), Some("busy"));
    assert_eq!(live.sessions[0].title.as_deref(), Some("Fake live session"));
    assert!(live.probed_at.unix_millis() > 0);

    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind closed port");
    let port = listener.local_addr().expect("port").port();
    drop(listener);
    let mut config = OpenCodeConfig::new(format!("http://127.0.0.1:{port}"));
    config.health_timeout = std::time::Duration::from_millis(250);
    config.connect_timeout = std::time::Duration::from_millis(250);
    config.request_timeout = std::time::Duration::from_millis(250);
    let offline = OpenCodeClient::new(config)
        .expect("offline client")
        .probe_live()
        .await;
    assert!(!offline.online);
    assert!(offline.version.is_none());
    assert_eq!(
        offline.sessions,
        [] as [atrium_worker::protocol::WorkerOpenCodeLiveSession; 0]
    );
    assert_eq!(offline.message, "OpenCode health probe failed.");
}

#[tokio::test]
async fn happy_path_health_session_prompt_stream_transcript_stats() {
    let server = FakeOpenCodeServer::start(FakeServerConfig::default())
        .await
        .expect("start fake server");
    let client = client_for(server.base_url());
    let dir = TempDir::new("happy");

    let health = client.health().await.expect("health");
    assert_eq!(health.version, "0.15.2");
    assert_eq!(health.health_path, "/api/info");
    assert_eq!(health.accepted_versions, vec!["0.15".to_owned()]);

    let cancel = CancelToken::new();
    let session = client
        .create_session(
            &atrium_worker::opencode::CreateSessionRequest {
                working_directory: dir.path().to_path_buf(),
                title: "run:1".to_owned(),
                agent: Some("builder".to_owned()),
                model: Some("anthropic/claude-test#high".to_owned()),
            },
            &cancel,
        )
        .await
        .expect("create session");
    assert_eq!(session.id, "ses_fake_1");
    assert_eq!(session.title.as_deref(), Some("run:1"));
    assert_eq!(
        session.directory.as_deref(),
        Some(dir.path().to_string_lossy().as_ref())
    );

    client
        .send_prompt("ses_fake_1", "Fixture prompt payload", &cancel)
        .await
        .expect("send prompt");
    assert!(server.wait_for_prompt(Duration::from_secs(1)).await);
    let prompt_body = server
        .request_body_ending_with("/prompt")
        .expect("prompt request");
    let prompt_json: Value = serde_json::from_str(&prompt_body).expect("prompt JSON");
    assert_eq!(prompt_json["text"], "Fixture prompt payload");

    let requests = server.requests();
    let paths: Vec<&str> = requests
        .iter()
        .map(|request| request.path.as_str())
        .collect();
    assert!(paths.contains(&"/api/session"));
    assert!(paths.iter().any(|path| path.ends_with("/agent")));
    assert!(paths.iter().any(|path| path.ends_with("/model")));
    assert!(paths.iter().any(|path| path.ends_with("/prompt")));
    let model_body = server
        .request_body_ending_with("/model")
        .expect("model request");
    assert!(model_body.contains("\"providerID\":\"anthropic\""));
    assert!(model_body.contains("\"id\":\"claude-test\""));
    assert!(model_body.contains("\"variant\":\"high\""));

    let mut events = Vec::new();
    let mut sink = |event: &OpenCodeEvent| events.push(event.clone());
    let outcome = client
        .stream_until_complete("ses_fake_1", &StreamOptions::default(), &cancel, &mut sink)
        .await
        .expect("stream");
    assert_eq!(outcome.completion, CompletionSignal::Idle);
    assert!(!outcome.events_truncated);
    assert_eq!(outcome.skipped_events, 0);
    assert!(outcome.events_emitted >= 4);
    assert!(events.iter().any(|event| {
        event.kind == OpenCodeEventKind::Text
            && event
                .text
                .as_deref()
                .is_some_and(|text| text.contains("regression test"))
    }));
    assert!(events.iter().any(|event| {
        event.kind == OpenCodeEventKind::Tool
            && event.tool_name.as_deref() == Some("bash")
            && event.tool_status.as_deref() == Some("completed")
    }));
    assert!(
        events
            .iter()
            .any(|event| event.kind == OpenCodeEventKind::Idle)
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|request| request.path == "/event")
    );

    let transcript = client
        .fetch_transcript("ses_fake_1", &cancel)
        .await
        .expect("transcript");
    assert_eq!(
        transcript.summary,
        "Completed the task and added a regression test."
    );
    assert_eq!(transcript.outcome, Some(SessionOutcome::Succeeded));
    assert!(transcript.error.is_none());
    assert_eq!(transcript.message_count, 3);

    let stats = client
        .get_stats("ses_fake_1", &cancel)
        .await
        .expect("stats");
    assert_eq!(stats.session_id, "ses_fake_1");
    assert_eq!(stats.model.as_deref(), Some("anthropic/claude-test"));
    assert_eq!(stats.usage.input_tokens, Some(120));
    assert_eq!(stats.usage.output_tokens, Some(45));
    assert_eq!(stats.usage.reasoning_tokens, Some(3));
    assert_eq!(stats.usage.cache_read_tokens, Some(4));
    assert_eq!(stats.usage.cache_write_tokens, Some(5));
    assert_eq!(stats.usage.cost_micros, Some(12_500));
    assert_eq!(stats.usage.total_tokens(), Some(165));
    assert_eq!(stats.usage.to_contract_usage(), (120, 45, 12_500));
    assert_eq!(stats.outcome, Some(SessionOutcome::Succeeded));
    assert_eq!(stats.duration_ms, Some(450));

    client
        .abort_session("ses_fake_1", &cancel)
        .await
        .expect("abort idle session tolerated");
    assert_eq!(server.abort_count(), 1);
}

#[tokio::test]
async fn run_prompt_end_to_end_and_legacy_health_fallback() {
    let mut server_config = FakeServerConfig::default();
    server_config.health_v2_available = false;
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake server");
    let client = client_for(server.base_url());
    let dir = TempDir::new("run");

    let health = client.health().await.expect("legacy health");
    assert_eq!(health.health_path, "/global/health");
    assert_eq!(health.version, "0.15.2");

    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Build the thing."),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run prompt");
    assert_eq!(result.session_id, "ses_fake_1");
    assert_eq!(result.outcome, SessionOutcome::Succeeded);
    assert!(result.summary.contains("Completed the task"));
    assert_eq!(result.stats.usage.input_tokens, Some(120));
    assert!(result.events_emitted >= 4);
    assert!(!result.events_truncated);
}

#[tokio::test]
async fn version_mismatch_offline_and_config_errors_are_typed() {
    let mut server_config = FakeServerConfig::default();
    server_config.version = "9.9.9".to_owned();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake server");
    let client = client_for(server.base_url());
    let error = client.health().await.expect_err("version mismatch");
    assert!(matches!(error, OpenCodeError::VersionMismatch { .. }));
    assert_eq!(error.failure_reason(), FailureReason::OpencodeOffline);
    assert_eq!(error.failure_class(), FailureClass::Infrastructure);
    assert!(error.is_infrastructure());
    assert!(!error.is_task_attributable());
    assert!(!error.retryable());
    assert_eq!(error.code(), "opencode_version_mismatch");

    let accepted_client =
        OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_accepted_versions(["9.9"]))
            .expect("accepted version client");
    assert_eq!(
        accepted_client.health().await.expect("health 9.9").version,
        "9.9.9"
    );

    // Reserve then release a loopback port to obtain an offline endpoint.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let offline = OpenCodeClient::new(
        OpenCodeConfig::new(format!("http://127.0.0.1:{port}"))
            .with_connect_timeout(Duration::from_millis(250))
            .with_health_timeout(Duration::from_millis(250)),
    )
    .expect("offline client");
    let error = offline.health().await.expect_err("offline");
    assert!(matches!(error, OpenCodeError::Offline { .. }));
    assert_eq!(error.failure_reason(), FailureReason::OpencodeOffline);
    assert!(error.is_infrastructure());
    assert!(error.retryable());
    assert_eq!(error.code(), "opencode_offline");

    for config in [
        OpenCodeConfig::new("https://127.0.0.1:4096"),
        OpenCodeConfig::new("not a url"),
        OpenCodeConfig::new("http://user:pass@127.0.0.1:4096"),
        OpenCodeConfig::new("http://127.0.0.1:4096").with_model("missing-provider"),
        OpenCodeConfig::new("http://127.0.0.1:4096")
            .with_basic_auth_password_env("ATRIUM_P2_05_MISSING_ENV"),
        OpenCodeConfig::new("http://127.0.0.1:4096").with_prompt_timeout(Duration::ZERO),
    ] {
        let error = OpenCodeClient::new(config).expect_err("invalid config");
        assert!(matches!(error, OpenCodeError::Config { .. }));
        assert_eq!(error.failure_reason(), FailureReason::ConfigurationFailed);
        assert_eq!(error.failure_class(), FailureClass::Configuration);
        assert!(!error.is_infrastructure());
        assert_eq!(error.code(), "opencode_config_invalid");
    }
}

#[tokio::test]
async fn basic_auth_header_sent_and_secret_never_echoed() {
    let secret = "TEST_OpencodePassword_123";
    let wrong = "TEST_WrongPassword_456";
    let mut server_config = FakeServerConfig::default();
    server_config.expected_basic_auth = Some(("opencode".to_owned(), secret.to_owned()));
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake server");

    let config = OpenCodeConfig::new(server.base_url()).with_basic_auth("opencode", secret);
    let debug_config = format!("{config:?}");
    assert!(!debug_config.contains(secret));
    assert!(debug_config.contains("[REDACTED]"));

    let client = OpenCodeClient::new(config).expect("auth client");
    assert!(client.health().await.is_ok());
    let requests = server.requests();
    let auth = requests[0]
        .authorization
        .as_deref()
        .expect("authorization header");
    let expected = format!("Basic {}", {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(format!("opencode:{secret}"))
    });
    assert_eq!(auth, expected.as_str());

    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_basic_auth("opencode", wrong)
            .with_known_secret(wrong),
    )
    .expect("wrong auth client");
    assert!(!format!("{client:?}").contains(wrong));
    let error = client.health().await.expect_err("unauthorized");
    assert!(matches!(
        error,
        OpenCodeError::HttpStatus { status: 401, .. }
    ));
    assert_eq!(error.failure_class(), FailureClass::Infrastructure);
    let display = format!("{error} {error:?}");
    assert!(!display.contains(secret));
    assert!(!display.contains(wrong));
    assert!(!display.contains("Basic "));
}

#[tokio::test]
async fn secrets_are_redacted_in_events_errors_and_summaries() {
    let secret = "TEST_ProviderSecret_789";
    let token = "atr_pat_TEST_0123456789abcdefghijklmnopqrstuvwxyz";
    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::AgentError;
    server_config.error_message = format!("provider failed password={secret} token={token}");
    server_config.summary = format!("summary with {secret}");
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake server");
    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_basic_auth("opencode", "TEST_AuthPassword")
            .with_known_secret(secret),
    )
    .expect("client");
    let dir = TempDir::new("secrets");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Do it."),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect_err("agent error");
    let rendered_error = format!("{error} {error:?}");
    assert!(!rendered_error.contains(secret));
    assert!(!rendered_error.contains(token));
    assert!(!rendered_error.contains("TEST_AuthPassword"));
    assert!(rendered_error.contains(REDACTED) || rendered_error.contains("redacted"));
    let events_json = serde_json::to_string(&events).expect("events json");
    assert!(!events_json.contains(secret));
    assert!(!events_json.contains(token));
    assert!(!events_json.contains("TEST_AuthPassword"));
    assert!(
        events
            .iter()
            .any(|event| event.kind == OpenCodeEventKind::Error)
    );

    let mut server_config = FakeServerConfig::default();
    server_config.summary = format!("finished password={secret} {token}");
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start success server");
    let client =
        OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_known_secret(secret))
            .expect("client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Do it."),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run");
    assert!(!result.summary.contains(secret));
    assert!(!result.summary.contains(token));
    assert!(result.summary.contains(REDACTED));
    let events_json = serde_json::to_string(&events).expect("events json");
    assert!(!events_json.contains(secret));
    assert!(!events_json.contains(token));
}

#[tokio::test]
async fn agent_error_event_is_task_attributable_and_idle_failure_is_too() {
    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::AgentError;
    server_config.error_code = "ProviderError".to_owned();
    server_config.error_message = "provider rejected request".to_owned();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start server");
    let client = client_for(server.base_url());
    let dir = TempDir::new("agent-error");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Do it."),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect_err("agent error");
    assert!(matches!(
        &error,
        OpenCodeError::AgentFailed { code: Some(code), .. } if code == "ProviderError"
    ));
    assert_eq!(error.failure_reason(), FailureReason::OpencodeFailed);
    assert_eq!(error.failure_class(), FailureClass::TaskAttributable);
    assert!(error.is_task_attributable());
    assert!(!error.is_infrastructure());
    assert!(!error.retryable());
    assert_eq!(error.code(), "opencode_failed");
    assert!(events.iter().any(|event| {
        event.kind == OpenCodeEventKind::Error
            && event.error_code.as_deref() == Some("ProviderError")
    }));

    // Idle outcome failed: stream completes idle, transcript/stats reveal the failure.
    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::IdleFailed;
    server_config.error_message = "reviewer output invalid".to_owned();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start server");
    let client = client_for(server.base_url());
    let cancel = CancelToken::new();
    let session = client
        .create_session(
            &atrium_worker::opencode::CreateSessionRequest {
                working_directory: dir.path().to_path_buf(),
                title: "idle failed".to_owned(),
                agent: None,
                model: None,
            },
            &cancel,
        )
        .await
        .expect("session");
    client
        .send_prompt(&session.id, "prompt", &cancel)
        .await
        .expect("prompt");
    let stream = client
        .stream_until_complete(&session.id, &StreamOptions::default(), &cancel, &mut |_| {})
        .await
        .expect("stream");
    assert_eq!(stream.completion, CompletionSignal::Idle);
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Do it."),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect_err("idle failed");
    assert!(matches!(error, OpenCodeError::AgentFailed { .. }));
    assert!(error.is_task_attributable());

    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::Interrupted;
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start server");
    let client = client_for(server.base_url());
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Do it."),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect_err("interrupted");
    assert!(matches!(error, OpenCodeError::Interrupted { .. }));
    assert!(error.is_cancelled());
    assert!(error.is_infrastructure());
    assert_eq!(error.failure_reason(), FailureReason::Infrastructure);
}

#[tokio::test]
async fn malformed_non_utf8_oversized_and_unknown_events_are_tolerated() {
    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::Malformed;
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start server");
    let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_max_events(64))
        .expect("client");
    let dir = TempDir::new("malformed");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Do it."),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run survives malformed events");
    assert!(result.skipped_events >= 2);
    assert!(events.iter().any(|event| {
        event.kind == OpenCodeEventKind::Text
            && event
                .text
                .as_deref()
                .is_some_and(|text| text.contains("recovered after malformed events"))
    }));
    assert!(
        events
            .iter()
            .any(|event| event.kind == OpenCodeEventKind::Unknown)
    );
    assert!(result.events_emitted <= 64);

    // Event count and text caps are enforced.
    let mut server_config = FakeServerConfig::default();
    server_config.summary = "x".repeat(10_000);
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start server");
    let mut text_cap_config = OpenCodeConfig::new(server.base_url()).with_max_events(1);
    text_cap_config.max_event_text_bytes = 32;
    let text_cap_client = OpenCodeClient::new(text_cap_config).expect("text cap client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let outcome = text_cap_client
        .stream_until_complete(
            "ses_fake_1",
            &StreamOptions::default(),
            &CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("stream capped");
    assert_eq!(outcome.completion, CompletionSignal::Idle);
    assert_eq!(outcome.events_emitted, 1);
    assert!(outcome.events_truncated);

    let mut text_cap_config = OpenCodeConfig::new(server.base_url());
    text_cap_config.max_event_text_bytes = 32;
    let text_cap_client = OpenCodeClient::new(text_cap_config).expect("text cap client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let outcome = text_cap_client
        .stream_until_complete(
            "ses_fake_1",
            &StreamOptions::default(),
            &CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("stream text capped");
    assert_eq!(outcome.completion, CompletionSignal::Idle);
    assert!(!outcome.events_truncated);
    assert!(events.iter().any(|event| event.truncated));
    let capped_text = events
        .iter()
        .filter_map(|event| event.text.as_deref())
        .map(str::len)
        .max()
        .unwrap_or(0);
    assert!(capped_text <= 32);
}

#[tokio::test]
async fn timeout_and_cancellation_abort_the_session() {
    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::Slow;
    server_config.slow_hold = Duration::from_secs(5);
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start slow server");
    let server = Arc::new(server);
    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_prompt_timeout(Duration::from_millis(120))
            .with_stream_idle_timeout(Duration::from_millis(80)),
    )
    .expect("client");
    let dir = TempDir::new("timeout");

    let error = client
        .run_prompt(
            &request_for(dir.path(), "Slow task"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect_err("timeout");
    assert!(matches!(error, OpenCodeError::Timeout { .. }));
    assert_eq!(error.failure_reason(), FailureReason::Timeout);
    assert!(error.is_infrastructure());
    assert!(error.retryable());
    assert!(
        server.wait_for_abort(Duration::from_secs(1)).await,
        "timeout must abort the OpenCode session"
    );
    assert_eq!(server.abort_count(), 1);

    // Cancellation while waiting aborts the session and returns Cancelled.
    let mut server_config = FakeServerConfig::default();
    server_config.scenario = FakeServerScenario::Slow;
    server_config.slow_hold = Duration::from_secs(5);
    let server = Arc::new(
        FakeOpenCodeServer::start(server_config)
            .await
            .expect("start slow server"),
    );
    let client = Arc::new(
        OpenCodeClient::new(
            OpenCodeConfig::new(server.base_url()).with_stream_idle_timeout(Duration::from_secs(5)),
        )
        .expect("cancel client"),
    );
    let cancel = CancelToken::new();
    let run_cancel = cancel.clone();
    let request = request_for(dir.path(), "Cancel me");
    let task = tokio::spawn(async move {
        let client = Arc::clone(&client);
        let mut on_event = |_: &OpenCodeEvent| {};
        client.run_prompt(&request, run_cancel, &mut on_event).await
    });
    tokio::time::sleep(Duration::from_millis(80)).await;
    cancel.cancel();
    let error = task.await.expect("task join").expect_err("cancelled");
    assert!(matches!(error, OpenCodeError::Cancelled { .. }));
    assert!(error.is_cancelled());
    assert!(error.is_infrastructure());
    assert_eq!(error.failure_reason(), FailureReason::Infrastructure);
    assert!(server.wait_for_abort(Duration::from_secs(1)).await);
}

#[tokio::test]
async fn poll_mode_and_missing_stats_fields_are_honest() {
    let mut server_config = FakeServerConfig::default();
    server_config.poll_busy_polls = 1;
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start poll server");
    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_event_mode(EventMode::Poll)
            .with_poll_interval(Duration::from_millis(10)),
    )
    .expect("poll client");
    let dir = TempDir::new("poll");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Poll task"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("poll run");
    assert_eq!(result.outcome, SessionOutcome::Succeeded);
    assert_eq!(result.events_emitted, 1);
    assert!(
        events
            .iter()
            .any(|event| event.kind == OpenCodeEventKind::Idle)
    );
    let session_gets = server
        .requests()
        .iter()
        .filter(|request| request.method == "GET" && request.path.matches('/').count() == 3)
        .count();
    assert!(session_gets >= 2);

    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_fields = true;
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start stats server");
    let client = client_for(server.base_url());
    let stats = client
        .get_stats("ses_fake_1", &CancelToken::new())
        .await
        .expect("missing stats");
    assert_eq!(stats.session_id, "ses_fake_1");
    assert_eq!(stats.model, None);
    assert_eq!(stats.usage.input_tokens, None);
    assert_eq!(stats.usage.output_tokens, None);
    assert_eq!(stats.usage.cost_micros, None);
    assert_eq!(stats.usage.total_tokens(), None);
    assert_eq!(stats.outcome, None);
    assert_eq!(stats.duration_ms, None);
}

#[tokio::test]
async fn http_chunked_responses_are_decoded() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("addr");
    let server_task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let mut reader = BufReader::new(&mut stream);
        let mut line = String::new();
        let _ = reader.read_line(&mut line).await;
        loop {
            let mut header = String::new();
            let _ = reader.read_line(&mut header).await;
            if header.trim().is_empty() {
                break;
            }
        }
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n";
        stream.write_all(head.as_bytes()).await.expect("head");
        for chunk in ["{\"ver", "sion\":\"0.", "15.4\"}"] {
            stream
                .write_all(format!("{:x}\r\n{}\r\n", chunk.len(), chunk).as_bytes())
                .await
                .expect("chunk");
        }
        stream.write_all(b"0\r\n\r\n").await.expect("end");
        stream.flush().await.expect("flush");
    });
    let client = client_for(&format!("http://127.0.0.1:{}", address.port()));
    let health = client.health().await.expect("chunked health");
    assert_eq!(health.version, "0.15.4");
    server_task.abort();
}

#[tokio::test]
async fn fake_runtime_scripts_edits_verdicts_failures_and_classification() {
    let dir = TempDir::new("fake");
    let runtime = FakeRuntime::with_scripts(vec![
        FakeScript::success("builder finished")
            .with_text_event("editing file")
            .with_usage(50, 25, 2500)
            .with_file_edit("src/generated.txt", "hello from fake runtime"),
        FakeScript::success("{\"verdict\":\"approve\",\"summary\":\"ok\"}"),
    ]);
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = run_agent_prompt(
        &runtime,
        &request_for(dir.path(), "Build it"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect("first run");
    assert_eq!(result.summary, "builder finished");
    assert_eq!(result.outcome, SessionOutcome::Succeeded);
    assert_eq!(result.stats.usage.input_tokens, Some(50));
    assert_eq!(result.stats.usage.output_tokens, Some(25));
    assert_eq!(result.stats.usage.cost_micros, Some(2500));
    assert_eq!(events.len(), 1);
    assert_eq!(
        fs::read_to_string(dir.path().join("src/generated.txt")).expect("scripted edit"),
        "hello from fake runtime"
    );

    let mut on_event = |_: &OpenCodeEvent| {};
    let review = run_agent_prompt(
        &runtime,
        &request_for(dir.path(), "Review it"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect("review run");
    assert!(review.summary.contains("\"verdict\":\"approve\""));
    let recorded = runtime.recorded();
    assert_eq!(recorded.sessions.len(), 2);
    assert_eq!(recorded.prompts, vec!["Build it", "Review it"]);
    assert_eq!(recorded.applied_edits.len(), 1);
    runtime.stop().await.expect("stop");
    assert!(runtime.recorded().stopped);

    let failing = FakeRuntime::new(FakeScript::failed("ReviewerError", "malformed verdict"));
    let error = run_agent_prompt(
        &failing,
        &request_for(dir.path(), "Failing run"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect_err("failed script");
    assert!(matches!(error, OpenCodeError::AgentFailed { .. }));
    assert!(error.is_task_attributable());
    assert!(!error.is_infrastructure());

    let timed_out = FakeRuntime::new(FakeScript {
        stream_error: Some(OpenCodeError::timeout("wait", Duration::from_millis(50))),
        ..FakeScript::default()
    });
    let error = run_agent_prompt(
        &timed_out,
        &request_for(dir.path(), "Timeout run"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect_err("timeout script");
    assert!(matches!(error, OpenCodeError::Timeout { .. }));
    assert!(error.is_infrastructure());
    assert_eq!(timed_out.recorded().aborts.len(), 1);

    let bad_edit =
        FakeRuntime::new(FakeScript::success("x").with_file_edit("../escape.txt", "nope"));
    let error = run_agent_prompt(
        &bad_edit,
        &request_for(dir.path(), "Bad edit"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect_err("path escape");
    assert!(matches!(error, OpenCodeError::AgentFailed { .. }));
    assert_eq!(bad_edit.recorded().applied_edits, Vec::<String>::new());

    let health = runtime
        .start(RuntimeScope {
            working_directory: Some(dir.path().to_path_buf()),
            run_root: None,
        })
        .await
        .expect("fake start");
    assert_eq!(health.version, "0.15.0-fake");
}

#[tokio::test]
async fn error_classification_uses_shared_core_rules() {
    let cases: [(OpenCodeError, FailureReason, FailureClass, bool); 6] = [
        (
            OpenCodeError::config("bad"),
            FailureReason::ConfigurationFailed,
            FailureClass::Configuration,
            false,
        ),
        (
            OpenCodeError::offline("health", "down"),
            FailureReason::OpencodeOffline,
            FailureClass::Infrastructure,
            true,
        ),
        (
            OpenCodeError::protocol("health", "bad json"),
            FailureReason::OpencodeOffline,
            FailureClass::Infrastructure,
            true,
        ),
        (
            OpenCodeError::version_mismatch(vec!["0.15".to_owned()], "9.9.9"),
            FailureReason::OpencodeOffline,
            FailureClass::Infrastructure,
            true,
        ),
        (
            OpenCodeError::timeout("wait", Duration::from_secs(1)),
            FailureReason::Timeout,
            FailureClass::Infrastructure,
            true,
        ),
        (
            OpenCodeError::agent_failed(Some("code".to_owned()), "failed"),
            FailureReason::OpencodeFailed,
            FailureClass::TaskAttributable,
            false,
        ),
    ];
    for (error, reason, class, infrastructure) in cases {
        assert_eq!(error.failure_reason(), reason);
        assert_eq!(error.failure_class(), class);
        assert_eq!(error.is_infrastructure(), infrastructure);
        assert_eq!(error.is_task_attributable(), !infrastructure);
        assert_eq!(
            error.is_infrastructure(),
            atrium_core::RunFailureClassifier::is_infrastructure(reason, None)
        );
    }
}

#[tokio::test]
async fn config_rejects_process_without_runner_and_redacts_secret_env() {
    let secret = "TEST_ProcessSecretValue_321";
    let mut config = OpenCodeConfig::new("http://127.0.0.1:4096")
        .with_known_secret(secret)
        .with_process_secret_env("OPENAI_API_KEY", secret)
        .with_process(OpenCodeProcessConfig::default());
    let rendered = format!("{config:?}");
    assert!(!rendered.contains(secret));
    assert!(rendered.contains("[REDACTED]"));
    let client = OpenCodeClient::new(config.clone()).expect("client");
    let dir = TempDir::new("process");
    let error = client
        .start_runtime(RuntimeScope {
            working_directory: Some(dir.path().to_path_buf()),
            run_root: Some(dir.path().to_path_buf()),
        })
        .await
        .expect_err("missing runner");
    assert!(matches!(error, OpenCodeError::Config { .. }));
    assert!(!format!("{error:?}").contains(secret));
    config.process = None;
    let client = OpenCodeClient::new(config).expect("client without process");
    assert_eq!(client.base_url(), "http://127.0.0.1:4096");
}

#[tokio::test]
async fn abort_tolerates_missing_or_already_idle_sessions() {
    for (status, expected_ok) in [(404_u16, true), (409, true), (500, false)] {
        let mut server_config = FakeServerConfig::default();
        server_config.abort_status = status;
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start server");
        let client = client_for(server.base_url());
        let result = client
            .abort_session("ses_fake_1", &CancelToken::new())
            .await;
        assert_eq!(result.is_ok(), expected_ok, "abort status {status}");
        if let Err(error) = result {
            assert!(matches!(
                error,
                OpenCodeError::HttpStatus { status: 500, .. }
            ));
            assert!(error.is_infrastructure());
        }
        assert_eq!(server.abort_count(), 1);
    }
}

#[tokio::test]
async fn process_launch_through_runner_isolates_dirs_and_maps_spawn_failure() {
    let secret = "TEST_ProcessSecret_999";
    let dir = TempDir::new("process-launch");
    let run_root = dir.path().join("run");
    fs::create_dir_all(&run_root).expect("run root");
    let tool_dir = if cfg!(windows) {
        std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
            .join("System32")
    } else {
        PathBuf::from("/bin")
    };
    let policy = ExecPolicy::builder()
        .allowed_root(dir.path())
        .run_root(&run_root)
        .path_dir(&tool_dir)
        .build()
        .expect("policy");
    let runner = CommandRunner::with_direct_sandbox(policy);
    let process = OpenCodeProcessConfig {
        program: "definitely-not-an-opencode-binary".to_owned(),
        args: Vec::new(),
        hostname: "127.0.0.1".to_owned(),
        port: 1,
        process_timeout: Duration::from_secs(2),
        startup_timeout: Duration::from_secs(2),
        startup_poll_interval: Duration::from_millis(10),
    };
    let config = OpenCodeConfig::new("http://127.0.0.1:1")
        .with_known_secret(secret)
        .with_process_secret_env("OPENAI_API_KEY", secret)
        .with_process(process);
    assert!(!format!("{config:?}").contains(secret));
    let client = OpenCodeClient::with_runner(config, runner).expect("client");
    let error = client
        .start_runtime(RuntimeScope {
            working_directory: Some(dir.path().to_path_buf()),
            run_root: Some(run_root.clone()),
        })
        .await
        .expect_err("spawn failure");
    assert!(matches!(error, OpenCodeError::Offline { .. }));
    assert!(error.is_infrastructure());
    assert!(!format!("{error} {error:?}").contains(secret));
    assert!(run_root.join("opencode").join("config").is_dir());
    assert!(run_root.join("opencode").join("data").is_dir());
    assert!(run_root.join("opencode").join("cache").is_dir());
    client.stop_runtime().await.expect("stop");
}
