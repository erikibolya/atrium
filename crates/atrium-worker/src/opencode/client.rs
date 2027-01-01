//! HTTP+SSE `OpenCode` adapter implementation.
//!
//! Endpoints are pinned to the `OpenCode` v2 run surface used by the legacy `AgentAtrium`
//! reference: `GET /api/info` (legacy `/global/health`), `POST /api/session`,
//! `POST /api/session/{id}/agent`, `POST /api/session/{id}/model`,
//! `POST /api/session/{id}/prompt`, `GET /api/session/{id}/message`,
//! `GET /api/session/{id}`, `POST /api/session/{id}/interrupt` and the SSE `GET /event` stream.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use atrium_contracts::worker::{WorkerOpenCodeLive, WorkerOpenCodeLiveSession};
use serde_json::{Map, Value, json};
use tokio::time::Instant as TokioInstant;

use crate::exec::{CancelToken, CommandRunner};

use super::config::{
    EventMode, OpenCodeConfig, ResolvedConfig, is_credential_model_validation_error,
    normalize_reported_model, parse_model_ref, validate_model_ref,
};
use super::error::{OpenCodeError, OpenCodeResult};
use super::events::{OpenCodeEvent, TerminalSignal, map_event_with_transport_id};
use super::http::{self, HttpError, HttpRequest, HttpTimeouts};
use super::process::{ProcessSlot, spawn_managed_process};
use super::redact::Redactor;
use super::runtime::{
    BoxFuture, CompletionSignal, CreateSessionRequest, EventCallback, OpenCodeRuntime,
    PromptRunRequest, PromptRunResult, RuntimeHealth, RuntimeScope, SessionError, SessionInfo,
    SessionOutcome, SessionStats, StreamOptions, StreamOutcome, StreamUsage, TranscriptSummary,
    UsageInfo, run_agent_prompt,
};
use super::sse::{SseItem, SseParser};

mod agents;
#[path = "capture.rs"]
mod capture;
pub(crate) mod openai;
mod reviewer;

const JSON_ACCEPT: &str = "application/json";
const SSE_ACCEPT: &str = "text/event-stream";
const MAX_TRANSCRIPT_MESSAGES: usize = 100;
const MAX_SESSION_ID_BYTES: usize = 512;

/// An outer execution deadline can drop a stream while a network read is pending.
/// Publish what was already billed synchronously on all exits, including future drop.
struct StreamAccounting<'a> {
    session_id: &'a str,
    saved: &'a Mutex<HashMap<String, UsageInfo>>,
    polled: Option<UsageInfo>,
    streamed: StreamUsage,
}

impl Drop for StreamAccounting<'_> {
    fn drop(&mut self) {
        let usage = self.polled.take().or_else(|| {
            self.streamed
                .has_observed_usage()
                .then(|| self.streamed.usage_info())
        });
        if let Some(usage) = usage
            && let Ok(mut saved) = self.saved.lock()
        {
            saved.insert(self.session_id.to_owned(), usage);
        }
    }
}

/// Real `OpenCode` HTTP+SSE adapter.
///
/// Use a separate client for each reviewer phase. Resolving a V2 reviewer
/// permanently binds this client to the resolved request and its permissions.
pub struct OpenCodeClient {
    resolved: ResolvedConfig,
    redactor: Redactor,
    runner: Option<CommandRunner>,
    process_slot: Arc<ProcessSlot>,
    review: OnceLock<reviewer::Review>,
    observed_stream_usage: Mutex<HashMap<String, UsageInfo>>,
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
            review: OnceLock::new(),
            observed_stream_usage: Mutex::new(HashMap::new()),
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
            review: OnceLock::new(),
            observed_stream_usage: Mutex::new(HashMap::new()),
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
        let Ok(health) = self.health_with_cancel(&cancel).await else {
            return WorkerOpenCodeLive {
                online: false,
                version: None,
                message: "OpenCode health probe failed.".to_owned(),
                sessions: Vec::new(),
                probed_at: at,
            };
        };
        let version = Some(self.redactor.bounded(&health.version, 64));
        let query_timeout = health_timeout.min(Duration::from_secs(2));
        let Ok(value) = self
            .get_json_value(
                "active sessions",
                "/api/session/active",
                query_timeout,
                &cancel,
            )
            .await
        else {
            return WorkerOpenCodeLive {
                online: false,
                version,
                message: "OpenCode active-session query failed.".to_owned(),
                sessions: Vec::new(),
                probed_at: at,
            };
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
        let model_ref = model
            .map(|model| {
                validate_model_ref(model).map_err(|error| {
                    let safe_model = if is_credential_model_validation_error(error.message()) {
                        "[REDACTED]".to_owned()
                    } else {
                        self.redactor.bounded(model, 200)
                    };
                    OpenCodeError::model_unavailable(
                        safe_model.clone(),
                        format!(
                            "model reference '{safe_model}' is invalid ({}); expected provider/id with optional #variant. The run was stopped before prompting; no fallback provider/model was attempted.",
                            error.message()
                        ),
                    )
                })?;
                parse_model_ref(model)
            })
            .transpose()?;
        let timeout = self.resolved.config.request_timeout;
        let review = self.review.get();
        let mut payload = json!({
            "location": { "directory": directory },
            "title": title,
        });
        if let Some(review) = review {
            if &review.request != request {
                return Err(reviewer::unavailable());
            }
            payload["permissions"] = review.rules.clone();
        }
        if let Some(selected) = &model_ref {
            self.attach_provider(selected, &request.working_directory, cancel)
                .await?;
        } else if self.resolved.config.openai_login.is_some() {
            return Err(OpenCodeError::config(
                "Managed sign-in requires an explicit provider/model.",
            ));
        }
        let response = self
            .post_json("create session", "/api/session", &payload, timeout, cancel)
            .await
            .map_err(|error| {
                if review.is_some() {
                    reviewer::permission_error(error)
                } else {
                    error
                }
            })?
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
        if let Some(review) = review
            && data.get("permissions") != Some(&review.rules)
        {
            self.abort_best_effort(&id).await;
            return Err(reviewer::unavailable());
        }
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
        if let (Some(model), Some(model_ref)) = (model, model_ref) {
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
                let safe_model = self.redactor.bounded(model, 200);
                return Err(match error {
                    OpenCodeError::HttpStatus {
                        status: status @ (400 | 404 | 409 | 422),
                        message,
                        ..
                    } => {
                        let diagnostic = self.redactor.bounded(&message, self.max_diag());
                        OpenCodeError::model_unavailable(
                            safe_model.clone(),
                            format!(
                                "model '{safe_model}' was rejected by OpenCode (HTTP {status}: {diagnostic}). The run was stopped before prompting; no fallback provider/model was attempted."
                            ),
                        )
                    }
                    other => other,
                });
            }
        }
        if let Some(review) = review
            && let Err(error) = self.verify_review(review, &id, cancel).await
        {
            self.abort_best_effort(&id).await;
            return Err(error);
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
    /// Returns typed transport/protocol errors for an unconfirmed or mixed session.
    pub async fn fetch_transcript(
        &self,
        session_id: &str,
        cancel: &CancelToken,
    ) -> OpenCodeResult<TranscriptSummary> {
        let session_id = validate_session_id(session_id)?;
        let path = format!(
            "/api/session/{}/message?order=desc&limit={MAX_TRANSCRIPT_MESSAGES}",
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
        if value
            .get("sessionID")
            .is_some_and(|id| id.as_str() != Some(&session_id))
        {
            return Err(OpenCodeError::protocol(
                "get messages",
                "session id mismatch",
            ));
        }
        // The v2 API returns the newest messages first for order=desc. Only an idle
        // marker at the head can confirm this turn. Never search an older page or skip
        // past an empty final assistant message to recover a plausible earlier verdict.
        let mut messages = data.iter().take(MAX_TRANSCRIPT_MESSAGES);
        let terminal = messages
            .next()
            .filter(|item| item["type"] == "idle")
            .ok_or_else(|| {
                OpenCodeError::protocol("get messages", "latest turn has no terminal idle message")
            })?;
        let outcome = parse_outcome(terminal["outcome"].as_str().unwrap_or_default())?;
        let error = parse_message_error(terminal.get("error"), &self.redactor, self.max_diag());
        let mut summary = String::new();
        for item in messages {
            match item["type"].as_str() {
                Some("assistant") => {
                    if outcome == SessionOutcome::Succeeded
                        && item
                            .get("finish")
                            .is_some_and(|finish| !finish.is_null() && finish != "stop")
                    {
                        return Err(OpenCodeError::protocol(
                            "get messages",
                            "incomplete final answer",
                        ));
                    }
                    let assistant = item.as_object().ok_or_else(|| {
                        OpenCodeError::protocol("get messages", "invalid assistant message")
                    })?;
                    let text = extract_assistant_text(assistant);
                    // A final JSON object is input to a task parser (review, audit,
                    // plan, capture). Cutting it at the diagnostic limit destroys
                    // the closing delimiters. Keep the HTTP bound and let each
                    // parser enforce its own contract on the complete answer.
                    let limit = if outcome == SessionOutcome::Succeeded
                        && error.is_none()
                        && is_structured_answer(&text)
                    {
                        self.resolved.config.max_response_bytes
                    } else {
                        self.max_diag()
                    };
                    summary = self.redactor.bounded(&text, limit);
                    break;
                }
                Some("model-switched" | "agent-switched" | "location-switched") => {}
                _ => break,
            }
        }
        Ok(TranscriptSummary {
            summary,
            outcome: Some(outcome),
            error,
            message_count: data.len().min(MAX_TRANSCRIPT_MESSAGES),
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
        if let Ok(mut observed) = self.observed_stream_usage.lock() {
            observed.remove(&session_id);
        }
        let overall = options
            .timeout
            .unwrap_or(self.resolved.config.prompt_timeout);
        let deadline = TokioInstant::now()
            .checked_add(overall)
            .unwrap_or_else(TokioInstant::now);
        let mut accounting = StreamAccounting {
            session_id: &session_id,
            saved: &self.observed_stream_usage,
            polled: None,
            streamed: StreamUsage::default(),
        };
        if self.resolved.config.event_mode == EventMode::Poll {
            return self
                .poll_until_complete(
                    &session_id,
                    started,
                    deadline,
                    overall,
                    cancel,
                    on_event,
                    &mut accounting.polled,
                )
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
            &mut accounting.streamed,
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
        observed_usage: &mut StreamUsage,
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
                            // Only an explicit `id:` identifies this transport event; inherited
                            // SSE last-event ids on later events without their own `id:` line must
                            // not collapse distinct billed steps.
                            let transport_event_id =
                                event.id_explicit.then_some(event.id.as_deref()).flatten();
                            let mapped = map_event_with_transport_id(
                                explicit_type,
                                &event.data,
                                transport_event_id,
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
                            // Account for usage from every mapped event even after the callback
                            // event cap is reached, so missing/failed final stats never lose it.
                            observed_usage.observe(&mapped.event);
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
                                    usage: observed_usage.usage_info(),
                                    duration_ms: elapsed_ms(started),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn poll_until_complete(
        &self,
        session_id: &str,
        started: Instant,
        deadline: TokioInstant,
        overall: Duration,
        cancel: &CancelToken,
        on_event: &mut (dyn FnMut(&OpenCodeEvent) + Send),
        polled_usage: &mut Option<UsageInfo>,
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
                observe_polled_usage(polled_usage, &parse_usage_info(data));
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
                        event_id: None,
                        message_id: None,
                        part_id: None,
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
                        usage: polled_usage.clone().unwrap_or_default(),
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
                        usage: polled_usage.clone().unwrap_or_default(),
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
        let config = &self.resolved.config;
        let Some(process) = &config.process else {
            return self.health().await;
        };
        let runner = self.runner.as_ref().ok_or_else(|| {
            OpenCodeError::config(
                "process launch is configured but no P2-04 CommandRunner was supplied",
            )
        })?;
        let root = scope.run_root.as_deref().ok_or_else(|| {
            OpenCodeError::config("process launch requires a run-scoped root directory")
        })?;
        let mut guard = self.process_slot.mutex().lock().await;
        if let Some(existing) = guard.as_mut() {
            if !existing.stop().await {
                return Err(OpenCodeError::offline(
                    "start runtime",
                    "previous process shutdown was not confirmed",
                ));
            }
            *guard = None;
        }
        let startup_deadline = TokioInstant::now()
            .checked_add(process.startup_timeout)
            .unwrap_or_else(TokioInstant::now);
        let mut plugin = if let Some(activation) = &config.modulator {
            tokio::time::timeout_at(startup_deadline, activation.prepare(runner, config, root))
                .await
                .map_err(|_| OpenCodeError::timeout("startup", process.startup_timeout))?
        } else {
            None
        };
        loop {
            if TokioInstant::now() >= startup_deadline {
                return Err(OpenCodeError::timeout("startup", process.startup_timeout));
            }
            let managed = spawn_managed_process(runner, config, process, &scope, plugin.take())?;
            let installed = managed.modulator_location.is_some();
            let mut startup = managed.starting();
            *guard = Some(managed);
            drop(guard);
            let probe = async {
                loop {
                    match self.health().await {
                        Err(error) if startup_health_error_is_retryable(&error) => {
                            tokio::time::sleep(process.startup_poll_interval).await;
                        }
                        result => return result,
                    }
                }
            };
            // Neither a stalled health request nor retry backoff may conceal a dead process
            // or grant an additional health_timeout after the startup deadline.
            let result = tokio::select! {
                biased;
                diagnostic = startup.exited() => Err(OpenCodeError::offline(
                    "start runtime", self.redactor.bounded(&diagnostic, self.max_diag()),
                )),
                () = tokio::time::sleep_until(startup_deadline) =>
                    Err(OpenCodeError::timeout("startup", process.startup_timeout)),
                health = probe => health,
            };
            guard = self.process_slot.mutex().lock().await;
            let Some(managed) = guard.as_mut().filter(|managed| managed.owns(&startup)) else {
                return Err(OpenCodeError::cancelled("superseded startup"));
            };
            // Only the owner may retry without the plugin. Keep the same process slot
            // and deadline, and never retry a session or change its requested model.
            let retry_plain = installed
                && !result
                    .as_ref()
                    .is_ok_and(|h| h.version == super::modulator::PIN);
            if result.is_ok() && !retry_plain {
                startup.ready();
            } else if !managed.stop().await && retry_plain {
                return Err(OpenCodeError::offline(
                    "start runtime",
                    "plugin process shutdown was not confirmed",
                ));
            }
            if !retry_plain {
                return result;
            }
            *guard = None;
        }
    }

    /// Stops a managed `OpenCode` process (cancels its process group via P2-04) and clears it.
    ///
    /// # Errors
    ///
    /// Always returns `Ok(())`; process cleanup is best effort and idempotent.
    pub async fn stop_runtime(&self) -> OpenCodeResult<()> {
        let _ = self.stop_and_confirm().await;
        Ok(())
    }

    fn runtime_process_stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        Box::pin(async move { self.stop_runtime().await })
    }
}

impl OpenCodeRuntime for OpenCodeClient {
    fn resolve_role_agent<'a>(
        &'a self,
        request: &'a CreateSessionRequest,
        role: &'a str,
        read_only: bool,
        cancel: &'a CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<Option<String>>> {
        Box::pin(self.location_agent(request, role, read_only, cancel))
    }

    fn probe_active(&self) -> BoxFuture<'_, Option<WorkerOpenCodeLive>> {
        Box::pin(async move { Some(self.probe_live().await) })
    }

    fn go_meters<'a>(
        &'a self,
        directory: &'a std::path::Path,
    ) -> BoxFuture<'a, Option<Vec<atrium_contracts::quota::Reading>>> {
        Box::pin(async move {
            let path = format!(
                "/api/experimental/usage/limits?location%5Bdirectory%5D={}",
                encode_path_segment(directory.to_str()?)
            );
            let response = self
                .get_json_value(
                    "usage limits",
                    &path,
                    Duration::from_secs(1),
                    &CancelToken::new(),
                )
                .await
                .ok()?;
            super::quota::parse(&response)
        })
    }

    fn modulator_rpc<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            self.resolved.config.modulator.as_ref()?;
            self.resolved.auth_header.as_ref()?;
            let location = self
                .process_slot
                .mutex()
                .lock()
                .await
                .as_ref()
                .and_then(|p| p.modulator_location.clone())?;
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("location[directory]", &location)
                .finish();
            self.post_json(
                "modulator",
                &format!("/api/rpc/atrium-modulator/decisions?{query}"),
                &json!({"input":{"sessionID":id}}),
                Duration::from_millis(300),
                &CancelToken::new(),
            )
            .await
            .ok()
            .flatten()
        })
    }

    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>> {
        Box::pin(async move { self.start_runtime(scope).await })
    }

    fn check_model_available<'a>(&'a self, model: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        Box::pin(async move {
            validate_model_ref(model).map_err(|error| {
                let safe_model = if is_credential_model_validation_error(error.message()) {
                    "[REDACTED]".to_owned()
                } else {
                    self.redactor.bounded(model, 200)
                };
                OpenCodeError::model_unavailable(
                    safe_model.clone(),
                    format!(
                        "model reference '{safe_model}' is invalid ({}); expected provider/id with optional #variant. The run was stopped before prompting; no fallback provider/model was attempted.",
                        error.message()
                    ),
                )
            })
        })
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

    fn stop_and_confirm(&self) -> BoxFuture<'_, bool> {
        Box::pin(async move {
            let mut slot = self.process_slot.mutex().lock().await;
            match slot.take() {
                Some(mut process) => process.stop().await,
                None => false,
            }
        })
    }

    fn take_stream_usage(&self, session_id: &str) -> Option<UsageInfo> {
        self.observed_stream_usage
            .lock()
            .ok()
            .and_then(|mut observed| observed.remove(session_id))
    }
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn merge_polled_counter(
    slot: &mut Option<u64>,
    complete: &mut bool,
    value: Option<u64>,
    observed_complete: bool,
) {
    if let Some(value) = value {
        *slot = Some(slot.map_or(value, |previous| previous.max(value)));
        *complete = observed_complete;
    } else {
        *complete = false;
    }
}

/// Retains usage observed on session poll responses even when final stats are missing/failed.
/// Each poll response is a cumulative session snapshot; known counters keep the largest observed
/// value while a poll that omits a counter clears that counter's completeness flag without
/// discarding the known subtotal.
fn observe_polled_usage(accumulated: &mut Option<UsageInfo>, observed: &UsageInfo) {
    let has_usage = observed.input_tokens.is_some()
        || observed.output_tokens.is_some()
        || observed.reasoning_tokens.is_some()
        || observed.cache_read_tokens.is_some()
        || observed.cache_write_tokens.is_some()
        || observed.cost_micros.is_some();
    if !has_usage {
        return;
    }
    let acc = accumulated.get_or_insert_with(UsageInfo::default);
    merge_polled_counter(
        &mut acc.input_tokens,
        &mut acc.input_complete,
        observed.input_tokens,
        observed.input_complete,
    );
    merge_polled_counter(
        &mut acc.output_tokens,
        &mut acc.output_complete,
        observed.output_tokens,
        observed.output_complete,
    );
    merge_polled_counter(
        &mut acc.cost_micros,
        &mut acc.cost_complete,
        observed.cost_micros,
        observed.cost_complete,
    );
    if let Some(value) = observed.reasoning_tokens {
        acc.reasoning_tokens = Some(
            acc.reasoning_tokens
                .map_or(value, |previous| previous.max(value)),
        );
    }
    if let Some(value) = observed.cache_read_tokens {
        acc.cache_read_tokens = Some(
            acc.cache_read_tokens
                .map_or(value, |previous| previous.max(value)),
        );
    }
    if let Some(value) = observed.cache_write_tokens {
        acc.cache_write_tokens = Some(
            acc.cache_write_tokens
                .map_or(value, |previous| previous.max(value)),
        );
    }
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
            || object.contains_key("cost_micros")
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

// Only select a size limit here. Preserve the original text, including
// optional plan fences, for strict validation by the receiving parser.
fn is_structured_answer(text: &str) -> bool {
    let trimmed = text.trim();
    let body = if let Some(fenced) = trimmed.strip_prefix("```") {
        let fenced = fenced
            .strip_prefix("json")
            .or_else(|| fenced.strip_prefix("JSON"))
            .unwrap_or(fenced);
        fenced.strip_suffix("```").unwrap_or(fenced).trim()
    } else {
        trimmed
    };
    body.starts_with('{') && body.ends_with('}')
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

fn non_null_value<'a>(
    first: &'a Map<String, Value>,
    second: &'a Map<String, Value>,
    key: &str,
) -> Option<&'a Value> {
    first
        .get(key)
        .filter(|value| !value.is_null())
        .or_else(|| second.get(key).filter(|value| !value.is_null()))
}

fn parse_usage_info(data: &Map<String, Value>) -> UsageInfo {
    let usage = data.get("usage").and_then(Value::as_object).unwrap_or(data);
    // Stats counters can be split across nested `usage.tokens` and top-level `tokens` objects.
    // Resolve each counter independently across both token maps (nested first) instead of
    // discarding a whole top-level token object when the nested one only reports one side.
    let nested_tokens = usage.get("tokens").and_then(Value::as_object);
    let top_tokens = data.get("tokens").and_then(Value::as_object);
    let token_counter = |key: &str| {
        nested_tokens
            .and_then(|tokens| tokens.get(key))
            .and_then(Value::as_u64)
            .or_else(|| {
                top_tokens
                    .and_then(|tokens| tokens.get(key))
                    .and_then(Value::as_u64)
            })
    };
    let cache = nested_tokens
        .and_then(|tokens| tokens.get("cache"))
        .and_then(Value::as_object)
        .or_else(|| {
            top_tokens
                .and_then(|tokens| tokens.get("cache"))
                .and_then(Value::as_object)
        });
    let input_tokens = token_counter("input")
        .or_else(|| non_null_value(usage, data, "input_tokens").and_then(Value::as_u64));
    let output_tokens = token_counter("output")
        .or_else(|| non_null_value(usage, data, "output_tokens").and_then(Value::as_u64));
    let reasoning_tokens = token_counter("reasoning");
    let cache_read_tokens = cache
        .and_then(|cache| cache.get("read"))
        .and_then(Value::as_u64);
    let cache_write_tokens = cache
        .and_then(|cache| cache.get("write"))
        .and_then(Value::as_u64);
    // A missing/null/malformed cost stays `None` (unknown) instead of becoming zero. Some
    // providers report cost directly in micro-units; only an explicit numeric zero is known zero.
    let cost_micros = non_null_value(usage, data, "cost_micros")
        .and_then(super::events::cost_micros_to_micros)
        .or_else(|| non_null_value(usage, data, "cost").and_then(super::events::cost_to_micros));
    UsageInfo {
        input_tokens,
        output_tokens,
        reasoning_tokens,
        cache_read_tokens,
        cache_write_tokens,
        cost_micros,
        input_complete: input_tokens.is_some(),
        output_complete: output_tokens.is_some(),
        cost_complete: cost_micros.is_some(),
    }
}

fn parse_model(data: &Map<String, Value>, redactor: &Redactor, max_bytes: usize) -> Option<String> {
    let top_provider = data
        .get("providerID")
        .or_else(|| data.get("providerId"))
        .or_else(|| data.get("provider_id"))
        .or_else(|| data.get("provider"))
        .and_then(Value::as_str);
    let top_id = data
        .get("modelID")
        .or_else(|| data.get("modelId"))
        .or_else(|| data.get("model_id"))
        .and_then(Value::as_str);
    let top_variant = data.get("variant").and_then(Value::as_str);

    let normalized = match data.get("model") {
        Some(Value::String(text)) => {
            normalize_reported_model(top_provider, Some(text), top_variant)
        }
        Some(Value::Object(object)) => {
            let provider = object
                .get("providerID")
                .or_else(|| object.get("providerId"))
                .or_else(|| object.get("provider_id"))
                .or_else(|| object.get("provider"))
                .and_then(Value::as_str)
                .or(top_provider);
            let id = object
                .get("id")
                .or_else(|| object.get("modelID"))
                .or_else(|| object.get("modelId"))
                .or_else(|| object.get("model_id"))
                .and_then(Value::as_str)
                .or(top_id);
            let variant = object
                .get("variant")
                .and_then(Value::as_str)
                .or(top_variant);
            normalize_reported_model(provider, id, variant)
        }
        _ => normalize_reported_model(top_provider, top_id, top_variant),
    }?;
    Some(redactor.bounded(&normalized, max_bytes))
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
