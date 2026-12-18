//! HTTP+SSE `OpenCode` adapter implementation.
//!
//! Endpoints are pinned to the `OpenCode` v2 run surface used by the legacy `AgentAtrium`
//! reference: `GET /api/info` (legacy `/global/health`), `POST /api/session`,
//! `POST /api/session/{id}/agent`, `POST /api/session/{id}/model`,
//! `POST /api/session/{id}/prompt`, `GET /api/session/{id}/message`,
//! `GET /api/session/{id}`, `POST /api/session/{id}/interrupt` and the SSE `GET /event` stream.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use atrium_contracts::worker::{WorkerOpenCodeLive, WorkerOpenCodeLiveSession};
use serde_json::{Map, Value, json};
use tokio::time::Instant as TokioInstant;

use crate::exec::{CancelToken, CommandRunner};

use super::config::{EventMode, OpenCodeConfig, ResolvedConfig, parse_model_ref};
use super::error::{OpenCodeError, OpenCodeResult};
use super::events::{OpenCodeEvent, TerminalSignal, map_event};
use super::http::{self, HttpError, HttpRequest, HttpTimeouts};
use super::process::{ProcessSlot, spawn_managed_process};
use super::redact::Redactor;
use super::runtime::{
    BoxFuture, CompletionSignal, CreateSessionRequest, EventCallback, OpenCodeRuntime,
    PromptRunRequest, PromptRunResult, RuntimeHealth, RuntimeScope, SessionError, SessionInfo,
    SessionOutcome, SessionStats, StreamOptions, StreamOutcome, TranscriptSummary, UsageInfo,
    run_agent_prompt,
};
use super::sse::{SseItem, SseParser};

const JSON_ACCEPT: &str = "application/json";
const SSE_ACCEPT: &str = "text/event-stream";
const MAX_TRANSCRIPT_MESSAGES: usize = 200;
const MAX_SESSION_ID_BYTES: usize = 512;

/// Real `OpenCode` HTTP+SSE adapter.
pub struct OpenCodeClient {
    resolved: ResolvedConfig,
    redactor: Redactor,
    runner: Option<CommandRunner>,
    process_slot: Arc<ProcessSlot>,
}

impl std::fmt::Debug for OpenCodeClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenCodeClient")
            .field("base_url", &self.resolved.config.base_url)
            .field("event_mode", &self.resolved.config.event_mode)
            .field("has_process", &self.resolved.config.process.is_some())
            .finish_non_exhaustive()
    }
}

impl OpenCodeClient {
    /// Builds a validated client. Does not perform network I/O.
    ///
    /// # Errors
    ///
    /// Returns [`OpenCodeError::Config`] for invalid URLs, model references, caps/timeouts or a
    /// missing configured password environment variable.
    pub fn new(config: OpenCodeConfig) -> OpenCodeResult<Self> {
        let resolved = ResolvedConfig::resolve(config)?;
        let redactor = Redactor::new(&resolved.known_secrets);
        Ok(Self {
            resolved,
            redactor,
            runner: None,
            process_slot: Arc::new(ProcessSlot::default()),
        })
    }

    /// Builds a client that can launch/stop a managed `OpenCode` process through `runner` (P2-04).
    ///
    /// # Errors
    ///
    /// Same as [`OpenCodeClient::new`].
    pub fn with_runner(config: OpenCodeConfig, runner: CommandRunner) -> OpenCodeResult<Self> {
        let resolved = ResolvedConfig::resolve(config)?;
        let redactor = Redactor::new(&resolved.known_secrets);
        Ok(Self {
            resolved,
            redactor,
            runner: Some(runner),
            process_slot: Arc::new(ProcessSlot::default()),
        })
    }

    /// Returns the configured base URL (never contains credentials).
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.resolved.config.base_url
    }

    fn max_diag(&self) -> usize {
        self.resolved.config.max_diagnostic_bytes
    }

    fn map_http_error(
        &self,
        operation: &str,
        error: HttpError,
        timeout: Duration,
        stage: &str,
    ) -> OpenCodeError {
        let max_diag = self.max_diag();
        match error {
            HttpError::Connect(message) | HttpError::Io(message) => {
                OpenCodeError::offline(operation, self.redactor.bounded(&message, max_diag))
            }
            HttpError::Timeout => OpenCodeError::timeout(stage, timeout),
            HttpError::Cancelled => OpenCodeError::cancelled(operation),
            HttpError::Protocol(message) => {
                OpenCodeError::protocol(operation, self.redactor.bounded(&message, max_diag))
            }
            HttpError::ResponseTooLarge(limit) => OpenCodeError::protocol(
                operation,
                format!("response exceeded the {limit} byte cap"),
            ),
        }
    }

    async fn request_json(
        &self,
        operation: &str,
        method: &str,
        path: &str,
        body: Option<&Value>,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> OpenCodeResult<(u16, String)> {
        let body_bytes = body.map(serde_json::to_vec).transpose().map_err(|error| {
            OpenCodeError::protocol(operation, format!("request encoding failed: {error}"))
        })?;
        let timeouts = HttpTimeouts {
            connect_timeout: self.resolved.config.connect_timeout.min(timeout),
            io_timeout: timeout,
            max_header_bytes: self.resolved.config.max_header_bytes,
        };
        let request = HttpRequest {
            method,
            path,
            accept: JSON_ACCEPT,
            content_type: body_bytes.as_ref().map(|_| JSON_ACCEPT),
            body: body_bytes.as_deref(),
        };
        let response = http::send(
            &self.resolved.base,
            self.resolved.auth_header.as_deref(),
            &request,
            &timeouts,
            cancel,
        )
        .await
        .map_err(|error| self.map_http_error(operation, error, timeout, "request"))?;
        let status = response.status;
        let body = response
            .read_body(self.resolved.config.max_response_bytes, timeout, cancel)
            .await
            .map_err(|error| self.map_http_error(operation, error, timeout, "response"))?;
        let text = String::from_utf8_lossy(&body).into_owned();
        if !(200..300).contains(&status) {
            let diagnostic = self.redactor.bounded(&text, self.max_diag());
            return Err(OpenCodeError::http_status(operation, status, diagnostic));
        }
        Ok((status, text))
    }

    async fn get_json_value(
        &self,
        operation: &str,
        path: &str,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> OpenCodeResult<Value> {
        let (_, text) = self
            .request_json(operation, "GET", path, None, timeout, cancel)
            .await?;
        if text.trim().is_empty() {
            return Err(OpenCodeError::protocol(
                operation,
                "OpenCode returned an empty response",
            ));
        }
        serde_json::from_str::<Value>(&text).map_err(|_| {
            OpenCodeError::protocol(
                operation,
                self.redactor
                    .bounded("OpenCode returned malformed JSON", self.max_diag()),
            )
        })
    }

    async fn post_json(
        &self,
        operation: &str,
        path: &str,
        body: &Value,
        timeout: Duration,
        cancel: &CancelToken,
    ) -> OpenCodeResult<Option<String>> {
        let (_, text) = self
            .request_json(operation, "POST", path, Some(body), timeout, cancel)
            .await?;
        Ok((!text.trim().is_empty()).then_some(text))
    }

    /// Probes `OpenCode` health/version and checks the pinned version compatibility.
    ///
    /// # Errors
    ///
    /// Offline/transport/protocol errors are infrastructure-shaped; an unsupported version returns
    /// [`OpenCodeError::VersionMismatch`] (also infrastructure-shaped).
    pub async fn health(&self) -> OpenCodeResult<RuntimeHealth> {
        self.health_with_cancel(&CancelToken::new()).await
    }

    async fn health_with_cancel(&self, cancel: &CancelToken) -> OpenCodeResult<RuntimeHealth> {
        let timeout = self.resolved.config.health_timeout;
        let primary = self.resolved.config.health_path.clone();
        let primary_result = self
            .get_json_value("health", &primary, timeout, cancel)
            .await;
        let (health_path, value) = match primary_result {
            Ok(value) => (primary, value),
            Err(OpenCodeError::HttpStatus {
                status: 404 | 405 | 501,
                ..
            }) => {
                let legacy = self.resolved.config.legacy_health_path.clone();
                let value = self
                    .get_json_value("health", &legacy, timeout, cancel)
                    .await?;
                (legacy, value)
            }
            Err(error) => return Err(error),
        };
        let version = extract_version(&value).ok_or_else(|| {
            OpenCodeError::protocol(
                "health",
                "OpenCode health response did not include a version",
            )
        })?;
        let actual = self.redactor.bounded(&version, 128);
        let accepted = self.resolved.config.accepted_versions.clone();
        if !accepted.is_empty() && !version_accepted(&version, &accepted) {
            return Err(OpenCodeError::version_mismatch(accepted, actual));
        }
        Ok(RuntimeHealth {
            version: actual,
            accepted_versions: accepted,
            health_path,
        })
    }

    /// Bounded, read-only live probe of the local `OpenCode` health and active-session surface.
    ///
    /// Never launches a process, never mutates a session and never includes raw transport errors.
    pub async fn probe_live(&self) -> WorkerOpenCodeLive {
        let at = crate::protocol::timestamp_now();
        let cancel = CancelToken::new();
        let health_timeout = self.resolved.config.health_timeout;
        let health = match self.health_with_cancel(&cancel).await {
            Ok(health) => health,
            Err(_) => {
                return WorkerOpenCodeLive {
                    online: false,
                    version: None,
                    message: "OpenCode health probe failed.".to_owned(),
                    sessions: Vec::new(),
                    probed_at: at,
                };
            }
        };
        let version = Some(self.redactor.bounded(&health.version, 64));
        let query_timeout = health_timeout.min(Duration::from_secs(2));
        let value = match self
            .get_json_value(
                "active sessions",
                "/api/session/active",
                query_timeout,
                &cancel,
            )
            .await
        {
            Ok(value) => value,
            Err(_) => {
                return WorkerOpenCodeLive {
                    online: false,
                    version,
                    message: "OpenCode active-session query failed.".to_owned(),
                    sessions: Vec::new(),
                    probed_at: at,
                };
            }
        };
        WorkerOpenCodeLive {
            online: true,
            version,
            message: "OpenCode API reachable.".to_owned(),
            sessions: parse_active_sessions(&value, &self.redactor),
            probed_at: at,
        }
    }

    /// Creates a session, then selects the agent and model when configured/requested.
    ///
    /// # Errors
    ///
    /// Returns a typed error for invalid requests, transport failures or `OpenCode` protocol errors.
    #[allow(clippy::too_many_lines)]
    pub async fn create_session(
        &self,
        request: &CreateSessionRequest,
        cancel: &CancelToken,
    ) -> OpenCodeResult<SessionInfo> {
        let title = request.title.trim();
        if title.is_empty() {
            return Err(OpenCodeError::config("session title must not be empty"));
        }
        let directory = request
            .working_directory
            .to_str()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| OpenCodeError::config("working directory must be valid UTF-8"))?;
        let timeout = self.resolved.config.request_timeout;
        let payload = json!({
            "location": { "directory": directory },
            "title": title,
        });
        let response = self
            .post_json("create session", "/api/session", &payload, timeout, cancel)
            .await?
            .ok_or_else(|| {
                OpenCodeError::protocol("create session", "OpenCode returned an empty response")
            })?;
        let root: Value = serde_json::from_str(&response).map_err(|_| {
            OpenCodeError::protocol("create session", "OpenCode returned malformed JSON")
        })?;
        let data = data_object(&root).ok_or_else(|| {
            OpenCodeError::protocol("create session", "response did not contain a data object")
        })?;
        let id = data
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                OpenCodeError::protocol("create session", "response did not contain a session id")
            })?;
        let id = validate_session_id(id)?;
        let directory = data
            .get("location")
            .and_then(Value::as_object)
            .and_then(|location| location.get("directory"))
            .and_then(Value::as_str)
            .or_else(|| data.get("directory").and_then(Value::as_str))
            .map(|value| self.redactor.bounded(value, 1024));
        let title = data.get("title").and_then(Value::as_str).map_or_else(
            || self.redactor.bounded(title, 256),
            |value| self.redactor.bounded(value, 256),
        );
        let session = SessionInfo {
            id: id.clone(),
            directory,
            title: Some(title),
        };

        let agent = request
            .agent
            .as_deref()
            .or(self.resolved.config.agent.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let model = request
            .model
            .as_deref()
            .or(self.resolved.config.model.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if let Some(agent) = agent {
            let path = format!("/api/session/{}/agent", encode_path_segment(&id));
            if let Err(error) = self
                .post_json(
                    "set agent",
                    &path,
                    &json!({ "agent": agent }),
                    timeout,
                    cancel,
                )
                .await
            {
                self.abort_best_effort(&id).await;
                return Err(error);
            }
        }
        if let Some(model) = model {
            let model_ref = match parse_model_ref(model) {
                Ok(model_ref) => model_ref,
                Err(error) => {
                    self.abort_best_effort(&id).await;
                    return Err(error);
                }
            };
            let mut model_payload = Map::new();
            model_payload.insert("id".to_owned(), Value::String(model_ref.id));
            model_payload.insert(
                "providerID".to_owned(),
                Value::String(model_ref.provider_id),
            );
            if let Some(variant) = model_ref.variant {
                model_payload.insert("variant".to_owned(), Value::String(variant));
            }
            let path = format!("/api/session/{}/model", encode_path_segment(&id));
            if let Err(error) = self
                .post_json(
                    "set model",
                    &path,
                    &json!({ "model": Value::Object(model_payload) }),
                    timeout,
                    cancel,
                )
                .await
            {
                self.abort_best_effort(&id).await;
                return Err(error);
            }
        }
        Ok(session)
    }

    /// Sends a prompt to an existing session (queues; wait via [`Self::stream_until_complete`]).
    ///
    /// # Errors
    ///
    /// Returns a typed error; the prompt text is never echoed in error messages.
    pub async fn send_prompt(
        &self,
        session_id: &str,
        prompt: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let session_id = validate_session_id(session_id)?;
        if prompt.trim().is_empty() {
            return Err(OpenCodeError::config("prompt must not be empty"));
        }
        let path = format!("/api/session/{}/prompt", encode_path_segment(&session_id));
        self.post_json(
            "prompt",
            &path,
            &json!({ "text": prompt }),
            self.resolved.config.request_timeout,
            cancel,
        )
        .await
        .map(|_| ())
    }

    /// Aborts/interrupts the session; `404`/`409` are tolerated as already idle/gone.
    ///
    /// # Errors
    ///
    /// Returns a typed error for transport failures or unexpected statuses.
    pub async fn abort_session(
        &self,
        session_id: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<()> {
        let session_id = validate_session_id(session_id)?;
        let path = format!(
            "/api/session/{}/interrupt",
            encode_path_segment(&session_id)
        );
        match self
            .request_json(
                "abort session",
                "POST",
                &path,
                None,
                self.resolved.config.request_timeout,
                cancel,
            )
            .await
        {
            Ok(_)
            | Err(OpenCodeError::HttpStatus {
                status: 404 | 409, ..
            }) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn abort_best_effort(&self, session_id: &str) {
        let cancel = CancelToken::new();
        let _ = self.abort_session(session_id, &cancel).await;
    }

    /// Reads and summarizes the session transcript (`GET /api/session/{id}/message`).
    ///
    /// # Errors
    ///
    /// Returns typed transport/protocol errors; malformed message entries are tolerated.
    pub async fn fetch_transcript(
        &self,
        session_id: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<TranscriptSummary> {
        let session_id = validate_session_id(session_id)?;
        let path = format!(
            "/api/session/{}/message?order=asc&limit=100",
            encode_path_segment(&session_id)
        );
        let value = self
            .get_json_value(
                "get messages",
                &path,
                self.resolved.config.request_timeout,
                cancel,
            )
            .await?;
        let Some(data) = value.get("data").and_then(Value::as_array) else {
            return Err(OpenCodeError::protocol(
                "get messages",
                "response did not contain a data array",
            ));
        };
        let mut summary: Option<String> = None;
        let mut outcome: Option<SessionOutcome> = None;
        let mut error: Option<SessionError> = None;
        let mut message_count = 0usize;
        for item in data.iter().take(MAX_TRANSCRIPT_MESSAGES) {
            let Some(object) = item.as_object() else {
                continue;
            };
            message_count += 1;
            let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
            match kind {
                "assistant" => {
                    let text = extract_assistant_text(object);
                    if !text.trim().is_empty() {
                        summary = Some(self.redactor.bounded(&text, self.max_diag()));
                    }
                }
                "idle" => {
                    if let Some(outcome_text) = object.get("outcome").and_then(Value::as_str) {
                        outcome = Some(parse_outcome(outcome_text)?);
                    }
                    error =
                        parse_message_error(object.get("error"), &self.redactor, self.max_diag());
                }
                _ => {}
            }
        }
        Ok(TranscriptSummary {
            summary: summary.unwrap_or_default(),
            outcome,
            error,
            message_count,
        })
    }

    /// Reads session stats/cost/token/outcome from `GET /api/session/{id}`.
    ///
    /// Missing fields remain `None`; invalid JSON/protocol shapes return typed protocol errors.
    ///
    /// # Errors
    ///
    /// Returns typed transport/protocol errors or a configuration-independent adapter error.
    pub async fn get_stats(
        &self,
        session_id: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<SessionStats> {
        let session_id = validate_session_id(session_id)?;
        let path = format!("/api/session/{}", encode_path_segment(&session_id));
        let value = self
            .get_json_value(
                "get stats",
                &path,
                self.resolved.config.request_timeout,
                cancel,
            )
            .await?;
        let data = data_object(&value).ok_or_else(|| {
            OpenCodeError::protocol("get stats", "response did not contain a data object")
        })?;
        if let Some(reported_id) = data.get("id").and_then(Value::as_str) {
            let reported_id = validate_session_id(reported_id)?;
            if reported_id != session_id {
                return Err(OpenCodeError::protocol(
                    "get stats",
                    "session response id did not match the requested session",
                ));
            }
        }
        let usage = parse_usage_info(data);
        let model = parse_model(data, &self.redactor, self.max_diag());
        let outcome = data
            .get("outcome")
            .and_then(Value::as_str)
            .map(parse_outcome)
            .transpose()?;
        let duration_ms = parse_duration_ms(data);
        Ok(SessionStats {
            session_id,
            model,
            usage,
            outcome,
            duration_ms,
        })
    }

    /// Consumes the `OpenCode` SSE stream (or polls when [`EventMode::Poll`] is configured) until the
    /// expected session becomes idle, errors, times out or is cancelled.
    ///
    /// Events are mapped to bounded, redacted [`OpenCodeEvent`] values and passed to `on_event`.
    /// At most `config.max_events` events are emitted; excess events set
    /// `events_truncated = true`. Malformed JSON/oversized/unknown events never fail the stream.
    ///
    /// # Errors
    ///
    /// Returns infrastructure-shaped typed errors for offline/transport/protocol failures,
    /// timeouts or cancellation. Session agent errors are returned as `Ok(StreamOutcome)` with
    /// [`CompletionSignal::Error`] so callers can inspect the failed session.
    pub async fn stream_until_complete(
        &self,
        session_id: &str,
        options: &StreamOptions,
        cancel: &CancelToken,
        on_event: &mut (dyn FnMut(&OpenCodeEvent) + Send),
    ) -> OpenCodeResult<StreamOutcome> {
        let session_id = validate_session_id(session_id)?;
        let started = Instant::now();
        let overall = options
            .timeout
            .unwrap_or(self.resolved.config.prompt_timeout);
        let deadline = TokioInstant::now()
            .checked_add(overall)
            .unwrap_or_else(TokioInstant::now);
        if self.resolved.config.event_mode == EventMode::Poll {
            return self
                .poll_until_complete(&session_id, started, deadline, overall, cancel, on_event)
                .await;
        }
        self.stream_sse_until_complete(
            &session_id,
            started,
            deadline,
            overall,
            options,
            cancel,
            on_event,
        )
        .await
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    async fn stream_sse_until_complete(
        &self,
        session_id: &str,
        started: Instant,
        deadline: TokioInstant,
        overall: Duration,
        options: &StreamOptions,
        cancel: &CancelToken,
        on_event: &mut (dyn FnMut(&OpenCodeEvent) + Send),
    ) -> OpenCodeResult<StreamOutcome> {
        let idle_timeout = options
            .idle_timeout
            .unwrap_or(self.resolved.config.stream_idle_timeout);
        let mut events_seen = 0u64;
        let mut events_emitted = 0u64;
        let mut skipped_events = 0u64;
        let mut events_truncated = false;
        let mut reconnects = 0usize;
        let mut using_legacy_event_path = false;
        loop {
            if cancel.is_cancelled() {
                return Err(OpenCodeError::cancelled("event stream"));
            }
            let remaining = deadline.saturating_duration_since(TokioInstant::now());
            if remaining.is_zero() {
                return Err(OpenCodeError::timeout("wait", overall));
            }
            let timeouts = HttpTimeouts {
                connect_timeout: self.resolved.config.connect_timeout.min(remaining),
                io_timeout: self.resolved.config.request_timeout.min(remaining),
                max_header_bytes: self.resolved.config.max_header_bytes,
            };
            let event_path = if using_legacy_event_path {
                &self.resolved.config.legacy_event_path
            } else {
                &self.resolved.config.event_path
            };
            let request = HttpRequest {
                method: "GET",
                path: event_path.as_str(),
                accept: SSE_ACCEPT,
                content_type: None,
                body: None,
            };
            let response = http::send(
                &self.resolved.base,
                self.resolved.auth_header.as_deref(),
                &request,
                &timeouts,
                cancel,
            )
            .await
            .map_err(|error| self.map_http_error("event stream", error, overall, "event stream"))?;
            let status = response.status;
            if matches!(status, 404 | 405 | 501)
                && !using_legacy_event_path
                && self.resolved.config.legacy_event_path != self.resolved.config.event_path
            {
                let _ = response
                    .read_body(
                        self.resolved.config.max_response_bytes.min(64 * 1024),
                        timeouts.io_timeout,
                        cancel,
                    )
                    .await;
                using_legacy_event_path = true;
                continue;
            }
            if !(200..300).contains(&status) {
                let body = match response
                    .read_body(
                        self.resolved.config.max_response_bytes.min(64 * 1024),
                        timeouts.io_timeout,
                        cancel,
                    )
                    .await
                {
                    Ok(body) => String::from_utf8_lossy(&body).into_owned(),
                    Err(_) => String::new(),
                };
                let diagnostic = self.redactor.bounded(&body, self.max_diag());
                return Err(OpenCodeError::http_status(
                    "event stream",
                    status,
                    diagnostic,
                ));
            }
            let mut stream = response.into_stream();
            let mut parser = SseParser::new(self.resolved.config.max_event_bytes);

            loop {
                if cancel.is_cancelled() {
                    return Err(OpenCodeError::cancelled("event stream"));
                }
                let remaining = deadline.saturating_duration_since(TokioInstant::now());
                if remaining.is_zero() {
                    return Err(OpenCodeError::timeout("wait", overall));
                }
                let read_timeout = idle_timeout.min(remaining);
                let chunk = match stream
                    .next_chunk_with_timeout(8192, read_timeout, cancel)
                    .await
                {
                    Ok(Some(chunk)) => chunk,
                    Ok(None) => {
                        parser.finish();
                        if reconnects >= self.resolved.config.stream_max_reconnects {
                            return Err(OpenCodeError::offline(
                                "event stream",
                                "event stream closed before the session completed",
                            ));
                        }
                        reconnects += 1;
                        let delay = self.resolved.config.stream_reconnect_delay;
                        let wait =
                            delay.min(deadline.saturating_duration_since(TokioInstant::now()));
                        if !wait.is_zero() {
                            tokio::select! {
                                biased;
                                () = wait_cancelled(cancel) => {
                                    return Err(OpenCodeError::cancelled("event stream"));
                                }
                                () = tokio::time::sleep(wait) => {}
                            }
                        }
                        break;
                    }
                    Err(HttpError::Cancelled) => {
                        return Err(OpenCodeError::cancelled("event stream"));
                    }
                    Err(HttpError::Timeout) => {
                        if deadline
                            .saturating_duration_since(TokioInstant::now())
                            .is_zero()
                        {
                            return Err(OpenCodeError::timeout("wait", overall));
                        }
                        return Err(OpenCodeError::timeout("event stream", read_timeout));
                    }
                    Err(error) => {
                        return Err(self.map_http_error(
                            "event stream",
                            error,
                            read_timeout,
                            "event stream",
                        ));
                    }
                };
                for item in parser.push(&chunk) {
                    match item {
                        SseItem::Skipped { .. } => {
                            skipped_events = skipped_events.saturating_add(1);
                        }
                        SseItem::Event(event) => {
                            let explicit_type =
                                event.explicit_event.then_some(event.event.as_str());
                            let mapped = map_event(
                                explicit_type,
                                &event.data,
                                Some(session_id),
                                &self.redactor,
                                self.resolved.config.max_event_text_bytes,
                            );
                            let Some(mapped) = mapped else {
                                skipped_events = skipped_events.saturating_add(1);
                                continue;
                            };
                            events_seen = events_seen.saturating_add(1);
                            let terminal = mapped.terminal;
                            if events_emitted
                                < u64::try_from(self.resolved.config.max_events).unwrap_or(u64::MAX)
                            {
                                on_event(&mapped.event);
                                events_emitted = events_emitted.saturating_add(1);
                            } else {
                                events_truncated = true;
                            }
                            if let Some(terminal) = terminal {
                                let completion = match terminal {
                                    TerminalSignal::Idle => CompletionSignal::Idle,
                                    TerminalSignal::Error { code, message } => {
                                        CompletionSignal::Error { code, message }
                                    }
                                    TerminalSignal::Deleted => CompletionSignal::Error {
                                        code: Some("session_deleted".to_owned()),
                                        message: "OpenCode session was deleted".to_owned(),
                                    },
                                };
                                return Ok(StreamOutcome {
                                    completion,
                                    events_seen,
                                    events_emitted,
                                    skipped_events,
                                    events_truncated,
                                    duration_ms: elapsed_ms(started),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    async fn poll_until_complete(
        &self,
        session_id: &str,
        started: Instant,
        deadline: TokioInstant,
        overall: Duration,
        cancel: &CancelToken,
        on_event: &mut (dyn FnMut(&OpenCodeEvent) + Send),
    ) -> OpenCodeResult<StreamOutcome> {
        let path = format!("/api/session/{}", encode_path_segment(session_id));
        loop {
            if cancel.is_cancelled() {
                return Err(OpenCodeError::cancelled("wait"));
            }
            let remaining = deadline.saturating_duration_since(TokioInstant::now());
            if remaining.is_zero() {
                return Err(OpenCodeError::timeout("wait", overall));
            }
            let value = self
                .get_json_value(
                    "get stats",
                    &path,
                    self.resolved.config.request_timeout.min(remaining),
                    cancel,
                )
                .await?;
            if let Some(data) = data_object(&value) {
                let status = read_session_status(data);
                let outcome = data.get("outcome").and_then(Value::as_str);
                if outcome.is_some()
                    || status
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case("idle"))
                {
                    let event = OpenCodeEvent {
                        kind: super::events::OpenCodeEventKind::Idle,
                        event_type: "session.idle".to_owned(),
                        session_id: Some(session_id.to_owned()),
                        text: None,
                        tool_name: None,
                        tool_status: status,
                        message_id: None,
                        input_tokens: None,
                        output_tokens: None,
                        cost_micros: None,
                        error_code: None,
                        truncated: false,
                    };
                    on_event(&event);
                    return Ok(StreamOutcome {
                        completion: CompletionSignal::Idle,
                        events_seen: 1,
                        events_emitted: 1,
                        skipped_events: 0,
                        events_truncated: false,
                        duration_ms: elapsed_ms(started),
                    });
                }
                if status.as_deref().is_some_and(|s| {
                    s.eq_ignore_ascii_case("error") || s.eq_ignore_ascii_case("failed")
                }) {
                    return Ok(StreamOutcome {
                        completion: CompletionSignal::Error {
                            code: None,
                            message: "OpenCode session reported a failed status".to_owned(),
                        },
                        events_seen: 1,
                        events_emitted: 0,
                        skipped_events: 0,
                        events_truncated: false,
                        duration_ms: elapsed_ms(started),
                    });
                }
            }
            let wait = self
                .resolved
                .config
                .poll_interval
                .min(deadline.saturating_duration_since(TokioInstant::now()));
            if wait.is_zero() {
                return Err(OpenCodeError::timeout("wait", overall));
            }
            tokio::select! {
                biased;
                () = wait_cancelled(cancel) => return Err(OpenCodeError::cancelled("wait")),
                () = tokio::time::sleep(wait) => {}
            }
        }
    }

    /// Runs one prompt end to end: create session, send prompt, stream, inspect transcript, stats.
    ///
    /// Cancellation/timeout/stream failures attempt a best-effort abort before returning the typed
    /// error. Agent failures (`session.error`/failed outcome) return [`OpenCodeError::AgentFailed`].
    ///
    /// # Errors
    ///
    /// Returns the typed adapter error classified by the shared core failure rules.
    pub async fn run_prompt(
        &self,
        request: &PromptRunRequest,
        cancel: CancelToken,
        on_event: EventCallback<'_>,
    ) -> OpenCodeResult<PromptRunResult> {
        run_agent_prompt(self, request, cancel, on_event).await
    }

    /// Starts the runtime: launches a managed process when configured, then performs the health
    /// and version check (polls until ready or startup timeout).
    ///
    /// # Errors
    ///
    /// Returns a typed configuration/offline/timeout/version error.
    pub async fn start_runtime(&self, scope: RuntimeScope) -> OpenCodeResult<RuntimeHealth> {
        let process_config = self.resolved.config.process.clone();
        if let Some(process) = process_config {
            let runner = self.runner.as_ref().ok_or_else(|| {
                OpenCodeError::config(
                    "process launch is configured but no P2-04 CommandRunner was supplied",
                )
            })?;
            let mut guard = self.process_slot.mutex().lock().await;
            if let Some(existing) = guard.take() {
                existing.stop().await;
            }
            if scope.run_root.is_none() {
                return Err(OpenCodeError::config(
                    "process launch requires a run-scoped root directory",
                ));
            }
            let managed = spawn_managed_process(runner, &self.resolved.config, &process, &scope)?;
            *guard = Some(managed);
            drop(guard);
            // Give an immediate spawn/executable failure a chance to surface before probing health.
            tokio::time::sleep(Duration::from_millis(5)).await;
            let startup_deadline = TokioInstant::now()
                .checked_add(process.startup_timeout)
                .unwrap_or_else(TokioInstant::now);
            loop {
                let exited = {
                    let mut guard = self.process_slot.mutex().lock().await;
                    if guard
                        .as_ref()
                        .is_some_and(super::process::ManagedProcess::has_exited)
                    {
                        guard.take()
                    } else {
                        None
                    }
                };
                if let Some(managed) = exited {
                    let diagnostic = managed.early_exit_diagnostic().await;
                    return Err(OpenCodeError::offline(
                        "start runtime",
                        self.redactor.bounded(&diagnostic, self.max_diag()),
                    ));
                }
                match self.health().await {
                    Ok(health) => return Ok(health),
                    Err(error) if startup_health_error_is_retryable(&error) => {
                        if TokioInstant::now() >= startup_deadline {
                            let _ = self.stop_runtime().await;
                            return Err(OpenCodeError::timeout("startup", process.startup_timeout));
                        }
                        let remaining =
                            startup_deadline.saturating_duration_since(TokioInstant::now());
                        let wait = process.startup_poll_interval.min(remaining);
                        if wait.is_zero() {
                            return Err(OpenCodeError::timeout("startup", process.startup_timeout));
                        }
                        tokio::time::sleep(wait).await;
                    }
                    Err(error) => {
                        let _ = self.stop_runtime().await;
                        return Err(error);
                    }
                }
            }
        }
        self.health().await
    }

    /// Stops a managed `OpenCode` process (cancels its process group via P2-04) and clears it.
    ///
    /// # Errors
    ///
    /// Always returns `Ok(())`; process cleanup is best effort and idempotent.
    pub async fn stop_runtime(&self) -> OpenCodeResult<()> {
        let managed = self.process_slot.mutex().lock().await.take();
        if let Some(managed) = managed {
            managed.stop().await;
        }
        Ok(())
    }

    fn runtime_process_stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        Box::pin(async move { self.stop_runtime().await })
    }
}

impl OpenCodeRuntime for OpenCodeClient {
    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>> {
        Box::pin(async move { self.start_runtime(scope).await })
    }

    fn create_session(
        &self,
        request: CreateSessionRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, OpenCodeResult<SessionInfo>> {
        Box::pin(async move { OpenCodeClient::create_session(self, &request, &cancel).await })
    }

    fn prompt<'a>(
        &'a self,
        session_id: &'a str,
        prompt: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<()>> {
        Box::pin(async move { self.send_prompt(session_id, prompt, &cancel).await })
    }

    fn stream<'a>(
        &'a self,
        session_id: &'a str,
        options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>> {
        Box::pin(async move {
            self.stream_until_complete(session_id, &options, &cancel, on_event)
                .await
        })
    }

    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        Box::pin(async move {
            let cancel = CancelToken::new();
            self.abort_session(session_id, &cancel).await
        })
    }

    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>> {
        Box::pin(async move { self.fetch_transcript(session_id, &cancel).await })
    }

    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>> {
        Box::pin(async move { self.get_stats(session_id, &cancel).await })
    }

    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        self.runtime_process_stop()
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn data_object(value: &Value) -> Option<&Map<String, Value>> {
    if let Some(data) = value.get("data").and_then(Value::as_object) {
        return Some(data);
    }
    value.as_object().filter(|object| {
        object.contains_key("id")
            || object.contains_key("outcome")
            || object.contains_key("tokens")
            || object.contains_key("cost")
    })
}

fn validate_session_id(value: &str) -> OpenCodeResult<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_SESSION_ID_BYTES
        || trimmed.chars().any(char::is_control)
    {
        return Err(OpenCodeError::protocol(
            "session",
            "invalid OpenCode session id",
        ));
    }
    Ok(trimmed.to_owned())
}

fn encode_path_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn parse_active_sessions(value: &Value, redactor: &Redactor) -> Vec<WorkerOpenCodeLiveSession> {
    const MAX_SESSIONS: usize = 16;
    const MAX_ID_CHARS: usize = 128;
    const MAX_LABEL_CHARS: usize = 200;
    let Some(data) = value.get("data") else {
        return Vec::new();
    };
    let mut sessions = Vec::new();
    if let Some(map) = data.as_object() {
        for (id, entry) in map {
            if sessions.len() >= MAX_SESSIONS {
                break;
            }
            let session_id = redactor.bounded(id.trim(), MAX_ID_CHARS);
            if session_id.is_empty() {
                continue;
            }
            let status = entry
                .get("type")
                .or_else(|| entry.get("status"))
                .and_then(Value::as_str)
                .map(|value| redactor.bounded(value.trim(), MAX_LABEL_CHARS))
                .filter(|value| !value.is_empty());
            let title = entry
                .get("title")
                .and_then(Value::as_str)
                .map(|value| redactor.bounded(value.trim(), MAX_LABEL_CHARS))
                .filter(|value| !value.is_empty());
            sessions.push(WorkerOpenCodeLiveSession {
                session_id,
                status,
                title,
            });
        }
    } else if let Some(items) = data.as_array() {
        for item in items {
            if sessions.len() >= MAX_SESSIONS {
                break;
            }
            let Some(id) = item
                .get("id")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            let session_id = redactor.bounded(id.trim(), MAX_ID_CHARS);
            if session_id.is_empty() {
                continue;
            }
            let status = item
                .get("type")
                .or_else(|| item.get("status"))
                .and_then(Value::as_str)
                .map(|value| redactor.bounded(value.trim(), MAX_LABEL_CHARS))
                .filter(|value| !value.is_empty());
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .map(|value| redactor.bounded(value.trim(), MAX_LABEL_CHARS))
                .filter(|value| !value.is_empty());
            sessions.push(WorkerOpenCodeLiveSession {
                session_id,
                status,
                title,
            });
        }
    }
    sessions
}

fn extract_version(value: &Value) -> Option<String> {
    for candidate in [
        value.get("version"),
        value.get("data").and_then(|data| data.get("version")),
        value
            .get("data")
            .and_then(|data| data.get("info"))
            .and_then(|info| info.get("version")),
        value
            .get("data")
            .and_then(|data| data.get("data"))
            .and_then(|inner| inner.get("version")),
        value.get("info").and_then(|info| info.get("version")),
    ] {
        if let Some(version) = candidate.and_then(Value::as_str)
            && !version.trim().is_empty()
        {
            return Some(version.trim().to_owned());
        }
    }
    None
}

fn version_accepted(version: &str, accepted: &[String]) -> bool {
    let version = version.trim();
    accepted.iter().any(|expected| {
        let expected = expected.trim();
        if expected.is_empty() {
            return false;
        }
        version == expected
            || version.strip_prefix(expected).is_some_and(|rest| {
                rest.starts_with('.') || rest.starts_with('-') || rest.starts_with('+')
            })
    })
}

fn parse_outcome(value: &str) -> OpenCodeResult<SessionOutcome> {
    match value.trim() {
        "succeeded" => Ok(SessionOutcome::Succeeded),
        "failed" => Ok(SessionOutcome::Failed),
        "interrupted" => Ok(SessionOutcome::Interrupted),
        _ => Err(OpenCodeError::protocol(
            "session",
            "OpenCode reported an unknown session outcome",
        )),
    }
}

fn extract_assistant_text(object: &Map<String, Value>) -> String {
    let mut texts = Vec::new();
    if let Some(parts) = object.get("content").and_then(Value::as_array) {
        for part in parts {
            if part.get("type").and_then(Value::as_str) == Some("text")
                && let Some(text) = part.get("text").and_then(Value::as_str)
                && !text.is_empty()
            {
                texts.push(text.to_owned());
            }
        }
    }
    if texts.is_empty()
        && let Some(text) = object.get("text").and_then(Value::as_str)
        && !text.is_empty()
    {
        texts.push(text.to_owned());
    }
    texts.join("\n")
}

fn parse_message_error(
    value: Option<&Value>,
    redactor: &Redactor,
    max_bytes: usize,
) -> Option<SessionError> {
    let value = value?;
    if value.is_null() {
        return None;
    }
    let error = value.as_object()?;
    let code = error
        .get("type")
        .or_else(|| error.get("code"))
        .or_else(|| error.get("name"))
        .and_then(Value::as_str)
        .map(|code| redactor.bounded(code, 128));
    let message = error
        .get("message")
        .or_else(|| error.get("detail"))
        .and_then(Value::as_str)
        .map_or_else(
            || "OpenCode session reported an error".to_owned(),
            |message| redactor.bounded(message, max_bytes),
        );
    Some(SessionError { code, message })
}

fn parse_usage_info(data: &Map<String, Value>) -> UsageInfo {
    let usage = data.get("usage").and_then(Value::as_object).unwrap_or(data);
    let tokens = usage
        .get("tokens")
        .or_else(|| data.get("tokens"))
        .and_then(Value::as_object);
    let cache = tokens
        .and_then(|tokens| tokens.get("cache"))
        .and_then(Value::as_object);
    let input_tokens = tokens
        .and_then(|tokens| tokens.get("input"))
        .and_then(Value::as_u64)
        .or_else(|| usage.get("input_tokens").and_then(Value::as_u64))
        .or_else(|| data.get("input_tokens").and_then(Value::as_u64));
    let output_tokens = tokens
        .and_then(|tokens| tokens.get("output"))
        .and_then(Value::as_u64)
        .or_else(|| usage.get("output_tokens").and_then(Value::as_u64))
        .or_else(|| data.get("output_tokens").and_then(Value::as_u64));
    let reasoning_tokens = tokens
        .and_then(|tokens| tokens.get("reasoning"))
        .and_then(Value::as_u64);
    let cache_read_tokens = cache
        .and_then(|cache| cache.get("read"))
        .and_then(Value::as_u64);
    let cache_write_tokens = cache
        .and_then(|cache| cache.get("write"))
        .and_then(Value::as_u64);
    let cost_micros = usage
        .get("cost")
        .or_else(|| data.get("cost"))
        .and_then(super::events::cost_to_micros);
    UsageInfo {
        input_tokens,
        output_tokens,
        reasoning_tokens,
        cache_read_tokens,
        cache_write_tokens,
        cost_micros,
    }
}

fn parse_model(data: &Map<String, Value>, redactor: &Redactor, max_bytes: usize) -> Option<String> {
    if let Some(model) = data.get("model") {
        if let Some(text) = model.as_str() {
            return Some(redactor.bounded(text, max_bytes));
        }
        if let Some(object) = model.as_object() {
            let id = object.get("id").and_then(Value::as_str);
            let provider = object
                .get("providerID")
                .or_else(|| object.get("providerId"))
                .or_else(|| object.get("provider"))
                .and_then(Value::as_str);
            let combined = match (provider, id) {
                (Some(provider), Some(id)) if !provider.is_empty() && !id.is_empty() => {
                    format!("{provider}/{id}")
                }
                (_, Some(id)) if !id.is_empty() => id.to_owned(),
                _ => return None,
            };
            return Some(redactor.bounded(&combined, max_bytes));
        }
    }
    data.get("modelID")
        .or_else(|| data.get("modelId"))
        .or_else(|| data.get("model_id"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(|value| redactor.bounded(value, max_bytes))
}

fn parse_duration_ms(data: &Map<String, Value>) -> Option<u64> {
    if let Some(duration) = data.get("duration_ms").and_then(Value::as_u64) {
        return Some(duration);
    }
    let time = data.get("time").and_then(Value::as_object)?;
    let created = time.get("created").and_then(Value::as_i64)?;
    let updated = time.get("updated").and_then(Value::as_i64)?;
    if created < 0 || updated < created {
        return None;
    }
    u64::try_from(updated - created).ok()
}

fn read_session_status(data: &Map<String, Value>) -> Option<String> {
    if let Some(status) = data.get("status") {
        if let Some(text) = status.as_str() {
            return Some(text.to_owned());
        }
        if let Some(object) = status.as_object() {
            if let Some(text) = object.get("type").and_then(Value::as_str) {
                return Some(text.to_owned());
            }
            if let Some(text) = object.get("status").and_then(Value::as_str) {
                return Some(text.to_owned());
            }
        }
    }
    None
}

async fn wait_cancelled(cancel: &CancelToken) {
    if cancel.is_cancelled() {
        return;
    }
    loop {
        tokio::time::sleep(Duration::from_millis(10)).await;
        if cancel.is_cancelled() {
            return;
        }
    }
}

fn startup_health_error_is_retryable(error: &OpenCodeError) -> bool {
    matches!(error, OpenCodeError::Offline { .. })
        || matches!(
            error,
            OpenCodeError::HttpStatus { status, .. }
                if *status == 408 || *status == 429 || (500..=599).contains(status)
        )
}

#[cfg(test)]
mod tests {
    use super::startup_health_error_is_retryable;
    use crate::opencode::OpenCodeError;

    #[test]
    fn startup_health_retries_only_transient_offline_and_http_statuses() {
        for status in [408, 429, 500, 502, 503, 504] {
            assert!(
                startup_health_error_is_retryable(&OpenCodeError::http_status(
                    "health",
                    status,
                    "temporary"
                )),
                "HTTP {status} should be retried during startup"
            );
        }
        for status in [400, 401, 403, 404, 405] {
            assert!(
                !startup_health_error_is_retryable(&OpenCodeError::http_status(
                    "health",
                    status,
                    "permanent"
                )),
                "HTTP {status} should fail startup immediately"
            );
        }
        assert!(startup_health_error_is_retryable(&OpenCodeError::offline(
            "health", "starting"
        )));
        assert!(!startup_health_error_is_retryable(
            &OpenCodeError::protocol("health", "malformed")
        ));
    }
}
