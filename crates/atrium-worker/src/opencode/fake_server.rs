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

/// Wire shape used by the fake server for one scripted usage event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FakeUsageEventFormat {
    /// Legacy per-message usage update (`message.updated`).
    #[default]
    MessageUpdated,
    /// Session-level cumulative usage snapshot (`session.usage.updated`).
    SessionSnapshot,
    /// Legacy completed-step part update (`message.part.updated` with `type = step-finish`).
    StepFinish,
    /// v2 completed-step event (`session.step.ended`).
    SessionStepEnded,
}

/// One scripted usage event emitted on the fake `OpenCode` SSE stream.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct FakeUsageEvent {
    /// Optional root JSON event `id` field (for replay/distinct event-id deduplication tests).
    pub event_id: Option<String>,
    /// Optional explicit SSE transport `id:` line for this event. Events without one inherit the
    /// previous last event id at the SSE parser level but must remain distinct billed steps.
    pub transport_id: Option<String>,
    /// Message/step id for per-step events; `None` emits a session-level cumulative snapshot.
    pub message_id: Option<String>,
    /// Optional `message.part.updated` part id (for `step-finish` part replay tests).
    pub part_id: Option<String>,
    /// When true, `session.step.ended` carries nested `part`/`message` identity objects instead
    /// of a top-level `assistantMessageID`.
    pub nested_session_ids: bool,
    /// Input tokens when present.
    pub input_tokens: Option<u64>,
    /// Output tokens when present.
    pub output_tokens: Option<u64>,
    /// Cost in micro-USD when present.
    pub cost_micros: Option<u64>,
    /// When true, emit the explicit micro-unit field (`cost_micros`) instead of a dollar `cost`
    /// number in the streamed event payload.
    pub cost_micros_field: bool,
    /// Wire event format used to emit this observation.
    pub format: FakeUsageEventFormat,
    /// When true, split `message.updated` counters across the outer `properties` object and its
    /// nested `info` object instead of putting every counter inside `info`.
    pub split_properties_and_info: bool,
    /// When true, split `step-finish` counters across the `part` object (input tokens) and the
    /// outer `properties` object (output tokens and cost) instead of keeping all inside `part`.
    pub split_part_and_properties: bool,
    /// When true, split root-session `session.step.ended` counters across the nested `part`
    /// object (input tokens) and the outer `data` object (output tokens and cost).
    pub split_nested_session_part_and_data: bool,
    /// When true, emit a legacy `message.updated` payload while omitting the nested `info.id`
    /// (and any message identity) so the same JSON event id can be replayed once with a message
    /// identity and once without one in the legacy wire shape.
    pub strip_message_identity: bool,
}

impl FakeUsageEvent {
    /// A per-message/step usage event (`message.updated`).
    #[must_use]
    pub fn step(
        message_id: impl Into<String>,
        input_tokens: u64,
        output_tokens: u64,
        cost_micros: u64,
    ) -> Self {
        Self {
            event_id: None,
            transport_id: None,
            message_id: Some(message_id.into()),
            part_id: None,
            nested_session_ids: false,
            input_tokens: Some(input_tokens),
            output_tokens: Some(output_tokens),
            cost_micros: Some(cost_micros),
            cost_micros_field: false,
            format: FakeUsageEventFormat::MessageUpdated,
            split_properties_and_info: false,
            split_part_and_properties: false,
            split_nested_session_part_and_data: false,
            strip_message_identity: false,
        }
    }

    /// A partial per-message/step event preserving missing counters.
    #[must_use]
    pub fn partial_step(
        message_id: impl Into<String>,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_micros: Option<u64>,
    ) -> Self {
        Self {
            event_id: None,
            transport_id: None,
            message_id: Some(message_id.into()),
            part_id: None,
            nested_session_ids: false,
            input_tokens,
            output_tokens,
            cost_micros,
            cost_micros_field: false,
            format: FakeUsageEventFormat::MessageUpdated,
            split_properties_and_info: false,
            split_part_and_properties: false,
            split_nested_session_part_and_data: false,
            strip_message_identity: false,
        }
    }

    /// A session-level cumulative usage snapshot (`session.usage.updated`).
    #[must_use]
    pub fn session_snapshot(
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_micros: Option<u64>,
    ) -> Self {
        Self {
            event_id: None,
            transport_id: None,
            message_id: None,
            part_id: None,
            nested_session_ids: false,
            input_tokens,
            output_tokens,
            cost_micros,
            cost_micros_field: false,
            format: FakeUsageEventFormat::SessionSnapshot,
            split_properties_and_info: false,
            split_part_and_properties: false,
            split_nested_session_part_and_data: false,
            strip_message_identity: false,
        }
    }

    /// Overrides the wire event format used to emit this observation.
    #[must_use]
    pub const fn with_format(mut self, format: FakeUsageEventFormat) -> Self {
        self.format = format;
        self
    }

    /// Sets an explicit `message.part.updated` part id (for replay/deduplication tests).
    #[must_use]
    pub fn with_part_id(mut self, part_id: impl Into<String>) -> Self {
        self.part_id = Some(part_id.into());
        self
    }

    /// Sets the root JSON event `id` field for replay/distinct event-id deduplication tests.
    #[must_use]
    pub fn with_event_id(mut self, event_id: impl Into<String>) -> Self {
        self.event_id = Some(event_id.into());
        self
    }

    /// Sets an explicit SSE `id:` transport field for replay/distinct transport-id tests.
    #[must_use]
    pub fn with_transport_id(mut self, transport_id: impl Into<String>) -> Self {
        self.transport_id = Some(transport_id.into());
        self
    }

    /// Emits nested `part`/`message` identity objects on `session.step.ended` events.
    #[must_use]
    pub const fn with_nested_session_ids(mut self) -> Self {
        self.nested_session_ids = true;
        self
    }

    /// Emits the cost as the explicit micro-unit field (`cost_micros`) instead of a dollar cost.
    #[must_use]
    pub const fn with_micro_unit_cost_field(mut self) -> Self {
        self.cost_micros_field = true;
        self
    }

    /// Splits `message.updated` counters across `properties` (input tokens) and nested `info`
    /// (output tokens and cost). Only applies to `MessageUpdated` events with a message id.
    #[must_use]
    pub const fn with_split_properties_and_info(mut self) -> Self {
        self.split_properties_and_info = true;
        self
    }

    /// Splits `step-finish` counters across the nested `part` object (input tokens) and the outer
    /// `properties` object (output tokens and cost). Only applies to `StepFinish` events.
    #[must_use]
    pub const fn with_split_part_and_properties(mut self) -> Self {
        self.split_part_and_properties = true;
        self
    }

    /// Splits root-session `session.step.ended` counters across the nested `part` object (input
    /// tokens) and the outer `data` object (output tokens and cost).
    #[must_use]
    pub const fn with_split_nested_session_part_and_data(mut self) -> Self {
        self.split_nested_session_part_and_data = true;
        self
    }

    /// Emits a legacy `message.updated` payload without its nested `info.id` message identity.
    #[must_use]
    pub const fn with_stripped_message_identity(mut self) -> Self {
        self.strip_message_identity = true;
        self
    }
}

/// Shape used when the fake server reports the selected model in session stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReportedModelShape {
    /// Nested `model: { providerID, id }` object (baseline response shape).
    #[default]
    NestedObject,
    /// Flat top-level `providerID` + `modelID` fields.
    FlatFields,
    /// Flat top-level `providerID` + string `model` field.
    FlatString,
}

/// Configuration for [`FakeOpenCodeServer`].
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct FakeServerConfig {
    /// Primary agent IDs reported by the location-scoped V2 agent catalog.
    pub primary_agents: Vec<String>,
    /// Simulate a cold location: only built-ins are visible on the first few reads.
    pub builtin_only_reads: usize,
    /// Delay agent catalog responses after this many complete reads.
    #[cfg(test)]
    pub stall_agents_after: Option<usize>,
    /// Optional Go percentages before and after the current prompt, plus the next reset in ms.
    pub go_usage: Option<(f64, f64, i64)>,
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
    /// When true, stats include tokens/model/outcome but omit the `cost` field entirely
    /// (missing-cost parsing test: must stay unknown rather than zero).
    pub stats_missing_cost: bool,
    /// Input tokens included in busy poll responses when present.
    pub poll_input_tokens: Option<u64>,
    /// Output tokens included in busy poll responses when present.
    pub poll_output_tokens: Option<u64>,
    /// Cost in micro-USD included in busy poll responses when present.
    pub poll_cost_micros: Option<u64>,
    /// When set with `stats_error_status`, only fail session stats calls at/after this zero-based
    /// non-busy call index so poll responses can still carry observed usage first.
    pub stats_error_from_call: Option<usize>,
    /// Simulate a final failed status after a successful poll and transcript.
    pub failed_outcome_from_call: Option<usize>,
    /// Simulate a runtime that ignores session permissions.
    pub ignore_permissions: bool,
    /// Simulate permissions dropped after model selection.
    pub drop_permissions_on_read: bool,
    /// Simulate a later agent grant overriding otherwise intact session restrictions.
    pub append_edit_on_read: bool,
    /// When false, `/api/info` returns 404 so the adapter exercises legacy `/global/health`.
    pub health_v2_available: bool,
    /// Number of initial `GET /api/session/{id}` polls that report `busy` (poll-mode tests).
    pub poll_busy_polls: usize,
    /// How long the slow scenario keeps the SSE connection open without abort.
    pub slow_hold: Duration,
    /// HTTP status returned by `POST /api/session/{id}/interrupt` (default 204).
    pub abort_status: u16,
    /// Usage events emitted on the SSE stream after the standard text/tool events.
    pub usage_events: Vec<FakeUsageEvent>,
    /// When true, the `Success` stream emits its usage events and then stays open until aborted
    /// or `slow_hold` elapses instead of sending `session.idle` (timeout/cancellation tests).
    pub hold_after_usage: bool,
    /// When set, `GET /api/session/{id}` (final stats) fails with this HTTP status.
    pub stats_error_status: Option<u16>,
    /// When true, stats report model/outcome/time but omit usage tokens/cost fields.
    pub stats_missing_usage_fields: bool,
    /// When true, stats split usage fields across nested `usage.tokens` (input tokens) and the
    /// top-level `tokens` + cost fields (output tokens and cost).
    pub stats_split_nested_and_top_level: bool,
    /// Optional allowlist of model references (`provider/id`); when set, selecting any other
    /// model returns HTTP 404 with a model-not-found error before any prompt is accepted.
    pub available_models: Option<Vec<String>>,
    /// Provider id reported by session stats as the runtime-selected model.
    pub reported_model_provider: String,
    /// Model id reported by session stats as the runtime-selected model.
    pub reported_model_id: String,
    /// Response shape used to report the runtime model identity.
    pub reported_model_shape: ReportedModelShape,
    /// Optional variant appended to a reported string model reference.
    pub reported_model_variant: Option<String>,
    /// When set, session stats responses at or after this zero-based non-busy call index omit
    /// the `model` field entirely (runtime omits model identity regression tests).
    pub omit_model_from_call: Option<usize>,
}

impl Default for FakeServerConfig {
    fn default() -> Self {
        Self {
            primary_agents: vec!["build".into(), "plan".into()],
            builtin_only_reads: 0,
            #[cfg(test)]
            stall_agents_after: None,
            go_usage: None,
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
            stats_missing_cost: false,
            poll_input_tokens: None,
            poll_output_tokens: None,
            poll_cost_micros: None,
            stats_error_from_call: None,
            failed_outcome_from_call: None,
            ignore_permissions: false,
            drop_permissions_on_read: false,
            append_edit_on_read: false,
            health_v2_available: true,
            poll_busy_polls: 0,
            slow_hold: Duration::from_secs(5),
            abort_status: 204,
            usage_events: Vec::new(),
            hold_after_usage: false,
            stats_error_status: None,
            stats_missing_usage_fields: false,
            stats_split_nested_and_top_level: false,
            available_models: None,
            reported_model_provider: "anthropic".to_owned(),
            reported_model_id: "claude-test".to_owned(),
            reported_model_shape: ReportedModelShape::NestedObject,
            reported_model_variant: None,
            omit_model_from_call: None,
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
    stats_responses: AtomicUsize,
    prompt_seen: Notify,
    usage_notify: Notify,
    usage_streams_sent: AtomicUsize,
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
            stats_responses: AtomicUsize::new(0),
            prompt_seen: Notify::new(),
            usage_notify: Notify::new(),
            usage_streams_sent: AtomicUsize::new(0),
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

    /// Waits until at least one SSE stream has emitted its scripted usage events.
    pub async fn wait_for_usage_events(&self, timeout: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            if self.state.usage_streams_sent.load(Ordering::SeqCst) > 0 {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            let _ = tokio::time::timeout(
                remaining.min(Duration::from_millis(10)),
                self.state.usage_notify.notified(),
            )
            .await;
        }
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
        ("GET", "/api/agent") => {
            let catalog_reads = || {
                state.requests.lock().map_or(0, |requests| {
                    requests
                        .iter()
                        .filter(|r| r.path.starts_with("/api/agent?"))
                        .count()
                })
            };
            #[cfg(test)]
            if state
                .config
                .stall_agents_after
                .is_some_and(|limit| catalog_reads() > limit)
            {
                tokio::time::sleep(state.config.slow_hold).await;
            }
            let loading = state.config.builtin_only_reads > 0
                && catalog_reads() <= state.config.builtin_only_reads;
            let data: Vec<_> = state
                .config
                .primary_agents
                .iter()
                .filter(|id| !loading || matches!(id.as_str(), "build" | "plan"))
                // A selectable primary can have write access. Also model permissions
                // inherited from the project that a review must not broaden.
                .map(|id| {
                    serde_json::json!({
                        "id": id, "mode":"primary", "hidden":false,
                        "permissions": [
                            {"action":"*","resource":"*","effect":"allow"},
                            {"action":"read","resource":"*.env","effect":"ask"},
                            {"action":"read","resource":"restricted.txt","effect":"deny"},
                            {"action":"edit","resource":"*","effect":"allow"},
                            {"action":"shell","resource":"*","effect":"allow"},
                            {"action":"subagent","resource":"*","effect":"allow"}
                        ]
                    })
                })
                .collect();
            write_json(&mut stream, 200, "OK", &serde_json::json!({"data":data})).await?;
        }
        ("GET", "/api/experimental/usage/limits") if state.config.go_usage.is_some() => {
            let (before, after, reset) = state.config.go_usage.expect("configured Go fixture");
            let prompted = state.requests.lock().is_ok_and(|requests| {
                requests
                    .iter()
                    .rev()
                    .take_while(|r| r.path != "/api/session")
                    .any(|r| r.path.ends_with("/prompt"))
            });
            let percent = if prompted { after } else { before };
            let meter = serde_json::json!({"percent":percent,"limited":false,"resetsAt":reset});
            let data =
                serde_json::json!({"data":{"go":{"rolling":meter,"weekly":meter,"monthly":meter}}});
            write_json(&mut stream, 200, "OK", &data).await?;
        }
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
                        "permissions": body.get("permissions").filter(|_| !state.config.ignore_permissions),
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
        ("POST", _) if path.starts_with("/api/session/") && path.ends_with("/agent") => {
            write_response(&mut stream, 204, "No Content", None, &[]).await?;
        }
        ("POST", _) if path.starts_with("/api/session/") && path.ends_with("/model") => {
            let body: serde_json::Value =
                serde_json::from_str(&request.body).unwrap_or_else(|_| serde_json::json!({}));
            let model = body.get("model").and_then(serde_json::Value::as_object);
            let provider = model
                .and_then(|value| value.get("providerID"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let id = model
                .and_then(|value| value.get("id"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let requested = format!("{provider}/{id}");
            let rejected = match state.config.available_models.as_ref() {
                Some(available) => match super::config::parse_model_ref(&requested) {
                    Ok(parsed) => !available
                        .iter()
                        .any(|candidate| super::config::model_ref_matches(candidate, &parsed)),
                    Err(_) => true,
                },
                None => super::config::parse_model_ref(&requested).is_err(),
            };
            if rejected {
                write_json(
                    &mut stream,
                    404,
                    "Not Found",
                    &serde_json::json!({
                        "error": "model_not_found",
                        "message": format!("model '{requested}' is not available")
                    }),
                )
                .await?;
            } else {
                write_response(&mut stream, 204, "No Content", None, &[]).await?;
            }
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
            let mut messages = messages_payload(&state.config);
            if request.path.contains("order=desc") {
                messages["data"]
                    .as_array_mut()
                    .expect("test messages")
                    .reverse();
            }
            write_json(&mut stream, 200, "OK", &messages).await?;
        }
        ("GET", _) if path.starts_with("/api/session/") && path.matches('/').count() == 3 => {
            let count = state.session_gets.fetch_add(1, Ordering::SeqCst);
            let busy = count < state.config.poll_busy_polls;
            let stats_call = if busy {
                None
            } else {
                Some(state.stats_responses.fetch_add(1, Ordering::SeqCst))
            };
            let should_error = state.config.stats_error_status.filter(|_| {
                match state.config.stats_error_from_call {
                    Some(from) => stats_call.is_some_and(|call| call >= from),
                    None => true,
                }
            });
            if let Some(status) = should_error {
                let reason = match status {
                    400 => "Bad Request",
                    404 => "Not Found",
                    409 => "Conflict",
                    500 => "Internal Server Error",
                    503 => "Service Unavailable",
                    _ => "Status",
                };
                write_json(
                    &mut stream,
                    status,
                    reason,
                    &serde_json::json!({"error": "stats_unavailable"}),
                )
                .await?;
            } else {
                let mut payload = session_payload(&state.config, busy, stats_call);
                if let Some(agent) = state.requests.lock().ok().and_then(|requests| {
                    let selection = requests
                        .iter()
                        .rev()
                        .take_while(|r| r.path != "/api/session")
                        .find(|r| r.method == "POST" && r.path.ends_with("/agent"))?;
                    serde_json::from_str::<serde_json::Value>(&selection.body)
                        .ok()?
                        .get("agent")
                        .cloned()
                }) {
                    payload["data"]["agent"] = agent;
                }
                if !state.config.drop_permissions_on_read
                    && !state.config.ignore_permissions
                    && let Some(rules) = state.requests.lock().ok().and_then(|requests| {
                        let create = requests
                            .iter()
                            .rev()
                            .find(|r| r.method == "POST" && r.path == "/api/session")?;
                        serde_json::from_str::<serde_json::Value>(&create.body)
                            .ok()?
                            .get("permissions")
                            .cloned()
                    })
                {
                    payload["data"]["permissions"] = rules;
                    if state.config.append_edit_on_read
                        && let Some(rules) = payload["data"]["permissions"].as_array_mut()
                    {
                        rules.push(
                            serde_json::json!({"action":"edit","resource":"*","effect":"allow"}),
                        );
                    }
                }
                write_json(&mut stream, 200, "OK", &payload).await?;
            }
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

fn insert_usage_fields(
    data: &mut serde_json::Map<String, serde_json::Value>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    cost_micros: Option<u64>,
) {
    if input_tokens.is_some() || output_tokens.is_some() {
        let mut tokens = serde_json::Map::new();
        if let Some(input) = input_tokens {
            tokens.insert("input".to_owned(), serde_json::json!(input));
        }
        if let Some(output) = output_tokens {
            tokens.insert("output".to_owned(), serde_json::json!(output));
        }
        data.insert("tokens".to_owned(), serde_json::Value::Object(tokens));
    }
    if let Some(cost_micros) = cost_micros {
        let rendered = format!("{}.{:06}", cost_micros / 1_000_000, cost_micros % 1_000_000);
        let cost =
            serde_json::from_str::<serde_json::Value>(&rendered).unwrap_or(serde_json::Value::Null);
        data.insert("cost".to_owned(), cost);
    }
}

#[allow(clippy::too_many_lines)]
fn session_payload(
    config: &FakeServerConfig,
    busy: bool,
    stats_call: Option<usize>,
) -> serde_json::Value {
    if busy {
        let mut data = serde_json::Map::new();
        data.insert("id".to_owned(), serde_json::json!(config.session_id));
        data.insert("status".to_owned(), serde_json::json!("busy"));
        insert_usage_fields(
            &mut data,
            config.poll_input_tokens,
            config.poll_output_tokens,
            config.poll_cost_micros,
        );
        return serde_json::json!({ "data": serde_json::Value::Object(data) });
    }
    if config.stats_missing_fields {
        return serde_json::json!({
            "data": { "id": config.session_id }
        });
    }
    let cost = config.cost_micros / 1_000_000.0;
    let omit_model = config
        .omit_model_from_call
        .zip(stats_call)
        .is_some_and(|(start, call)| call >= start);
    let outcome = match config.scenario {
        _ if config
            .failed_outcome_from_call
            .zip(stats_call)
            .is_some_and(|(start, call)| call >= start) =>
        {
            "failed"
        }
        FakeServerScenario::AgentError | FakeServerScenario::IdleFailed => "failed",
        FakeServerScenario::Interrupted => "interrupted",
        FakeServerScenario::Success | FakeServerScenario::Malformed | FakeServerScenario::Slow => {
            "succeeded"
        }
    };
    let mut data = serde_json::Map::new();
    data.insert("id".to_owned(), serde_json::json!(config.session_id));
    data.insert("outcome".to_owned(), serde_json::json!(outcome));
    data.insert(
        "time".to_owned(),
        serde_json::json!({ "created": 1000, "updated": 1450 }),
    );
    data.insert(
        "status".to_owned(),
        serde_json::json!(if busy { "busy" } else { "idle" }),
    );
    if !config.stats_missing_usage_fields {
        if config.stats_split_nested_and_top_level {
            // Input tokens live on nested `usage.tokens`; output tokens and cost live at the
            // top level of the stats object.
            data.insert(
                "usage".to_owned(),
                serde_json::json!({
                    "tokens": { "input": config.input_tokens }
                }),
            );
            data.insert(
                "tokens".to_owned(),
                serde_json::json!({ "output": config.output_tokens }),
            );
        } else {
            data.insert(
                "tokens".to_owned(),
                serde_json::json!({
                    "input": config.input_tokens,
                    "output": config.output_tokens,
                    "reasoning": 3,
                    "cache": { "read": 4, "write": 5 }
                }),
            );
        }
        if !config.stats_missing_cost {
            data.insert("cost".to_owned(), serde_json::json!(cost));
        }
    }
    if !omit_model {
        match config.reported_model_shape {
            ReportedModelShape::NestedObject => {
                data.insert(
                    "model".to_owned(),
                    serde_json::json!({
                        "providerID": config.reported_model_provider.clone(),
                        "id": config.reported_model_id.clone(),
                    }),
                );
                if let Some(variant) = &config.reported_model_variant {
                    data["model"]["variant"] = serde_json::json!(variant);
                }
            }
            ReportedModelShape::FlatFields => {
                data.insert(
                    "providerID".to_owned(),
                    serde_json::json!(config.reported_model_provider.clone()),
                );
                data.insert(
                    "modelID".to_owned(),
                    serde_json::json!(config.reported_model_id.clone()),
                );
            }
            ReportedModelShape::FlatString => {
                data.insert(
                    "providerID".to_owned(),
                    serde_json::json!(config.reported_model_provider.clone()),
                );
                let mut reference = config.reported_model_id.clone();
                if let Some(variant) = config.reported_model_variant.as_deref() {
                    reference.push('#');
                    reference.push_str(variant);
                }
                data.insert("model".to_owned(), serde_json::json!(reference));
            }
        }
    }
    serde_json::json!({ "data": serde_json::Value::Object(data) })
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
            for usage in &config.usage_events {
                send_sse_json_with_id(
                    stream,
                    &usage_event_payload(session_id, usage),
                    usage.transport_id.as_deref(),
                )
                .await?;
            }
            if !config.usage_events.is_empty() {
                state.usage_streams_sent.fetch_add(1, Ordering::SeqCst);
                state.usage_notify.notify_waiters();
            }
            if config.hold_after_usage {
                if state.aborts.load(Ordering::SeqCst) == 0 {
                    tokio::select! {
                        () = state.abort_notify.notified() => {}
                        () = tokio::time::sleep(config.slow_hold) => {}
                    }
                }
                return Ok(());
            }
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

#[allow(clippy::too_many_lines)]
fn usage_event_payload(session_id: &str, event: &FakeUsageEvent) -> serde_json::Value {
    let mut tokens = serde_json::Map::new();
    if let Some(input) = event.input_tokens {
        tokens.insert("input".to_owned(), serde_json::json!(input));
    }
    if let Some(output) = event.output_tokens {
        tokens.insert("output".to_owned(), serde_json::json!(output));
    }
    let cost = event.cost_micros.map(|micros| {
        if event.cost_micros_field {
            ("cost_micros", serde_json::json!(micros))
        } else {
            let rendered = format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000);
            (
                "cost",
                serde_json::from_str::<serde_json::Value>(&rendered)
                    .unwrap_or(serde_json::Value::Null),
            )
        }
    });
    let mut payload = match event.format {
        FakeUsageEventFormat::MessageUpdated => {
            let emit_message_updated = event.message_id.is_some() || event.strip_message_identity;
            if emit_message_updated {
                let message_id = if event.strip_message_identity {
                    None
                } else {
                    event.message_id.as_deref()
                };
                if event.split_properties_and_info {
                    let mut properties = serde_json::Map::new();
                    properties.insert("sessionID".to_owned(), serde_json::json!(session_id));
                    if let Some(input) = event.input_tokens {
                        properties
                            .insert("tokens".to_owned(), serde_json::json!({ "input": input }));
                    }
                    let mut info = serde_json::Map::new();
                    if let Some(message_id) = message_id {
                        info.insert("id".to_owned(), serde_json::json!(message_id));
                    }
                    if let Some(output) = event.output_tokens {
                        info.insert("tokens".to_owned(), serde_json::json!({ "output": output }));
                    }
                    if let Some((cost_key, cost)) = cost.clone() {
                        info.insert(cost_key.to_owned(), cost);
                    }
                    properties.insert("info".to_owned(), serde_json::Value::Object(info));
                    serde_json::json!({
                        "type": "message.updated",
                        "properties": serde_json::Value::Object(properties),
                    })
                } else {
                    let mut info = serde_json::Map::new();
                    if let Some(message_id) = message_id {
                        info.insert("id".to_owned(), serde_json::json!(message_id));
                    }
                    if !tokens.is_empty() {
                        info.insert("tokens".to_owned(), serde_json::Value::Object(tokens));
                    }
                    if let Some((cost_key, cost)) = cost {
                        info.insert(cost_key.to_owned(), cost);
                    }
                    serde_json::json!({
                        "type": "message.updated",
                        "properties": {
                            "sessionID": session_id,
                            "info": serde_json::Value::Object(info),
                        }
                    })
                }
            } else {
                session_usage_payload(session_id, tokens, cost.clone())
            }
        }
        FakeUsageEventFormat::SessionSnapshot => session_usage_payload(session_id, tokens, cost),
        FakeUsageEventFormat::StepFinish => {
            let mut part = serde_json::Map::new();
            if let Some(part_id) = event.part_id.as_deref() {
                part.insert("id".to_owned(), serde_json::json!(part_id));
            } else if let Some(message_id) = event.message_id.as_deref() {
                part.insert(
                    "id".to_owned(),
                    serde_json::json!(format!("prt_step_{message_id}")),
                );
            }
            if let Some(message_id) = event.message_id.as_deref() {
                part.insert("messageID".to_owned(), serde_json::json!(message_id));
            }
            part.insert("sessionID".to_owned(), serde_json::json!(session_id));
            part.insert("type".to_owned(), serde_json::json!("step-finish"));
            if event.split_part_and_properties {
                let mut properties = serde_json::Map::new();
                properties.insert("sessionID".to_owned(), serde_json::json!(session_id));
                if let Some(input) = event.input_tokens {
                    part.insert("tokens".to_owned(), serde_json::json!({ "input": input }));
                }
                if let Some(output) = event.output_tokens {
                    properties.insert("tokens".to_owned(), serde_json::json!({ "output": output }));
                }
                if let Some((cost_key, cost)) = cost {
                    properties.insert(cost_key.to_owned(), cost);
                }
                properties.insert("part".to_owned(), serde_json::Value::Object(part));
                serde_json::json!({
                    "type": "message.part.updated",
                    "properties": serde_json::Value::Object(properties),
                })
            } else {
                if !tokens.is_empty() {
                    part.insert("tokens".to_owned(), serde_json::Value::Object(tokens));
                }
                if let Some((cost_key, cost)) = cost {
                    part.insert(cost_key.to_owned(), cost);
                }
                serde_json::json!({
                    "type": "message.part.updated",
                    "properties": {
                        "sessionID": session_id,
                        "part": serde_json::Value::Object(part),
                    }
                })
            }
        }
        FakeUsageEventFormat::SessionStepEnded => {
            let mut data = serde_json::Map::new();
            data.insert("sessionID".to_owned(), serde_json::json!(session_id));
            if event.nested_session_ids {
                if let Some(part_id) = event.part_id.as_deref() {
                    let mut part = serde_json::Map::new();
                    part.insert("id".to_owned(), serde_json::json!(part_id));
                    if let Some(message_id) = event.message_id.as_deref() {
                        part.insert("messageID".to_owned(), serde_json::json!(message_id));
                    }
                    if event.split_nested_session_part_and_data
                        && let Some(input) = event.input_tokens
                    {
                        part.insert("tokens".to_owned(), serde_json::json!({ "input": input }));
                    }
                    data.insert("part".to_owned(), serde_json::Value::Object(part));
                } else if let Some(message_id) = event.message_id.as_deref() {
                    data.insert(
                        "message".to_owned(),
                        serde_json::json!({ "id": message_id }),
                    );
                }
                if let Some(message_id) = event.message_id.as_deref()
                    && event.part_id.is_some()
                {
                    data.insert(
                        "message".to_owned(),
                        serde_json::json!({ "id": message_id }),
                    );
                }
            } else if let Some(message_id) = event.message_id.as_deref() {
                data.insert(
                    "assistantMessageID".to_owned(),
                    serde_json::json!(message_id),
                );
            }
            if event.split_nested_session_part_and_data {
                let mut top_level_tokens = serde_json::Map::new();
                if let Some(output) = event.output_tokens {
                    top_level_tokens.insert("output".to_owned(), serde_json::json!(output));
                }
                if !top_level_tokens.is_empty() {
                    data.insert(
                        "tokens".to_owned(),
                        serde_json::Value::Object(top_level_tokens),
                    );
                }
            } else if !tokens.is_empty() {
                data.insert("tokens".to_owned(), serde_json::Value::Object(tokens));
            }
            if let Some((cost_key, cost)) = cost {
                data.insert(cost_key.to_owned(), cost);
            }
            serde_json::json!({
                "type": "session.step.ended",
                "data": serde_json::Value::Object(data),
            })
        }
    };
    if let Some(event_id) = event.event_id.as_deref()
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("id".to_owned(), serde_json::json!(event_id));
    }
    payload
}

fn session_usage_payload(
    session_id: &str,
    tokens: serde_json::Map<String, serde_json::Value>,
    cost: Option<(&str, serde_json::Value)>,
) -> serde_json::Value {
    let mut data = serde_json::Map::new();
    data.insert("sessionID".to_owned(), serde_json::json!(session_id));
    if !tokens.is_empty() {
        data.insert("tokens".to_owned(), serde_json::Value::Object(tokens));
    }
    if let Some((cost_key, cost)) = cost {
        data.insert(cost_key.to_owned(), cost);
    }
    serde_json::json!({
        "type": "session.usage.updated",
        "data": serde_json::Value::Object(data),
    })
}

async fn send_sse_json(stream: &mut TcpStream, value: &serde_json::Value) -> std::io::Result<()> {
    send_sse_json_with_id(stream, value, None).await
}

async fn send_sse_json_with_id(
    stream: &mut TcpStream,
    value: &serde_json::Value,
    id: Option<&str>,
) -> std::io::Result<()> {
    let payload = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned());
    let frame = match id {
        Some(id) => format!("id: {}\ndata: {payload}\n\n", id.replace(['\r', '\n'], "")),
        None => format!("data: {payload}\n\n"),
    };
    stream.write_all(frame.as_bytes()).await?;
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
