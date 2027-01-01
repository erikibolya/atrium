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
    FakeServerScenario, FakeUsageEvent, FakeUsageEventFormat, OpenCodeClient, OpenCodeConfig,
    OpenCodeError, OpenCodeEvent, OpenCodeEventKind, OpenCodeProcessConfig, OpenCodeRuntime,
    PromptRunRequest, ReportedModelShape, RuntimeScope, SessionOutcome, StreamOptions,
    run_agent_prompt,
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
async fn long_reviewer_json_survives_transcript_redaction_and_http_limits() {
    let secret = "TEST_ReviewerSecret_789";
    let feedback = "Ž".repeat(5_000);
    let server = FakeOpenCodeServer::start(FakeServerConfig {
        summary: serde_json::json!({
            "verdict": "reject",
            "feedback": format!("{feedback} {secret} tail"),
            "findings": [{"file":"src/lib.rs", "severity":"blocker", "message":"Fix the retry."}]
        })
        .to_string(),
        ..FakeServerConfig::default()
    })
    .await
    .expect("start fake server");
    let config = OpenCodeConfig::new(server.base_url()).with_known_secret(secret);
    let client = OpenCodeClient::new(config.clone()).expect("client");
    let transcript = client
        .fetch_transcript("ses_fake_1", &CancelToken::new())
        .await
        .expect("review transcript");
    assert!(!transcript.summary.contains(secret));
    let verdict: Value = serde_json::from_str(&transcript.summary).expect("complete verdict JSON");
    assert_eq!(verdict["verdict"], "reject");
    let expected = format!("{feedback} {REDACTED} tail");
    assert_eq!(verdict["feedback"].as_str(), Some(expected.as_str()));
    assert_eq!(verdict["findings"][0]["message"], "Fix the retry.");

    let mut limited = config;
    limited.max_response_bytes = 8_192;
    let error = OpenCodeClient::new(limited)
        .expect("limited client")
        .fetch_transcript("ses_fake_1", &CancelToken::new())
        .await
        .expect_err("HTTP limit still applies");
    assert!(error.to_string().contains("8192 byte cap"));
}

#[tokio::test]
async fn structured_transcript_preserves_large_reports_and_fenced_plans_only_on_success() {
    let findings = vec![serde_json::json!({"message": "x".repeat(2_000)}); 40];
    let report = serde_json::json!({"summary": "audit", "findings": findings}).to_string();
    let plan = format!("```json\n{{\"evidence\":\"{}\"}}\n```", "p".repeat(8_000));
    for (answer, cap) in [(&report, 64 * 1024), (&plan, 4096)] {
        let server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: answer.clone(),
            ..FakeServerConfig::default()
        })
        .await
        .expect("start fake server");
        let mut config = OpenCodeConfig::new(server.base_url());
        config.max_diagnostic_bytes = cap;
        let transcript = OpenCodeClient::new(config)
            .expect("client")
            .fetch_transcript("ses_fake_1", &CancelToken::new())
            .await
            .expect("structured transcript");
        assert_eq!(&transcript.summary, answer, "structured answer changed");
    }

    for scenario in [FakeServerScenario::Success, FakeServerScenario::AgentError] {
        let server = FakeOpenCodeServer::start(FakeServerConfig {
            summary: if matches!(scenario, FakeServerScenario::Success) {
                "plain text ".repeat(500)
            } else {
                report.clone()
            },
            scenario,
            error_message: "failure ".repeat(500),
            ..FakeServerConfig::default()
        })
        .await
        .expect("start fake server");
        let mut config = OpenCodeConfig::new(server.base_url());
        config.max_diagnostic_bytes = 128;
        let transcript = OpenCodeClient::new(config)
            .expect("client")
            .fetch_transcript("ses_fake_1", &CancelToken::new())
            .await
            .expect("diagnostic transcript");
        assert!(transcript.summary.len() <= 128);
        if scenario == FakeServerScenario::AgentError {
            assert_eq!(transcript.outcome, Some(SessionOutcome::Failed));
            assert!(transcript.error.expect("provider error").message.len() <= 128);
        }
    }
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
    assert_eq!(server.abort_count(), 0, "agent error is already terminal");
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
    assert!(server.wait_for_prompt(Duration::from_secs(2)).await);
    cancel.cancel();
    let error = task.await.expect("task join").expect_err("cancelled");
    assert!(matches!(error, OpenCodeError::Cancelled { .. }));
    assert!(error.is_cancelled());
    assert!(error.is_infrastructure());
    assert_eq!(error.failure_reason(), FailureReason::Infrastructure);
    assert!(server.wait_for_abort(Duration::from_secs(1)).await);
    assert_eq!(server.abort_count(), 1);
}

#[tokio::test]
async fn sse_disconnect_exhausts_retries_and_interrupts_once_without_losing_usage() {
    let dir = TempDir::new("disconnect");
    let sentinel = "TEST_SSE_REPLAY_SENTINEL";
    let server = FakeOpenCodeServer::start(FakeServerConfig {
        summary: format!("progress {sentinel}"),
        usage_events: vec![FakeUsageEvent::step("same-step", 31, 7, 42)],
        hold_after_usage: true,
        slow_hold: Duration::ZERO, // EOF before session.idle on every connection
        abort_status: 500,         // cleanup failure must not mask the original error
        ..FakeServerConfig::default()
    })
    .await
    .expect("disconnect server");
    let mut config = OpenCodeConfig::new(server.base_url())
        .with_known_secret(sentinel)
        .with_max_events(3);
    config.stream_max_reconnects = 2;
    config.stream_reconnect_delay = Duration::from_millis(1);
    let client = OpenCodeClient::new(config).expect("client");
    let mut events = Vec::new();
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Replay one step"),
            CancelToken::new(),
            &mut |event| events.push(event.clone()),
        )
        .await
        .expect_err("missing terminal event");
    assert!(matches!(error, OpenCodeError::Offline { .. }));
    assert_eq!(error.failure_reason(), FailureReason::OpencodeOffline);
    assert!(error.is_infrastructure() && error.retryable());
    assert_eq!(events.len(), 3);
    let rendered = format!("{events:?} {error:?}");
    assert!(rendered.contains(REDACTED));
    assert!(!rendered.contains(sentinel));
    let usage = client.take_stream_usage("ses_fake_1").expect("saved usage");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (Some(31), Some(7), Some(42))
    );
    let requests = server.requests();
    let count = |suffix: &str| requests.iter().filter(|r| r.path.ends_with(suffix)).count();
    assert_eq!(count("/prompt"), 1);
    assert_eq!(requests.iter().filter(|r| r.path == "/event").count(), 3);
    assert_eq!(count("/ses_fake_1/interrupt"), 1);
}

#[tokio::test]
async fn cancellation_interrupts_reconnect_backoff_without_resending_prompt() {
    let dir = TempDir::new("cancel-backoff");
    let server = FakeOpenCodeServer::start(FakeServerConfig {
        usage_events: vec![FakeUsageEvent::step("before-eof", 31, 7, 42)],
        hold_after_usage: true,
        slow_hold: Duration::ZERO,
        ..FakeServerConfig::default()
    })
    .await
    .expect("disconnect server");
    let mut config = OpenCodeConfig::new(server.base_url());
    config.stream_reconnect_delay = Duration::from_secs(30);
    let client = OpenCodeClient::new(config).expect("client");
    let cancel = CancelToken::new();
    let request = request_for(dir.path(), "Cancel after EOF");
    let observed = tokio::sync::Notify::new();
    let mut callback = |event: &OpenCodeEvent| {
        if event.cost_micros == Some(42) {
            observed.notify_one();
        }
    };
    let run = client.run_prompt(&request, cancel.clone(), &mut callback);
    tokio::pin!(run);
    tokio::select! {
        result = &mut run => panic!("unexpected early result: {result:?}"),
        () = observed.notified() => {}
        () = tokio::time::sleep(Duration::from_secs(2)) => panic!("missing usage"),
    }
    // Drive the client past the final usage frame and EOF into its long retry delay.
    assert!(
        tokio::time::timeout(Duration::from_millis(100), &mut run)
            .await
            .is_err()
    );
    cancel.cancel();
    let error = tokio::time::timeout(Duration::from_secs(2), run)
        .await
        .expect("cancellation must interrupt backoff")
        .expect_err("cancelled");
    assert!(error.is_cancelled() && error.is_infrastructure());
    assert_eq!(server.abort_count(), 1);
    let requests = server.requests();
    assert_eq!(requests.iter().filter(|r| r.path == "/event").count(), 1);
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.path.ends_with("/prompt"))
            .count(),
        1
    );
    let usage = client.take_stream_usage("ses_fake_1").expect("saved usage");
    assert_eq!(usage.cost_micros, Some(42));
}

#[tokio::test]
async fn cancellation_at_terminal_callback_interrupts_once_before_transcript() {
    let dir = TempDir::new("terminal-cancel");
    let server = FakeOpenCodeServer::start(FakeServerConfig::default())
        .await
        .expect("terminal server");
    let client = client_for(server.base_url());
    let cancel = CancelToken::new();
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Cancel at idle"),
            cancel.clone(),
            &mut |event| {
                if event.event_type == "session.idle" {
                    cancel.cancel();
                }
            },
        )
        .await
        .expect_err("cancellation must win at stream completion");
    assert!(error.is_cancelled() && error.is_infrastructure());
    assert_eq!(server.abort_count(), 1);
    assert!(
        !server
            .requests()
            .iter()
            .any(|r| r.path.contains("/message"))
    );
}

#[tokio::test]
async fn runtime_model_identity_is_normalized_for_nested_flat_and_string_shapes() {
    for (shape, provider, id, variant, expected) in [
        (
            ReportedModelShape::NestedObject,
            " ACME ",
            " Impl-Model ",
            None,
            "ACME/Impl-Model",
        ),
        (
            ReportedModelShape::FlatFields,
            " acme ",
            " impl-model ",
            None,
            "acme/impl-model",
        ),
        (
            ReportedModelShape::FlatString,
            "acme",
            "impl-model",
            Some("high"),
            "acme/impl-model#high",
        ),
    ] {
        let mut config = FakeServerConfig::default();
        config.reported_model_shape = shape;
        config.reported_model_provider = provider.to_owned();
        config.reported_model_id = id.to_owned();
        config.reported_model_variant = variant.map(str::to_owned);
        let server = FakeOpenCodeServer::start(config)
            .await
            .expect("start fake server");
        let client = client_for(server.base_url());
        let stats = client
            .get_stats("ses_fake_1", &CancelToken::new())
            .await
            .expect("stats");
        assert_eq!(stats.model.as_deref(), Some(expected), "shape={shape:?}");
    }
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

    // A full prompt run must fail closed when the runtime omits the actual model identity.
    let mut missing_model_config = FakeServerConfig::default();
    missing_model_config.stats_missing_fields = true;
    let server = FakeOpenCodeServer::start(missing_model_config)
        .await
        .expect("start missing model server");
    let client = client_for(server.base_url());
    let dir = TempDir::new("missing-model");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Missing model identity"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect_err("missing model identity must fail closed");
    assert!(matches!(error, OpenCodeError::ModelIdentityMissing { .. }));
    assert_eq!(error.code(), "model_identity_missing");
    assert_eq!(error.failure_reason(), FailureReason::ConfigurationFailed);
    assert_eq!(error.failure_class(), FailureClass::Configuration);
    assert!(error.message().contains("failed closed"));
    assert!(error.message().contains("no fallback provider/model"));
}

#[tokio::test]
async fn missing_session_cost_stays_unknown_and_explicit_zero_stays_known() {
    let mut missing_config = FakeServerConfig::default();
    missing_config.stats_missing_cost = true;
    let missing_server = FakeOpenCodeServer::start(missing_config)
        .await
        .expect("start missing-cost server");
    let missing_client = client_for(missing_server.base_url());
    let missing = missing_client
        .get_stats("ses_fake_1", &CancelToken::new())
        .await
        .expect("stats without cost");
    assert_eq!(missing.usage.input_tokens, Some(120));
    assert_eq!(missing.usage.output_tokens, Some(45));
    assert_eq!(
        missing.usage.cost_micros, None,
        "missing cost must remain unknown, never fabricated zero"
    );
    assert_eq!(missing.usage.to_contract_usage(), (120, 45, 0));

    let mut zero_config = FakeServerConfig::default();
    zero_config.cost_micros = 0.0;
    let zero_server = FakeOpenCodeServer::start(zero_config)
        .await
        .expect("start zero-cost server");
    let zero_client = client_for(zero_server.base_url());
    let zero = zero_client
        .get_stats("ses_fake_1", &CancelToken::new())
        .await
        .expect("stats with explicit zero cost");
    assert_eq!(zero.usage.input_tokens, Some(120));
    assert_eq!(zero.usage.output_tokens, Some(45));
    assert_eq!(
        zero.usage.cost_micros,
        Some(0),
        "explicit zero cost must stay a known zero"
    );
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
    let cases: [(OpenCodeError, FailureReason, FailureClass, bool); 12] = [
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
        (
            OpenCodeError::agent_failed(
                Some("ProviderError".to_owned()),
                "authentication failed; connect again; provider.auth",
            ),
            FailureReason::OpencodeFailed,
            FailureClass::TaskAttributable,
            false,
        ),
        (
            OpenCodeError::agent_failed(
                Some("provider.auth".to_owned()),
                "This ChatGPT sign-in has expired or was revoked. Connect again.",
            ),
            FailureReason::ConfigurationFailed,
            FailureClass::Configuration,
            false,
        ),
        (
            OpenCodeError::agent_failed(
                Some("provider.auth".to_owned()),
                "upstream request failed",
            ),
            FailureReason::ConfigurationFailed,
            FailureClass::Configuration,
            false,
        ),
        (
            OpenCodeError::agent_failed(
                Some("ProviderError".to_owned()),
                "This ChatGPT sign-in has expired or was revoked. Connect again.",
            ),
            FailureReason::OpencodeFailed,
            FailureClass::TaskAttributable,
            false,
        ),
        (
            OpenCodeError::agent_failed(
                Some("provider.config".to_owned()),
                "Provider configuration is invalid.",
            ),
            FailureReason::ConfigurationFailed,
            FailureClass::Configuration,
            false,
        ),
        (
            OpenCodeError::agent_failed(
                Some("provider.config".to_owned()),
                "upstream request failed",
            ),
            FailureReason::ConfigurationFailed,
            FailureClass::Configuration,
            false,
        ),
    ];
    for (error, reason, class, infrastructure) in cases {
        assert_eq!(error.failure_reason(), reason);
        assert_eq!(error.failure_class(), class);
        assert_eq!(error.is_infrastructure(), infrastructure);
        assert_eq!(
            error.is_task_attributable(),
            class.counts_toward_failure_streak()
        );
        assert_eq!(
            error.is_infrastructure(),
            atrium_core::RunFailureClassifier::is_infrastructure(reason, None)
        );
    }

    let provider_auth = OpenCodeError::agent_failed(
        Some("provider.auth".to_owned()),
        "This ChatGPT sign-in has expired or was revoked. Connect again.",
    );
    assert_eq!(provider_auth.code(), "opencode_config_invalid");
    assert!(provider_auth.is_provider_auth_failure());
    assert!(provider_auth.is_agent_configuration_failure());
    assert!(!provider_auth.is_task_attributable());
    assert!(!provider_auth.retryable());

    // Code-only provider.auth (no expired-sign-in text) still classifies as configuration.
    let code_only = OpenCodeError::agent_failed(Some("provider.auth".to_owned()), "failed");
    assert_eq!(code_only.code(), "opencode_config_invalid");
    assert!(code_only.is_provider_auth_failure());
    assert_eq!(
        code_only.failure_reason(),
        FailureReason::ConfigurationFailed
    );

    // An explicit non-provider code wins over freeform sign-in text.
    let generic = OpenCodeError::agent_failed(
        Some("ProviderError".to_owned()),
        "This ChatGPT sign-in has expired or was revoked. Connect again.",
    );
    assert_eq!(generic.code(), "opencode_failed");
    assert!(!generic.is_provider_auth_failure());
    assert_eq!(generic.failure_reason(), FailureReason::OpencodeFailed);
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
    assert!(!format!("{error} {error:?}").contains(secret));
    assert!(
        matches!(error, OpenCodeError::Offline { .. }),
        "startup should report the spawn failure: {error}"
    );
    assert!(error.is_infrastructure());
    assert!(run_root.join("opencode").join("config").is_dir());
    assert!(run_root.join("opencode").join("data").is_dir());
    assert!(run_root.join("opencode").join("cache").is_dir());
    client.stop_runtime().await.expect("stop");
}

#[tokio::test]
async fn managed_startup_observes_process_exit_and_deadline_during_stalled_health() {
    use tokio::io::AsyncReadExt as _;

    const CONTROL: &str = "TEST_MANAGED_STARTUP_CONTROL_PORT";
    if let Ok(port) = std::env::var(CONTROL) {
        // The real command runner launches this exact test as the managed child.
        // Its lifetime is controlled independently of the unresponsive HTTP listener.
        let mut channel =
            tokio::net::TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap()))
                .await
                .expect("child control connection");
        let _ = channel.read_u8().await;
        return;
    }

    for action in ["exit", "deadline", "replace"] {
        let dir = TempDir::new("managed-stalled-health");
        let run_root = dir.path().join("run");
        fs::create_dir_all(&run_root).unwrap();
        let binary = std::env::current_exe().unwrap();
        let policy = ExecPolicy::builder()
            .allowed_root(dir.path())
            .run_root(&run_root)
            .path_dir(binary.parent().unwrap())
            .build()
            .unwrap();
        let health = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let control = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let process = OpenCodeProcessConfig {
            program: binary.file_name().unwrap().to_str().unwrap().to_owned(),
            args: vec![
                "--exact".into(),
                "managed_startup_observes_process_exit_and_deadline_during_stalled_health".into(),
            ],
            port: health.local_addr().unwrap().port(),
            startup_timeout: Duration::from_secs(2),
            process_timeout: Duration::from_secs(15),
            ..OpenCodeProcessConfig::default()
        };
        let config = OpenCodeConfig::new(format!("http://{}", health.local_addr().unwrap()))
            .with_accepted_versions(["2.5.1"])
            .with_health_timeout(Duration::from_secs(10))
            .with_process_secret_env(CONTROL, control.local_addr().unwrap().port().to_string())
            .with_process(process);
        let client =
            OpenCodeClient::with_runner(config, CommandRunner::with_direct_sandbox(policy))
                .unwrap();
        let scope = RuntimeScope {
            working_directory: Some(dir.path().to_path_buf()),
            run_root: Some(run_root),
        };
        let mut start = Box::pin(client.start_runtime(scope.clone()));
        let (mut child, _pending_health) = tokio::select! {
            result = &mut start => panic!("startup ended before both listeners were reached: {result:?}"),
            sockets = async {
                let (health_socket, _) = health.accept().await.unwrap();
                let (control_socket, _) = control.accept().await.unwrap();
                (control_socket, health_socket)
            } => sockets,
        };
        if action == "replace" {
            let respond = async {
                let (mut probe, _) = health.accept().await.unwrap();
                let (channel, _) = control.accept().await.unwrap();
                let mut header = [0; 1024];
                assert!(probe.read(&mut header).await.unwrap() > 0);
                let body = r#"{"version":"2.5.1"}"#;
                probe.write_all(format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                ).as_bytes()).await.unwrap();
                channel
            };
            let (new_start, mut new_child) = tokio::time::timeout(Duration::from_secs(6), async {
                tokio::join!(client.start_runtime(scope), respond)
            })
            .await
            .expect("replacement takes ownership promptly");
            new_start.expect("replacement is healthy");
            tokio::time::timeout(Duration::from_secs(1), &mut start)
                .await
                .expect("replaced startup must observe the old exit")
                .expect_err("superseded");
            assert!(
                matches!(new_child.try_read(&mut [0]), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
            );
            client.stop_runtime().await.unwrap();
            assert!(
                tokio::time::timeout(Duration::from_secs(2), new_child.read_u8())
                    .await
                    .unwrap()
                    .is_err()
            );
            continue;
        }
        if action == "exit" {
            child.write_u8(1).await.unwrap();
        }
        let outcome = tokio::time::timeout(Duration::from_secs(4), &mut start).await;
        assert!(client.stop_and_confirm().await, "reaped {action} startup");
        assert!(!client.stop_and_confirm().await, "stale exit confirmation");
        let error = outcome
            .expect("an in-flight health read must not outlive startup")
            .expect_err("the unresponsive server cannot be ready");
        if action == "exit" {
            assert!(matches!(error, OpenCodeError::Offline { .. }), "{error}");
        } else {
            assert!(
                matches!(&error, OpenCodeError::Timeout { stage, timeout_ms: 2_000 } if stage == "startup"),
                "{error}"
            );
        }
        assert!(error.is_infrastructure());
    }
}

#[tokio::test]
async fn run_prompt_retains_streamed_usage_when_final_stats_are_missing_or_fail() {
    let dir = TempDir::new("streamed-usage");
    let mut on_event = |_: &OpenCodeEvent| {};

    let missing = FakeRuntime::new(
        FakeScript::success("done")
            .with_partial_usage(None, None, None)
            .with_usage_event(50, 25, 2500),
    );
    let result = run_agent_prompt(
        &missing,
        &request_for(dir.path(), "Missing stats"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect("missing stats fallback");
    assert_eq!(result.stats.usage.input_tokens, Some(50));
    assert_eq!(result.stats.usage.output_tokens, Some(25));
    assert_eq!(result.stats.usage.cost_micros, Some(2500));

    let failed = FakeRuntime::new(
        FakeScript::success("done")
            .with_stats_error(OpenCodeError::protocol(
                "fake stats",
                "stats endpoint failed",
            ))
            .with_usage_event(50, 25, 2500),
    );
    let result = run_agent_prompt(
        &failed,
        &request_for(dir.path(), "Failed stats"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect("failed stats fallback");
    assert_eq!(result.stats.usage.input_tokens, Some(50));
    assert_eq!(result.stats.usage.output_tokens, Some(25));
    assert_eq!(result.stats.usage.cost_micros, Some(2500));
}

#[tokio::test]
async fn run_prompt_sums_distinct_streamed_steps_once_across_both_event_paths() {
    let dir = TempDir::new("streamed-steps");
    let mut on_event = |_: &OpenCodeEvent| {};
    let runtime = FakeRuntime::new(
        FakeScript::success("done")
            .with_partial_usage(None, None, None)
            .with_step_usage_event("step-1", 100, 20, 60)
            .with_step_usage_event("step-1", 100, 20, 60)
            .with_step_usage_event("step-2", 40, 10, 30)
            .with_step_usage_event("step-2", 40, 10, 30)
            .with_usage_event(140, 30, 90),
    );
    let result = run_agent_prompt(
        &runtime,
        &request_for(dir.path(), "Distinct steps"),
        CancelToken::new(),
        &mut on_event,
    )
    .await
    .expect("distinct step fallback");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(90)),
        "distinct steps sum once while repeated updates and the cumulative session snapshot do not double count"
    );
    assert!(result.stats.usage.cost_micros.is_some());
}

#[tokio::test]
async fn http_stream_uses_complete_cumulative_snapshot_over_incomplete_step_coverage() {
    let dir = TempDir::new("http-incomplete-steps");
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::step("agent-step-1", 100, 20, 60),
        // Complete cumulative snapshot covering the missing second step as well.
        FakeUsageEvent::session_snapshot(Some(140), Some(30), Some(90)),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start fake server");
    let client = client_for(server.base_url());
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Incomplete steps"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run prompt with incomplete step coverage");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(90)),
        "complete cumulative snapshot must supply usage missing from per-step events without double counting"
    );
    assert!(events.iter().any(|event| {
        event.kind == OpenCodeEventKind::Usage
            && event.message_id.as_deref() == Some("agent-step-1")
    }));
}

#[tokio::test]
async fn usage_after_max_events_survives_missing_or_failed_final_stats() {
    let dir = TempDir::new("usage-after-max-events");

    // Missing final stats fields: two step usage events arrive after the callback cap was hit.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::step("late-step-1", 100, 20, 60),
        FakeUsageEvent::step("late-step-2", 40, 10, 30),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start missing-stats server");
    let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_max_events(1))
        .expect("capped client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Late usage missing stats"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run prompt with usage after max_events");
    assert_eq!(result.events_emitted, 1);
    assert!(result.events_truncated);
    assert_eq!(
        events.len(),
        1,
        "callback must remain bounded by max_events while usage is still captured"
    );
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(90)),
        "usage arriving after max_events must be retained once when final stats fields are missing"
    );

    // Failed final stats call: step event plus a complete cumulative snapshot arrive after cap.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_error_status = Some(500);
    server_config.usage_events = vec![
        FakeUsageEvent::partial_step("late-step-1", Some(100), Some(20), Some(60)),
        FakeUsageEvent::session_snapshot(Some(140), Some(30), Some(90)),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start failed-stats server");
    let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_max_events(1))
        .expect("capped client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Late usage failed stats"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run prompt with failed final stats");
    assert_eq!(result.events_emitted, 1);
    assert!(result.events_truncated);
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(90)),
        "usage arriving after max_events must be retained once when final stats call fails"
    );
}

#[tokio::test]
async fn transcript_uses_latest_complete_turn_even_when_first_page_contains_approval() {
    let approve = r#"{"verdict":"approve"}"#;
    let reject = r#"{"verdict":"reject","feedback":"Failed verification."}"#;
    let assistant = |text: &str| {
        serde_json::json!({
            "type":"assistant", "content":[{"type":"text","text":text}]
        })
    };
    let idle = serde_json::json!({"type":"idle","outcome":"succeeded"});
    let mut messages = vec![
        assistant(approve),
        idle.clone(),
        serde_json::json!({"type":"user"}),
    ];
    messages.resize(120, serde_json::json!({"type":"system"}));
    messages.extend([assistant(reject), idle.clone()]);
    let transcript = get_message_page(messages).await.expect("latest turn");
    assert_eq!(transcript.summary, reject);
    assert_eq!(transcript.outcome, Some(SessionOutcome::Succeeded));
    assert_eq!(transcript.message_count, 100);
    for messages in [
        vec![assistant(approve), idle.clone(), assistant(reject)],
        vec![
            assistant(approve),
            idle.clone(),
            serde_json::json!({"type":"user"}),
            idle.clone(),
        ],
        vec![assistant(approve), assistant(""), idle.clone()],
        vec![assistant(approve), serde_json::json!({"type":"idle"})],
        vec![
            assistant(approve),
            serde_json::json!({"type":"assistant","finish":"length","text":approve}),
            idle,
        ],
    ] {
        if let Ok(incomplete) = get_message_page(messages).await {
            assert_ne!(
                incomplete.summary, approve,
                "must never recycle an older answer"
            );
        }
    }
}

async fn get_message_page(
    mut messages: Vec<Value>,
) -> Result<atrium_worker::opencode::TranscriptSummary, OpenCodeError> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut reader = BufReader::new(socket);
        let mut request = String::new();
        reader.read_line(&mut request).await.unwrap();
        while let Ok(Some(line)) = (&mut reader).lines().next_line().await {
            if line.is_empty() {
                break;
            }
        }
        if request.contains("order=desc") {
            messages.reverse();
        }
        messages.truncate(100);
        let body = serde_json::json!({"data":messages,"cursor":{"next":"older"}}).to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len(),
        );
        reader
            .get_mut()
            .write_all(response.as_bytes())
            .await
            .unwrap();
    });
    let client = OpenCodeClient::new(OpenCodeConfig::new(base)).unwrap();
    let response = client
        .fetch_transcript("ses_review", &CancelToken::new())
        .await;
    server.await.unwrap();
    response
}

#[tokio::test]
async fn dropping_a_stalled_stream_keeps_usage_past_the_callback_cap() {
    let config = FakeServerConfig {
        stats_error_status: Some(500),
        hold_after_usage: true,
        slow_hold: Duration::from_secs(30),
        usage_events: vec![
            FakeUsageEvent::step("a", 100, 20, 60),
            FakeUsageEvent::step("b", 40, 10, 30),
        ],
        ..FakeServerConfig::default()
    };
    let server = FakeOpenCodeServer::start(config).await.unwrap();
    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_max_events(1)
            .with_stream_idle_timeout(Duration::from_secs(20)),
    )
    .unwrap();
    let cancel = CancelToken::new();
    let mut callbacks = 0;
    let options = StreamOptions::default();
    let mut callback = |_: &OpenCodeEvent| callbacks += 1;
    let stream = client.stream_until_complete("ses_fake_1", &options, &cancel, &mut callback);
    assert!(
        tokio::time::timeout(Duration::from_secs(2), stream)
            .await
            .is_err()
    );
    assert!(server.wait_for_usage_events(Duration::from_secs(1)).await);
    assert_eq!(callbacks, 1);
    let usage = client
        .take_stream_usage("ses_fake_1")
        .expect("observed usage before drop");
    assert_eq!(usage.to_contract_usage(), (140, 30, 90));
    assert!(client.take_stream_usage("ses_fake_1").is_none());
}

#[tokio::test]
async fn usage_after_max_events_survives_timeout_and_cancel_without_final_stats() {
    let dir = TempDir::new("usage-after-max-events-timeout-cancel");

    // Timeout after the callback cap with final stats failing.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_error_status = Some(500);
    server_config.hold_after_usage = true;
    server_config.slow_hold = Duration::from_secs(5);
    server_config.usage_events = vec![
        FakeUsageEvent::step("late-step-1", 100, 20, 60),
        FakeUsageEvent::step("late-step-2", 40, 10, 30),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start timeout server");
    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_max_events(1)
            .with_prompt_timeout(Duration::from_millis(1_000))
            .with_stream_idle_timeout(Duration::from_millis(250)),
    )
    .expect("timeout client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Timeout after capped usage"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect_err("stream must time out while idle after usage");
    assert!(matches!(error, OpenCodeError::Timeout { .. }), "{error:?}");
    assert_eq!(events.len(), 1, "callback must stay bounded by max_events");
    let usage = OpenCodeRuntime::take_stream_usage(&client, "ses_fake_1")
        .expect("usage observed after max_events must survive timeout");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (Some(140), Some(30), Some(90)),
        "timeout must retain complete post-cap streamed usage without final stats"
    );
    assert!(
        server.wait_for_abort(Duration::from_secs(1)).await,
        "timeout must still abort the session"
    );

    // Cancellation after the callback cap with final stats missing fields.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.hold_after_usage = true;
    server_config.slow_hold = Duration::from_secs(5);
    server_config.usage_events = vec![
        FakeUsageEvent::step("late-step-1", 100, 20, 60),
        FakeUsageEvent::step("late-step-2", 40, 10, 30),
    ];
    let server = Arc::new(
        FakeOpenCodeServer::start(server_config)
            .await
            .expect("start cancel server"),
    );
    let client = Arc::new(
        OpenCodeClient::new(
            OpenCodeConfig::new(server.base_url())
                .with_max_events(1)
                .with_stream_idle_timeout(Duration::from_secs(5)),
        )
        .expect("cancel client"),
    );
    let cancel = CancelToken::new();
    let run_cancel = cancel.clone();
    let request = request_for(dir.path(), "Cancel after capped usage");
    let task_client = Arc::clone(&client);
    let task = tokio::spawn(async move {
        let mut events = Vec::new();
        let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
        let result = task_client
            .run_prompt(&request, run_cancel, &mut on_event)
            .await;
        (result, events)
    });
    assert!(
        server.wait_for_usage_events(Duration::from_secs(2)).await,
        "fake SSE server must send post-cap usage events"
    );
    // Let the loopback SSE chunks be consumed before cancellation interrupts the read.
    tokio::time::sleep(Duration::from_millis(200)).await;
    cancel.cancel();
    let (error, events) = task.await.expect("cancel task join");
    let error = error.expect_err("cancelled stream");
    assert!(
        matches!(error, OpenCodeError::Cancelled { .. }),
        "{error:?}"
    );
    assert_eq!(events.len(), 1, "callback must stay bounded by max_events");
    let usage = OpenCodeRuntime::take_stream_usage(client.as_ref(), "ses_fake_1")
        .expect("usage observed after max_events must survive cancellation");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (Some(140), Some(30), Some(90)),
        "cancellation must retain complete post-cap streamed usage without final stats"
    );
    assert!(server.wait_for_abort(Duration::from_secs(1)).await);
}

#[tokio::test]
async fn http_stream_merges_complementary_token_and_cost_usage() {
    let dir = TempDir::new("http-complementary-usage");

    // Step event reports tokens only; cumulative snapshot reports cost only.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::partial_step("step-1", Some(100), Some(20), None),
        FakeUsageEvent::session_snapshot(None, None, Some(90)),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start tokens-then-cost server");
    let client = client_for(server.base_url());
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Complementary tokens then cost"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run complementary tokens then cost");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(100), Some(20), Some(90)),
        "cost-only snapshot must combine with token-only step event"
    );

    // Reverse: step event reports cost only; cumulative snapshot reports tokens only.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::partial_step("step-1", None, None, Some(60)),
        FakeUsageEvent::session_snapshot(Some(140), Some(30), None),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start cost-then-tokens server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Complementary cost then tokens"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run complementary cost then tokens");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(60)),
        "token-only snapshot must combine with cost-only step event"
    );

    // Final stats supply tokens while the streamed event supplies the missing cost.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_cost = true;
    server_config.input_tokens = 120;
    server_config.output_tokens = 45;
    server_config.usage_events = vec![FakeUsageEvent::session_snapshot(
        None,
        None,
        Some(12_500_000),
    )];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start stats-plus-stream server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Complementary stats and stream"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run complementary stats and stream");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(120), Some(45), Some(12_500_000)),
        "missing final-stats cost must be filled from streamed usage while reported tokens stay authoritative"
    );
}

#[tokio::test]
async fn http_stream_merges_step_finish_counters_split_across_part_and_properties() {
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("split-part-properties-stats-error", Some(500), false),
        ("split-part-properties-stats-missing", None, true),
    ] {
        let dir = TempDir::new(label);
        let mut server_config = FakeServerConfig::default();
        server_config.stats_error_status = stats_error_status;
        server_config.stats_missing_usage_fields = stats_missing_usage_fields;
        server_config.usage_events = vec![
            FakeUsageEvent::partial_step("agent-split-part", Some(140), Some(20), Some(30))
                .with_format(FakeUsageEventFormat::StepFinish)
                .with_split_part_and_properties(),
        ];
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start split part/properties server");
        let client = client_for(server.base_url());
        let result = client
            .run_prompt(
                &request_for(dir.path(), "Split part and properties"),
                CancelToken::new(),
                &mut |_| {},
            )
            .await
            .expect("run prompt with split part/properties counters");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "{label}: step-finish counters split across part and properties must all be retained"
        );
        assert!(
            result.stats.usage.tokens_complete() && result.stats.usage.cost_complete,
            "{label}: every split counter was reported, so completeness stays true"
        );
    }
}

#[tokio::test]
async fn http_stream_dedupes_repeated_root_event_ids_and_sums_distinct_events_without_message_or_part_id()
 {
    for (label, stats_error_status, stats_missing_usage_fields, include_unreported) in [
        ("root-event-stats-error-complete", Some(500), false, false),
        ("root-event-stats-missing-complete", None, true, false),
        ("root-event-stats-error-incomplete", Some(500), false, true),
        ("root-event-stats-missing-incomplete", None, true, true),
    ] {
        let dir = TempDir::new(label);
        let root_event = |event_id: &str,
                          format: FakeUsageEventFormat,
                          input: Option<u64>,
                          output: Option<u64>,
                          cost: Option<u64>| {
            let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
                .with_format(format)
                .with_event_id(event_id);
            event.message_id = None;
            event
        };
        let mut usage_events = vec![
            // Root ids repeated with no message/part identity must count once.
            root_event(
                "evt_root_shared",
                FakeUsageEventFormat::StepFinish,
                Some(70),
                Some(10),
                Some(15),
            ),
            root_event(
                "evt_root_shared",
                FakeUsageEventFormat::StepFinish,
                Some(70),
                Some(10),
                Some(15),
            ),
            // A distinct root id with identical counters is a separate billed step.
            root_event(
                "evt_root_distinct",
                FakeUsageEventFormat::SessionStepEnded,
                Some(70),
                Some(10),
                Some(15),
            ),
            root_event(
                "evt_root_distinct",
                FakeUsageEventFormat::SessionStepEnded,
                Some(70),
                Some(10),
                Some(15),
            ),
        ];
        if include_unreported {
            usage_events.push(root_event(
                "evt_root_unreported",
                FakeUsageEventFormat::SessionStepEnded,
                None,
                None,
                None,
            ));
        }
        let mut server_config = FakeServerConfig::default();
        server_config.stats_error_status = stats_error_status;
        server_config.stats_missing_usage_fields = stats_missing_usage_fields;
        server_config.usage_events = usage_events;
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start root event id server");
        let client = client_for(server.base_url());
        let mut events = Vec::new();
        let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
        let result = client
            .run_prompt(
                &request_for(dir.path(), "Root event id dedupe"),
                CancelToken::new(),
                &mut on_event,
            )
            .await
            .expect("run prompt with root event ids");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "{label}: repeated root event ids must count once and distinct ids must sum"
        );
        assert_eq!(
            result.stats.usage.tokens_complete() && result.stats.usage.cost_complete,
            !include_unreported,
            "{label}: a distinct unreported root event keeps every counter incomplete"
        );
        assert!(
            events.iter().any(|event| {
                event.kind == OpenCodeEventKind::Usage
                    && event.event_id.as_deref() == Some("evt_root_shared")
            }),
            "{label}: root event id must survive raw HTTP/SSE mapping"
        );
    }
}

#[tokio::test]
async fn http_stream_transport_ids_inherited_ids_and_nested_root_session_ids_with_unavailable_stats()
 {
    for (label, stats_error_status, stats_missing_usage_fields, include_inherited_unreported) in [
        (
            "transport-ids-stats-error-complete",
            Some(500),
            false,
            false,
        ),
        ("transport-ids-stats-missing-complete", None, true, false),
        (
            "transport-ids-stats-error-incomplete",
            Some(500),
            false,
            true,
        ),
        ("transport-ids-stats-missing-incomplete", None, true, true),
    ] {
        let dir = TempDir::new(label);
        let mut server_config = FakeServerConfig::default();
        server_config.stats_error_status = stats_error_status;
        server_config.stats_missing_usage_fields = stats_missing_usage_fields;

        let transport_event =
            |transport_id: &str, input: u64, output: u64, cost: u64| -> FakeUsageEvent {
                let mut event =
                    FakeUsageEvent::partial_step("ignored", Some(input), Some(output), Some(cost))
                        .with_format(FakeUsageEventFormat::StepFinish)
                        .with_transport_id(transport_id);
                event.message_id = None;
                event
            };
        let nested_part_event = |part_id: &str,
                                 message_id: &str,
                                 input: u64,
                                 output: u64,
                                 cost: u64|
         -> FakeUsageEvent {
            FakeUsageEvent::partial_step(message_id, Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_part_id(part_id)
                .with_nested_session_ids()
        };
        let nested_message_event = |message_id: &str,
                                    root_event_id: &str,
                                    input: u64,
                                    output: u64,
                                    cost: u64|
         -> FakeUsageEvent {
            FakeUsageEvent::partial_step(message_id, Some(input), Some(output), Some(cost))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_event_id(root_event_id)
                .with_nested_session_ids()
        };

        let mut events = vec![
            // Explicit SSE transport id replay: same id repeated counts once (40/5/10).
            transport_event("transport_shared", 40, 5, 10),
            transport_event("transport_shared", 40, 5, 10),
            // Distinct explicit transport ids with identical counters are distinct billed steps.
            transport_event("transport_distinct", 30, 5, 5),
            transport_event("transport_distinct", 30, 5, 5),
            // Root-session events with nested part identity: replay across different transport
            // ids still dedupes by part id (30/5/5 once instead of twice = 60/10/10).
            nested_part_event("prt_root_shared", "msg_root_shared", 30, 5, 5)
                .with_transport_id("transport_nested_part_a"),
            nested_part_event("prt_root_shared", "msg_root_shared", 30, 5, 5)
                .with_transport_id("transport_nested_part_b"),
            // Root-session events with nested message identity only: different root JSON event
            // ids still dedupe by the nested message id (40/5/10 once).
            nested_message_event("msg_root_only", "evt_nested_message_a", 40, 5, 10),
            nested_message_event("msg_root_only", "evt_nested_message_b", 40, 5, 10),
        ];
        if include_inherited_unreported {
            // After an explicit transport id, an event without its own `id:` inherits the last
            // SSE id at the transport layer. That inherited value is not an event identity: the
            // unreported completed step is distinct and keeps every counter incomplete.
            let mut inherited = FakeUsageEvent::partial_step("ignored", None, None, None)
                .with_format(FakeUsageEventFormat::StepFinish);
            inherited.message_id = None;
            events.push(inherited);
        }
        server_config.usage_events = events;

        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start transport-id root-session server");
        let client = client_for(server.base_url());
        let mut mapped_events = Vec::new();
        let mut on_event = |event: &OpenCodeEvent| mapped_events.push(event.clone());
        let result = client
            .run_prompt(
                &request_for(dir.path(), "Transport ids and nested root-session ids"),
                CancelToken::new(),
                &mut on_event,
            )
            .await
            .expect("run prompt with transport ids");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "{label}: transport-id dedupe, distinct ids, inherited-id separation and nested \
             root-session identities must settle exact totals"
        );
        assert_eq!(
            result.stats.usage.tokens_complete() && result.stats.usage.cost_complete,
            !include_inherited_unreported,
            "{label}: inherited unreported step must keep completeness false"
        );
        assert!(
            mapped_events.iter().any(|event| {
                event.kind == OpenCodeEventKind::Usage
                    && event.event_id.as_deref() == Some("transport_shared")
            }),
            "{label}: explicit SSE transport id must survive raw HTTP/SSE mapping"
        );
        assert!(
            mapped_events.iter().any(|event| {
                event.kind == OpenCodeEventKind::Usage
                    && event.part_id.as_deref() == Some("prt_root_shared")
                    && event.message_id.as_deref() == Some("msg_root_shared")
            }),
            "{label}: nested root-session part/message ids must survive mapping"
        );
        assert!(
            mapped_events.iter().any(|event| {
                event.kind == OpenCodeEventKind::Usage
                    && event.message_id.as_deref() == Some("msg_root_only")
            }),
            "{label}: nested root-session message id must survive mapping"
        );
    }
}

#[tokio::test]
async fn http_stream_nested_root_session_part_split_counters_dedupe_when_stats_unavailable() {
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("nested-root-split-stats-error", Some(500), false),
        ("nested-root-split-stats-missing", None, true),
    ] {
        let dir = TempDir::new(label);
        let mut server_config = FakeServerConfig::default();
        server_config.stats_error_status = stats_error_status;
        server_config.stats_missing_usage_fields = stats_missing_usage_fields;
        // The same nested root-session part id is replayed under different transport ids with
        // counters split between the nested part (input) and outer data (output and cost).
        server_config.usage_events = vec![
            FakeUsageEvent::partial_step("msg_root_split", Some(140), Some(20), Some(30))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_part_id("prt_root_split")
                .with_transport_id("transport_root_split_a")
                .with_nested_session_ids()
                .with_split_nested_session_part_and_data(),
            FakeUsageEvent::partial_step("msg_root_split", Some(140), Some(20), Some(30))
                .with_format(FakeUsageEventFormat::SessionStepEnded)
                .with_part_id("prt_root_split")
                .with_transport_id("transport_root_split_b")
                .with_nested_session_ids()
                .with_split_nested_session_part_and_data(),
        ];
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start nested root-session split server");
        let client = client_for(server.base_url());
        let result = client
            .run_prompt(
                &request_for(dir.path(), "Nested root-session split counters"),
                CancelToken::new(),
                &mut |_| {},
            )
            .await
            .expect("run prompt with nested root-session split counters");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "{label}: replayed nested root-session part with split nested/top-level counters must settle exactly once"
        );
        assert!(
            result.stats.usage.tokens_complete() && result.stats.usage.cost_complete,
            "{label}: every split counter was reported, so completeness stays true"
        );
    }
}

#[tokio::test]
async fn http_stats_split_nested_usage_and_top_level_settle_without_streamed_events() {
    let dir = TempDir::new("split-final-stats-nested-top-level");
    let mut server_config = FakeServerConfig::default();
    server_config.input_tokens = 140;
    server_config.output_tokens = 20;
    server_config.cost_micros = 30.0;
    server_config.stats_split_nested_and_top_level = true;
    // No streamed usage events: final stats are the only usage source, so nested/top-level
    // splitting must be parsed without relying on streamed fallback.
    server_config.usage_events = Vec::new();
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start split final-stats server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Split final stats nested/top-level"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run prompt with split final stats");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(20), Some(30)),
        "final stats split across nested usage.tokens (input) and top-level tokens/cost (output, cost) must retain every counter"
    );
    assert!(
        result.stats.usage.tokens_complete() && result.stats.usage.cost_complete,
        "all split final-stats counters were reported, so completeness stays true"
    );
    assert!(
        result.stats.usage.reasoning_tokens.is_none()
            && result.stats.usage.cache_read_tokens.is_none()
            && result.stats.usage.cache_write_tokens.is_none(),
        "split stats that omit reasoning/cache fields must keep them unknown instead of fabricating values"
    );
}

#[tokio::test]
async fn http_stream_merges_counters_split_across_properties_and_info_when_stats_unavailable() {
    for (label, stats_error_status, stats_missing_usage_fields) in [
        ("split-properties-info-stats-error", Some(500), false),
        ("split-properties-info-stats-missing", None, true),
    ] {
        let dir = TempDir::new(label);
        let mut server_config = FakeServerConfig::default();
        server_config.stats_error_status = stats_error_status;
        server_config.stats_missing_usage_fields = stats_missing_usage_fields;
        server_config.usage_events = vec![
            FakeUsageEvent::partial_step("agent-split-step", Some(140), Some(20), Some(30))
                .with_split_properties_and_info(),
        ];
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start split properties/info server");
        let client = client_for(server.base_url());
        let result = client
            .run_prompt(
                &request_for(dir.path(), "Split properties and info"),
                CancelToken::new(),
                &mut |_| {},
            )
            .await
            .expect("run prompt with split properties/info counters");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "{label}: counters split across properties and nested info must all be retained"
        );
        assert!(
            result.stats.usage.tokens_complete() && result.stats.usage.cost_complete,
            "{label}: every split counter was reported, so completeness stays true"
        );
    }
}

#[tokio::test]
async fn http_stream_mixed_partial_counters_across_distinct_steps_keep_known_subtotals() {
    let dir = TempDir::new("http-mixed-partial-steps");

    // Distinct steps: step-1 omits cost while step-2 reports cost. Tokens are complete across
    // both steps; the known cost subtotal is retained with cost_complete=false.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::partial_step("step-1", Some(100), Some(20), None),
        FakeUsageEvent::step("step-2", 40, 10, 30),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start missing-cost step server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Mixed partial steps cost"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run mixed partial steps cost");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(30)),
        "one missing step cost retains the known subtotal while incomplete"
    );
    assert!(result.stats.usage.tokens_complete());
    assert!(!result.stats.usage.cost_complete);

    // Distinct steps: each step is missing a different token counter but both report cost.
    // Known token subtotals are retained while completeness stays false; cost sums exactly.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::partial_step("step-1", Some(100), None, Some(60)),
        FakeUsageEvent::partial_step("step-2", None, Some(30), Some(30)),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start mixed token step server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Mixed partial steps tokens"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run mixed partial steps tokens");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(100), Some(30), Some(90)),
        "known token subtotals survive per-counter incompleteness while complete cost sums exactly"
    );
    assert!(!result.stats.usage.tokens_complete());
    assert!(result.stats.usage.cost_complete);

    // Mixed partial counters where one step preserves a known input side while the other step
    // lacks output and the first lacks cost.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::partial_step("step-1", Some(100), Some(20), None),
        FakeUsageEvent::partial_step("step-2", Some(40), None, Some(30)),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start mixed complete-input server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Mixed complete input step"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run mixed complete input");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(20), Some(30)),
        "mixed steps retain every known subtotal with incomplete output and cost flags"
    );
    assert!(!result.stats.usage.tokens_complete());
    assert!(!result.stats.usage.cost_complete);
}

#[tokio::test]
async fn http_stream_unreported_completed_step_keeps_known_subtotals_incomplete_both_formats() {
    for (label, format) in [
        ("step-finish", FakeUsageEventFormat::StepFinish),
        ("session.step.ended", FakeUsageEventFormat::SessionStepEnded),
    ] {
        for (unavailable, stats_error_status, stats_missing_usage_fields) in [
            ("failing-stats", Some(500), false),
            ("missing-stats-fields", None, true),
        ] {
            let dir = TempDir::new(&format!("http-unreported-step-{label}-{unavailable}"));
            let mut server_config = FakeServerConfig::default();
            server_config.stats_error_status = stats_error_status;
            server_config.stats_missing_usage_fields = stats_missing_usage_fields;
            server_config.usage_events = vec![
                FakeUsageEvent::step("agent-step-1", 140, 20, 30).with_format(format),
                FakeUsageEvent::partial_step("agent-step-2", None, None, None).with_format(format),
            ];
            let server = FakeOpenCodeServer::start(server_config)
                .await
                .expect("start unreported completed-step server");
            let client = client_for(server.base_url());
            let mut events = Vec::new();
            let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
            let result = client
                .run_prompt(
                    &request_for(
                        dir.path(),
                        &format!("Unreported step {label} {unavailable}"),
                    ),
                    CancelToken::new(),
                    &mut on_event,
                )
                .await
                .expect("run prompt with unreported completed step");
            assert_eq!(
                (
                    result.stats.usage.input_tokens,
                    result.stats.usage.output_tokens,
                    result.stats.usage.cost_micros
                ),
                (Some(140), Some(20), Some(30)),
                "{label}/{unavailable}: reported step subtotal must survive without double counting"
            );
            assert!(
                !result.stats.usage.input_complete
                    && !result.stats.usage.output_complete
                    && !result.stats.usage.cost_complete,
                "{label}/{unavailable}: an entirely unreported completed step must keep completeness false"
            );
            assert!(
                events.iter().any(|event| {
                    event.kind == OpenCodeEventKind::Usage
                        && event.message_id.as_deref() == Some("agent-step-2")
                        && event.input_tokens.is_none()
                        && event.output_tokens.is_none()
                        && event.cost_micros.is_none()
                }),
                "{label}/{unavailable}: raw SSE must map the unreported completed step as an empty usage observation"
            );
        }
    }
}

#[tokio::test]
async fn http_stream_unidentified_completed_steps_sum_and_keep_incomplete_flags_both_formats() {
    for (label, format) in [
        ("step-finish", FakeUsageEventFormat::StepFinish),
        ("session.step.ended", FakeUsageEventFormat::SessionStepEnded),
    ] {
        let dir = TempDir::new(&format!("http-unidentified-steps-{label}"));
        let mut first =
            FakeUsageEvent::partial_step("ignored", Some(100), Some(20), None).with_format(format);
        first.message_id = None;
        let mut second =
            FakeUsageEvent::partial_step("ignored", Some(40), None, Some(30)).with_format(format);
        second.message_id = None;
        let mut unreported =
            FakeUsageEvent::partial_step("ignored", None, None, None).with_format(format);
        unreported.message_id = None;
        let mut server_config = FakeServerConfig::default();
        server_config.stats_missing_usage_fields = true;
        server_config.usage_events = vec![first, second, unreported];
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start unidentified completed-step server");
        let client = client_for(server.base_url());
        let result = client
            .run_prompt(
                &request_for(dir.path(), &format!("Unidentified completed steps {label}")),
                CancelToken::new(),
                &mut |_| {},
            )
            .await
            .expect("run unidentified completed steps");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "{label}: unidentified completed steps must sum as distinct steps, never merge as snapshots"
        );
        assert!(
            !result.stats.usage.input_complete
                && !result.stats.usage.output_complete
                && !result.stats.usage.cost_complete,
            "{label}: missing output/cost and an unreported step must keep every completeness flag false"
        );
    }
}

#[tokio::test]
async fn http_stream_replayed_step_finish_part_id_dedupes_while_distinct_identical_parts_sum() {
    let dir = TempDir::new("http-replayed-step-finish-part");
    let part = |part_id: &str, input: Option<u64>, output: Option<u64>, cost: Option<u64>| {
        let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id);
        event.message_id = None;
        event
    };
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        part("prt_step_shared", Some(70), Some(10), Some(15)),
        // Replay of the same `step-finish` part id without a message id must not double count.
        part("prt_step_shared", Some(70), Some(10), Some(15)),
        // Distinct part id with identical counters is a separate billed step.
        part("prt_step_distinct", Some(70), Some(10), Some(15)),
        part("prt_step_distinct", Some(70), Some(10), Some(15)),
        // Unreported distinct part keeps all known subtotals incomplete.
        part("prt_step_unreported", None, None, None),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start step-finish part replay server");
    let client = client_for(server.base_url());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Replayed step-finish part id"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run step-finish part replay");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(20), Some(30)),
        "each distinct part id contributes once (70/10/15 x 2) while replayed parts add nothing"
    );
    assert!(
        !result.stats.usage.input_complete
            && !result.stats.usage.output_complete
            && !result.stats.usage.cost_complete,
        "an unreported distinct completed part keeps every known subtotal incomplete"
    );
}

#[tokio::test]
async fn http_stream_same_step_finish_part_id_with_and_without_message_id_dedupes_both_orders() {
    let part = |part_id: &str,
                message_id: Option<&str>,
                input: Option<u64>,
                output: Option<u64>,
                cost: Option<u64>| {
        let mut event = FakeUsageEvent::partial_step("ignored", input, output, cost)
            .with_format(FakeUsageEventFormat::StepFinish)
            .with_part_id(part_id);
        event.message_id = message_id.map(str::to_owned);
        event
    };
    for message_first in [true, false] {
        let dir = TempDir::new(&format!("http-partid-message-order-{message_first}"));
        let with_message = part(
            "prt_step_shared",
            Some("msg_shared"),
            Some(70),
            Some(10),
            Some(15),
        );
        let without_message = part("prt_step_shared", None, Some(70), Some(10), Some(15));
        let mut events = if message_first {
            vec![with_message, without_message]
        } else {
            vec![without_message, with_message]
        };
        // A distinct part id with identical counters is a separate billed step; an entirely
        // unreported distinct part keeps the known subtotals incomplete.
        events.push(part(
            "prt_step_distinct",
            Some("msg_distinct"),
            Some(70),
            Some(10),
            Some(15),
        ));
        events.push(part(
            "prt_step_distinct",
            None,
            Some(70),
            Some(10),
            Some(15),
        ));
        events.push(part("prt_step_unreported", None, None, None, None));
        let mut server_config = FakeServerConfig::default();
        server_config.stats_missing_usage_fields = true;
        server_config.usage_events = events;
        let server = FakeOpenCodeServer::start(server_config)
            .await
            .expect("start step-finish part/message replay server");
        let client = client_for(server.base_url());
        let result = client
            .run_prompt(
                &request_for(dir.path(), "Same part id with and without message id"),
                CancelToken::new(),
                &mut |_| {},
            )
            .await
            .expect("run step-finish part/message replay");
        assert_eq!(
            (
                result.stats.usage.input_tokens,
                result.stats.usage.output_tokens,
                result.stats.usage.cost_micros
            ),
            (Some(140), Some(20), Some(30)),
            "message_first={message_first}: same part with/without message id contributes once; distinct identical parts sum"
        );
        assert!(
            !result.stats.usage.input_complete
                && !result.stats.usage.output_complete
                && !result.stats.usage.cost_complete,
            "message_first={message_first}: unreported distinct part keeps every known subtotal incomplete"
        );
    }
}

#[tokio::test]
async fn missing_cost_after_max_events_is_not_fabricated_from_partial_callback_events() {
    let dir = TempDir::new("max-events-missing-cost");

    // max_events=4 forwards session.created, text, tool and step-1 to the callback, while step-2
    // (missing cost) arrives after the cap. The complete stream aggregate retains the known cost
    // subtotal with cost_complete=false rather than discarding it or marking it a complete total.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::step("step-1", 100, 20, 60),
        FakeUsageEvent::partial_step("step-2", Some(40), Some(10), None),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start missing-cost cap server");
    let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_max_events(4))
        .expect("capped client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Missing cost after event cap"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect("run missing cost after cap");
    assert_eq!(result.events_emitted, 4);
    assert!(result.events_truncated);
    assert_eq!(events.len(), 4, "callback remains bounded by max_events");
    assert!(events.iter().any(|event| {
        event.kind == OpenCodeEventKind::Usage
            && event.message_id.as_deref() == Some("step-1")
            && event.cost_micros == Some(60)
    }));
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(60)),
        "known cost subtotal from pre-cap step survives while cost_complete stays false"
    );
    assert!(!result.stats.usage.cost_complete);

    // Same post-cap semantics when final stats fail outright.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_error_status = Some(500);
    server_config.usage_events = vec![
        FakeUsageEvent::step("step-1", 100, 20, 60),
        FakeUsageEvent::partial_step("step-2", Some(40), Some(10), None),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start failed-stats cap server");
    let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_max_events(4))
        .expect("failed-stats capped client");
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Missing cost after cap failed stats"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run missing cost after cap failed stats");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(140), Some(30), Some(60)),
        "failed final stats still retain known tokens and the partial cost subtotal"
    );
    assert!(!result.stats.usage.cost_complete);

    // Mixed partial token counters across distinct steps: step-2 is missing input tokens, so the
    // complete aggregate reports input unknown while output/cost are complete. The partial
    // pre-cap callback must not fabricate input=100 from step-1 alone.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.usage_events = vec![
        FakeUsageEvent::step("step-1", 100, 20, 60),
        FakeUsageEvent::partial_step("step-2", None, Some(10), Some(30)),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start mixed-token cap server");
    let client = OpenCodeClient::new(OpenCodeConfig::new(server.base_url()).with_max_events(4))
        .expect("mixed-token capped client");
    let result = client
        .run_prompt(
            &request_for(dir.path(), "Mixed token counters after cap"),
            CancelToken::new(),
            &mut |_| {},
        )
        .await
        .expect("run mixed token counters after cap");
    assert_eq!(
        (
            result.stats.usage.input_tokens,
            result.stats.usage.output_tokens,
            result.stats.usage.cost_micros
        ),
        (Some(100), Some(30), Some(90)),
        "known input subtotal survives with input_complete=false while output/cost sum exactly"
    );
    assert!(!result.stats.usage.input_complete);
    assert!(result.stats.usage.output_complete);
    assert!(result.stats.usage.cost_complete);
}

#[tokio::test]
async fn missing_cost_after_max_events_survives_timeout_and_cancel_without_final_stats() {
    let dir = TempDir::new("max-events-missing-cost-timeout-cancel");

    // Timeout after the cap with unavailable final stats.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_error_status = Some(500);
    server_config.hold_after_usage = true;
    server_config.slow_hold = Duration::from_secs(5);
    server_config.usage_events = vec![
        FakeUsageEvent::step("step-1", 100, 20, 60),
        FakeUsageEvent::partial_step("step-2", Some(40), Some(10), None),
    ];
    let server = FakeOpenCodeServer::start(server_config)
        .await
        .expect("start timeout missing-cost server");
    let client = OpenCodeClient::new(
        OpenCodeConfig::new(server.base_url())
            .with_max_events(4)
            .with_prompt_timeout(Duration::from_millis(1_000))
            .with_stream_idle_timeout(Duration::from_millis(250)),
    )
    .expect("timeout client");
    let mut events = Vec::new();
    let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
    let error = client
        .run_prompt(
            &request_for(dir.path(), "Timeout missing cost after cap"),
            CancelToken::new(),
            &mut on_event,
        )
        .await
        .expect_err("timeout with missing cost");
    assert!(matches!(error, OpenCodeError::Timeout { .. }), "{error:?}");
    assert_eq!(events.len(), 4, "callback bounded by max_events");
    let usage = OpenCodeRuntime::take_stream_usage(&client, "ses_fake_1")
        .expect("usage after timeout must be retained");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (Some(140), Some(30), Some(60)),
        "timeout without final stats keeps tokens and the known partial cost subtotal after cap"
    );
    assert!(!usage.cost_complete);
    assert!(server.wait_for_abort(Duration::from_secs(1)).await);

    // Cancellation after the cap with missing final stats fields.
    let mut server_config = FakeServerConfig::default();
    server_config.stats_missing_usage_fields = true;
    server_config.hold_after_usage = true;
    server_config.slow_hold = Duration::from_secs(5);
    server_config.usage_events = vec![
        FakeUsageEvent::step("step-1", 100, 20, 60),
        FakeUsageEvent::partial_step("step-2", Some(40), Some(10), None),
    ];
    let server = Arc::new(
        FakeOpenCodeServer::start(server_config)
            .await
            .expect("start cancel missing-cost server"),
    );
    let client = Arc::new(
        OpenCodeClient::new(
            OpenCodeConfig::new(server.base_url())
                .with_max_events(4)
                .with_stream_idle_timeout(Duration::from_secs(5)),
        )
        .expect("cancel client"),
    );
    let cancel = CancelToken::new();
    let run_cancel = cancel.clone();
    let request = request_for(dir.path(), "Cancel missing cost after cap");
    let task_client = Arc::clone(&client);
    let task = tokio::spawn(async move {
        let mut events = Vec::new();
        let mut on_event = |event: &OpenCodeEvent| events.push(event.clone());
        let result = task_client
            .run_prompt(&request, run_cancel, &mut on_event)
            .await;
        (result, events)
    });
    assert!(
        server.wait_for_usage_events(Duration::from_secs(2)).await,
        "fake SSE server must send post-cap usage events"
    );
    tokio::time::sleep(Duration::from_millis(200)).await;
    cancel.cancel();
    let (error, events) = task.await.expect("cancel task join");
    let error = error.expect_err("cancelled stream");
    assert!(
        matches!(error, OpenCodeError::Cancelled { .. }),
        "{error:?}"
    );
    assert_eq!(events.len(), 4, "callback bounded by max_events");
    let usage = OpenCodeRuntime::take_stream_usage(client.as_ref(), "ses_fake_1")
        .expect("usage after cancellation must be retained");
    assert_eq!(
        (usage.input_tokens, usage.output_tokens, usage.cost_micros),
        (Some(140), Some(30), Some(60)),
        "cancellation without final stats keeps tokens and the known partial cost subtotal after cap"
    );
    assert!(!usage.cost_complete);
    assert!(server.wait_for_abort(Duration::from_secs(1)).await);
}

#[test]
fn opencode_config_rejects_credential_bearing_model_reference_without_echo() {
    for (model, secret) in [
        (
            "https://alice:hunter2@models.example.test/openai/gpt",
            "hunter2",
        ),
        (
            "openai/gpt-6.3-astra?api_key=TEST_ATS03_CREDENTIAL",
            "TEST_ATS03_CREDENTIAL",
        ),
        (
            "openai/sk-1234567890abcdefghijklmnopqrstuv",
            "sk-1234567890abcdefghijklmnopqrstuv",
        ),
    ] {
        let error =
            OpenCodeClient::new(OpenCodeConfig::new("http://127.0.0.1:4096").with_model(model))
                .expect_err("credential-bearing model must be rejected");
        assert_eq!(error.code(), "opencode_config_invalid");
        assert_eq!(error.failure_reason(), FailureReason::ConfigurationFailed);
        let diagnostics = format!("{error} {error:?}");
        assert!(
            !diagnostics.contains(secret),
            "credential leaked into config diagnostics: {diagnostics}"
        );
        assert!(
            !diagnostics.contains(model),
            "invalid model echoed into config diagnostics: {diagnostics}"
        );
    }
}
