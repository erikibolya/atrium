//! Local fake `OpenCode` HTTP+SSE server for CI adapter tests (no external network).
//!
//! Binds `127.0.0.1:0` with `tokio::net::TcpListener`, speaks a small HTTP/1.1 subset, records
//! requests in memory, verifies optional basic auth, and scripts success/error/malformed/slow/
//! version-mismatch/stats responses. Three `FakeOpenCodeServer` instances never share state and
//! all spawned tasks are aborted on drop.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// Scripted `OpenCode` server behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FakeServerScenario {
    /// Stream assistant text/tool events, `session.idle`, succeed transcript and stats.
    #[default]
    Success,
    /// Stream assistant text then `session.error` (agent failure event).
    AgentError,
    /// Stream assistant text and `session.idle`, but transcript idle outcome is failed.
    IdleFailed,
    /// Stream comments, malformed JSON, multi-line data, non-UTF8 bytes, oversized event and
    /// unknown events before a valid completion.
    Malformed,
    /// Accept the SSE stream and stay open without completing until aborted/timeout.
    Slow,
    /// Report an interrupted outcome in transcript/stats.
    Interrupted,
}

/// Configuration for [`FakeOpenCodeServer`].
#[derive(Debug, Clone)]
pub struct FakeServerConfig {
    /// Version returned by `/api/info` and `/global/health`.
    pub version: String,
    /// Scenario scripted by the server.
    pub scenario: FakeServerScenario,
    /// Expected HTTP Basic `(username, password)`; unauthorized requests receive `401`.
    pub expected_basic_auth: Option<(String, String)>,
    /// Session id returned by `POST /api/session`.
    pub session_id: String,
    /// Assistant summary returned in the transcript.
    pub summary: String,
    /// Error code returned for agent-error/idle-failed scenarios.
    pub error_code: String,
    /// Error message returned for agent-error/idle-failed scenarios (can contain sentinels).
    pub error_message: String,
    /// Input tokens reported by stats.
    pub input_tokens: u64,
    /// Output tokens reported by stats.
    pub output_tokens: u64,
    /// Cost in micro-USD reported by stats.
    pub cost_micros: f64,
    /// When true, stats contain only the session id (missing fields test).
    pub stats_missing_fields: bool,
    /// When false, `/api/info` returns 404 so the adapter exercises legacy `/global/health`.
    pub health_v2_available: bool,
    /// Number of initial `GET /api/session/{id}` polls that report `busy` (poll-mode tests).
    pub poll_busy_polls: usize,
    /// How long the slow scenario keeps the SSE connection open without abort.
    pub slow_hold: Duration,
    /// HTTP status returned by `POST /api/session/{id}/interrupt` (default 204).
    pub abort_status: u16,
}

impl Default for FakeServerConfig {
    fn default() -> Self {
        Self {
            version: "0.15.2".to_owned(),
            scenario: FakeServerScenario::Success,
            expected_basic_auth: None,
            session_id: "ses_fake_1".to_owned(),
            summary: "Completed the task and added a regression test.".to_owned(),
            error_code: "ProviderError".to_owned(),
            error_message: "The model provider failed the request.".to_owned(),
            input_tokens: 120,
            output_tokens: 45,
            cost_micros: 12_500.0,
            stats_missing_fields: false,
            health_v2_available: true,
            poll_busy_polls: 0,
            slow_hold: Duration::from_secs(5),
            abort_status: 204,
        }
    }
}

/// One request recorded by the fake server (for test assertions only; never logged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedHttpRequest {
    /// HTTP method.
    pub method: String,
    /// Request path including query string.
    pub path: String,
    /// Lowercased request headers.
    pub headers: HashMap<String, String>,
    /// `Authorization` header value when sent (test-only inspection; never log this value).
    pub authorization: Option<String>,
    /// UTF-8 lossy request body.
    pub body: String,
}

struct SharedState {
    config: FakeServerConfig,
    requests: Mutex<Vec<RecordedHttpRequest>>,
    abort_notify: Notify,
    aborts: AtomicUsize,
    session_gets: AtomicUsize,
    prompt_seen: Notify,
}

/// Local fake `OpenCode` HTTP+SSE server.
pub struct FakeOpenCodeServer {
    base_url: String,
    state: Arc<SharedState>,
    accept_task: JoinHandle<()>,
    connection_tasks: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl std::fmt::Debug for FakeOpenCodeServer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FakeOpenCodeServer")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl Drop for FakeOpenCodeServer {
    fn drop(&mut self) {
        self.accept_task.abort();
        if let Ok(mut tasks) = self.connection_tasks.lock() {
            for task in tasks.drain(..) {
                task.abort();
            }
        }
    }
}

impl FakeOpenCodeServer {
    /// Starts the fake server on a loopback ephemeral port.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if binding the loopback listener fails.
    pub async fn start(config: FakeServerConfig) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let base_url = format!("http://127.0.0.1:{}", address.port());
        let state = Arc::new(SharedState {
            config,
            requests: Mutex::new(Vec::new()),
            abort_notify: Notify::new(),
            aborts: AtomicUsize::new(0),
            session_gets: AtomicUsize::new(0),
            prompt_seen: Notify::new(),
        });
        let connection_tasks: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));
        let accept_state = Arc::clone(&state);
        let accept_tasks = Arc::clone(&connection_tasks);
        let accept_task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let state = Arc::clone(&accept_state);
                let task = tokio::spawn(async move {
                    let _ = handle_connection(stream, state).await;
                });
                if let Ok(mut tasks) = accept_tasks.lock() {
                    tasks.push(task);
                }
            }
        });
        Ok(Self {
            base_url,
            state,
            accept_task,
            connection_tasks,
        })
    }

    /// Base URL (`http://127.0.0.1:<port>`) to configure the adapter.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns a snapshot of recorded requests.
    #[must_use]
    pub fn requests(&self) -> Vec<RecordedHttpRequest> {
        self.state
            .requests
            .lock()
            .map_or_else(|_| Vec::new(), |requests| requests.clone())
    }

    /// Number of abort/interrupt requests observed.
    #[must_use]
    pub fn abort_count(&self) -> usize {
        self.state.aborts.load(Ordering::SeqCst)
    }

    /// Waits until an abort request is observed or `timeout` elapses.
    pub async fn wait_for_abort(&self, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if self.abort_count() > 0 {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let _ = tokio::time::timeout(
                remaining.min(Duration::from_millis(10)),
                self.state.abort_notify.notified(),
            )
            .await;
        }
    }

    /// Waits until a prompt request is observed or `timeout` elapses.
    pub async fn wait_for_prompt(&self, timeout: Duration) -> bool {
        let seen = self.state.requests.lock().is_ok_and(|requests| {
            requests
                .iter()
                .any(|request| request.path.ends_with("/prompt"))
        });
        if seen {
            return true;
        }
        tokio::time::timeout(timeout, self.state.prompt_seen.notified())
            .await
            .is_ok()
    }

    /// Returns the test-only request body for the first request whose path ends with `suffix`.
    #[must_use]
    pub fn request_body_ending_with(&self, suffix: &str) -> Option<String> {
        self.state
            .requests
            .lock()
            .ok()?
            .iter()
            .find(|request| request.path.ends_with(suffix))
            .map(|request| request.body.clone())
    }
}

#[allow(clippy::too_many_lines)]
async fn handle_connection(mut stream: TcpStream, state: Arc<SharedState>) -> std::io::Result<()> {
    let Some(request) = read_request(&mut stream).await? else {
        return Ok(());
    };
    if let Ok(mut requests) = state.requests.lock() {
        requests.push(request.clone());
    }
    if let Some((username, password)) = &state.config.expected_basic_auth {
        let expected = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD
                .encode(format!("{username}:{password}").as_bytes())
        );
        if request.authorization.as_deref() != Some(expected.as_str()) {
            write_json(
                &mut stream,
                401,
                "Unauthorized",
                &serde_json::json!({"error": "unauthorized"}),
            )
            .await?;
            return Ok(());
        }
    }
    let (method, path) = {
        let mut parts = request.path.splitn(2, '?');
        let path_only = parts.next().unwrap_or("");
        (request.method.as_str(), path_only.to_owned())
    };
    match (method, path.as_str()) {
        ("GET", "/api/info") if state.config.health_v2_available => {
            write_json(
                &mut stream,
                200,
                "OK",
                &serde_json::json!({ "version": state.config.version }),
            )
            .await?;
        }
        ("GET", "/api/info") => {
            write_json(
                &mut stream,
                404,
                "Not Found",
                &serde_json::json!({"error": "not_found"}),
            )
            .await?;
        }
        ("GET", "/global/health") => {
            write_json(
                &mut stream,
                200,
                "OK",
                &serde_json::json!({ "data": { "version": state.config.version } }),
            )
            .await?;
        }
        ("GET", "/api/session/active") => {
            let mut data = serde_json::Map::new();
            data.insert(
                state.config.session_id.clone(),
                serde_json::json!({ "type": "busy", "title": "Fake live session" }),
            );
            write_json(&mut stream, 200, "OK", &serde_json::json!({ "data": data })).await?;
        }
        ("POST", "/api/session") => {
            let body: serde_json::Value =
                serde_json::from_str(&request.body).unwrap_or_else(|_| serde_json::json!({}));
            let directory = body
                .get("location")
                .and_then(|location| location.get("directory"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let title = body
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("session");
            write_json(
                &mut stream,
                200,
                "OK",
                &serde_json::json!({
                    "data": {
                        "id": state.config.session_id,
                        "location": { "directory": directory },
                        "title": title,
                    }
                }),
            )
            .await?;
        }
        ("POST", _) if path.starts_with("/api/session/") && path.ends_with("/prompt") => {
            state.prompt_seen.notify_waiters();
            write_response(&mut stream, 204, "No Content", None, &[]).await?;
        }
        ("POST", _)
            if path.starts_with("/api/session/")
                && (path.ends_with("/agent") || path.ends_with("/model")) =>
        {
            write_response(&mut stream, 204, "No Content", None, &[]).await?;
        }
        ("POST", _) if path.starts_with("/api/session/") && path.ends_with("/interrupt") => {
            state.aborts.fetch_add(1, Ordering::SeqCst);
            state.abort_notify.notify_waiters();
            let status = state.config.abort_status;
            let reason = match status {
                204 => "No Content",
                404 => "Not Found",
                409 => "Conflict",
                500 => "Internal Server Error",
                _ => "Status",
            };
            write_response(&mut stream, status, reason, None, &[]).await?;
        }
        ("GET", _) if path.starts_with("/api/session/") && path.ends_with("/message") => {
            write_json(&mut stream, 200, "OK", &messages_payload(&state.config)).await?;
        }
        ("GET", _) if path.starts_with("/api/session/") && path.matches('/').count() == 3 => {
            let count = state.session_gets.fetch_add(1, Ordering::SeqCst);
            let busy = count < state.config.poll_busy_polls;
            write_json(
                &mut stream,
                200,
                "OK",
                &session_payload(&state.config, busy),
            )
            .await?;
        }
        ("GET", "/event") => {
            stream_sse(&mut stream, &state).await?;
        }
        _ => {
            write_json(
                &mut stream,
                404,
                "Not Found",
                &serde_json::json!({"error": "not_found"}),
            )
            .await?;
        }
    }
    Ok(())
}

fn messages_payload(config: &FakeServerConfig) -> serde_json::Value {
    let session_id = &config.session_id;
    let outcome = match config.scenario {
        FakeServerScenario::AgentError | FakeServerScenario::IdleFailed => "failed",
        FakeServerScenario::Interrupted => "interrupted",
        FakeServerScenario::Success | FakeServerScenario::Malformed | FakeServerScenario::Slow => {
            "succeeded"
        }
    };
    let mut idle = serde_json::json!({
        "id": "msg_idle",
        "type": "idle",
        "outcome": outcome,
    });
    if outcome == "failed" || outcome == "interrupted" {
        idle["error"] = serde_json::json!({
            "type": config.error_code,
            "message": config.error_message,
        });
    }
    serde_json::json!({
        "data": [
            {
                "id": "msg_user",
                "type": "user",
                "text": "prompt text omitted"
            },
            {
                "id": "msg_assistant",
                "type": "assistant",
                "content": [
                    { "type": "text", "text": config.summary }
                ]
            },
            idle
        ],
        "cursor": { "next": null },
        "sessionID": session_id,
    })
}

fn session_payload(config: &FakeServerConfig, busy: bool) -> serde_json::Value {
    if busy {
        return serde_json::json!({
            "data": {
                "id": config.session_id,
                "status": "busy"
            }
        });
    }
    if config.stats_missing_fields {
        return serde_json::json!({
            "data": { "id": config.session_id }
        });
    }
    let outcome = match config.scenario {
        FakeServerScenario::AgentError | FakeServerScenario::IdleFailed => "failed",
        FakeServerScenario::Interrupted => "interrupted",
        FakeServerScenario::Success | FakeServerScenario::Malformed | FakeServerScenario::Slow => {
            "succeeded"
        }
    };
    let cost = config.cost_micros / 1_000_000.0;
    serde_json::json!({
        "data": {
            "id": config.session_id,
            "model": { "providerID": "anthropic", "id": "claude-test" },
            "outcome": outcome,
            "cost": cost,
            "tokens": {
                "input": config.input_tokens,
                "output": config.output_tokens,
                "reasoning": 3,
                "cache": { "read": 4, "write": 5 }
            },
            "time": { "created": 1000, "updated": 1450 },
            "status": if busy { "busy" } else { "idle" }
        }
    })
}

#[allow(clippy::too_many_lines)]
async fn stream_sse(stream: &mut TcpStream, state: &Arc<SharedState>) -> std::io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";
    stream.write_all(head.as_bytes()).await?;
    stream.flush().await?;
    let config = &state.config;
    let session_id = &config.session_id;
    match config.scenario {
        FakeServerScenario::Success | FakeServerScenario::IdleFailed => {
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "session.created",
                    "properties": { "info": { "id": session_id, "title": "fake" } }
                }),
            )
            .await?;
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "message.part.updated",
                    "properties": {
                        "part": {
                            "id": "prt_text",
                            "sessionID": session_id,
                            "messageID": "msg_assistant",
                            "type": "text",
                            "text": config.summary
                        }
                    }
                }),
            )
            .await?;
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "message.part.updated",
                    "properties": {
                        "part": {
                            "id": "prt_tool",
                            "sessionID": session_id,
                            "messageID": "msg_assistant",
                            "type": "tool",
                            "tool": "bash",
                            "state": { "status": "completed", "title": "run tests", "output": "ok" }
                        }
                    }
                }),
            )
            .await?;
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "session.idle",
                    "properties": { "sessionID": session_id }
                }),
            )
            .await?;
        }
        FakeServerScenario::AgentError => {
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "message.part.updated",
                    "properties": {
                        "part": {
                            "id": "prt_text",
                            "sessionID": session_id,
                            "messageID": "msg_assistant",
                            "type": "text",
                            "text": "partial output"
                        }
                    }
                }),
            )
            .await?;
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "session.error",
                    "properties": {
                        "sessionID": session_id,
                        "error": {
                            "type": config.error_code,
                            "message": config.error_message
                        }
                    }
                }),
            )
            .await?;
        }
        FakeServerScenario::Interrupted => {
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "session.idle",
                    "properties": { "sessionID": session_id }
                }),
            )
            .await?;
        }
        FakeServerScenario::Malformed => {
            stream.write_all(b": keepalive comment\n\n").await?;
            stream.write_all(b"data: {not valid json}\n\n").await?;
            stream
                .write_all(
                    b"data: {\"type\":\"unknown.custom\",\ndata: \"properties\":{\"sessionID\":\"ses_fake_1\"}}\n\n",
                )
                .await?;
            let mut non_utf8 = Vec::new();
            non_utf8.extend_from_slice(b"data: {\"type\":\"message.part.delta\",\"properties\":{\"sessionID\":\"ses_fake_1\",\"field\":\"text\",\"delta\":\"bad");
            non_utf8.extend_from_slice(&[0xff, 0xfe]);
            non_utf8.extend_from_slice(b"\"}}\n\n");
            stream.write_all(&non_utf8).await?;
            stream
                .write_all(b"event: unknown.event\ndata: {\"properties\":{}}\n\n")
                .await?;
            let huge = "x".repeat(80 * 1024);
            stream
                .write_all(format!("data: {{\"type\":\"message.part.updated\",\"properties\":{{\"sessionID\":\"{session_id}\",\"part\":{{\"type\":\"text\",\"text\":\"{huge}\"}}}}}}\n\n").as_bytes())
                .await?;
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "message.part.updated",
                    "properties": {
                        "part": {
                            "id": "prt_text",
                            "sessionID": session_id,
                            "messageID": "msg_assistant",
                            "type": "text",
                            "text": "recovered after malformed events"
                        }
                    }
                }),
            )
            .await?;
            send_sse_json(
                stream,
                &serde_json::json!({
                    "type": "session.idle",
                    "properties": { "sessionID": session_id }
                }),
            )
            .await?;
        }
        FakeServerScenario::Slow => {
            stream.write_all(b": keepalive\n\n").await?;
            stream.flush().await?;
            tokio::select! {
                () = state.abort_notify.notified() => {}
                () = tokio::time::sleep(config.slow_hold) => {}
            }
        }
    }
    stream.flush().await?;
    Ok(())
}

async fn send_sse_json(stream: &mut TcpStream, value: &serde_json::Value) -> std::io::Result<()> {
    let payload = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    stream
        .write_all(format!("data: {payload}\n\n").as_bytes())
        .await?;
    stream.flush().await
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<RecordedHttpRequest>> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    let read = reader.read_line(&mut request_line).await?;
    if read == 0 {
        return Ok(None);
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("").to_owned();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        let bytes = reader.read_line(&mut line).await?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let content_length = headers
        .get("content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0)
        .min(4 * 1024 * 1024);
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).await?;
    }
    Ok(Some(RecordedHttpRequest {
        method,
        path,
        authorization: headers.get("authorization").cloned(),
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    }))
}

async fn write_json(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    value: &serde_json::Value,
) -> std::io::Result<()> {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_response(stream, status, reason, Some("application/json"), &body).await
}

async fn write_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: Option<&str>,
    body: &[u8],
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(content_type) = content_type {
        let _ = write!(head, "Content-Type: {content_type}\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    if !body.is_empty() {
        stream.write_all(body).await?;
    }
    stream.flush().await
}
