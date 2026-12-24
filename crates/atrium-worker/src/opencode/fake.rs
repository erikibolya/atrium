//! Deterministic in-memory fake `OpenCode` runtime for CI tests and P2-06 executor tests.
//!
//! The fake performs no network I/O. Scripts can emit bounded events, return scripted reviewer
//! verdicts as assistant summaries, fail the session (agent error), time out/cancel via a
//! scripted error, and apply scripted file edits relative to the prepared working directory so
//! executor tests can simulate builder changes without `OpenCode`.

use std::collections::VecDeque;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use crate::exec::CancelToken;

use super::error::{OpenCodeError, OpenCodeResult};
use super::events::{OpenCodeEvent, OpenCodeEventKind};
use super::runtime::{
    BoxFuture, CompletionSignal, CreateSessionRequest, EventCallback, OpenCodeRuntime,
    RuntimeHealth, RuntimeScope, SessionError, SessionInfo, SessionOutcome, SessionStats,
    StreamOptions, StreamOutcome, StreamUsage, TranscriptSummary, UsageInfo,
};

/// Scripted file edit performed by the fake runtime when a prompt is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeFileEdit {
    /// Relative POSIX path under the prepared working directory.
    pub relative_path: String,
    /// Complete file content to write.
    pub content: String,
}

/// One deterministic scripted prompt run.
#[derive(Debug, Clone)]
pub struct FakeScript {
    /// Synthetic response of the private plugin decisions RPC.
    pub modulator_rpc: Option<String>,
    /// Simulate a delayed response, including one beyond the caller's timeout.
    pub rpc_delay: std::time::Duration,
    /// Latest assistant summary/verdict text returned by the transcript.
    pub summary: String,
    /// Session outcome returned by the transcript/stats.
    pub outcome: SessionOutcome,
    /// Optional structured error for a failed/interrupted idle outcome.
    pub error: Option<SessionError>,
    /// Events emitted while streaming.
    pub events: Vec<OpenCodeEvent>,
    /// Input tokens reported by stats.
    pub input_tokens: u64,
    /// False when input tokens are missing/unknown in stats.
    pub input_tokens_known: bool,
    /// Output tokens reported by stats.
    pub output_tokens: u64,
    /// False when output tokens are missing/unknown in stats.
    pub output_tokens_known: bool,
    /// Cost in micro-USD reported by stats.
    pub cost_micros: u64,
    /// False when the runtime reports missing/unknown cost (`cost_micros` is then ignored and
    /// stats report `None`, never a fabricated zero).
    pub cost_known: bool,
    /// Model reference reported by stats.
    pub model: Option<String>,
    /// Duration reported by stats.
    pub duration_ms: Option<u64>,
    /// File edits applied when the prompt is sent.
    pub file_edits: Vec<FakeFileEdit>,
    /// Optional error returned by `stream` (for example timeout or cancellation).
    pub stream_error: Option<OpenCodeError>,
    /// Optional error returned by `prompt`.
    pub prompt_error: Option<OpenCodeError>,
    /// Optional error returned by `abort`.
    pub abort_error: Option<OpenCodeError>,
    /// Optional error returned by `stats` (models a failed final-stats fetch).
    pub stats_error: Option<OpenCodeError>,
    /// Optional allowlist of model references (`provider/id`); when set, other requested models
    /// fail preflight/session setup with `ModelUnavailable` without prompting.
    pub available_models: Option<Vec<String>>,
}

impl Default for FakeScript {
    fn default() -> Self {
        Self {
            modulator_rpc: None,
            rpc_delay: std::time::Duration::ZERO,
            summary: String::new(),
            outcome: SessionOutcome::Succeeded,
            error: None,
            events: Vec::new(),
            input_tokens: 0,
            input_tokens_known: true,
            output_tokens: 0,
            output_tokens_known: true,
            cost_micros: 0,
            cost_known: true,
            model: Some("anthropic/claude-test".to_owned()),
            duration_ms: None,
            file_edits: Vec::new(),
            stream_error: None,
            prompt_error: None,
            abort_error: None,
            stats_error: None,
            available_models: None,
        }
    }
}

impl FakeScript {
    /// Creates a successful script with the given assistant summary (for example a reviewer JSON
    /// verdict or builder summary).
    #[must_use]
    pub fn success(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            ..Self::default()
        }
    }

    /// Adds one text event to the scripted stream.
    #[must_use]
    pub fn with_text_event(mut self, text: impl Into<String>) -> Self {
        self.events.push(OpenCodeEvent {
            kind: OpenCodeEventKind::Text,
            event_type: "message.part.updated".to_owned(),
            session_id: None,
            text: Some(text.into()),
            tool_name: None,
            tool_status: None,
            event_id: None,
            message_id: None,
            part_id: None,
            input_tokens: None,
            output_tokens: None,
            cost_micros: None,
            error_code: None,
            truncated: false,
        });
        self
    }

    /// Adds a scripted failed outcome with a code/message.
    #[must_use]
    pub fn failed(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            outcome: SessionOutcome::Failed,
            error: Some(SessionError {
                code: Some(code.into()),
                message: message.into(),
            }),
            ..Self::default()
        }
    }

    /// Adds a scripted failed outcome with only a diagnostic message (no upstream error code).
    #[must_use]
    pub fn failed_without_code(message: impl Into<String>) -> Self {
        Self {
            outcome: SessionOutcome::Failed,
            error: Some(SessionError {
                code: None,
                message: message.into(),
            }),
            ..Self::default()
        }
    }

    /// Sets usage stats.
    #[must_use]
    pub const fn with_usage(
        mut self,
        input_tokens: u64,
        output_tokens: u64,
        cost_micros: u64,
    ) -> Self {
        self.input_tokens = input_tokens;
        self.input_tokens_known = true;
        self.output_tokens = output_tokens;
        self.output_tokens_known = true;
        self.cost_micros = cost_micros;
        self.cost_known = true;
        self
    }

    /// Sets usage fields independently so tests can model partial token/cost reporting where
    /// missing values stay `None` instead of fabricated zero.
    #[must_use]
    pub const fn with_partial_usage(
        mut self,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_micros: Option<u64>,
    ) -> Self {
        self.input_tokens = match input_tokens {
            Some(value) => value,
            None => 0,
        };
        self.input_tokens_known = input_tokens.is_some();
        self.output_tokens = match output_tokens {
            Some(value) => value,
            None => 0,
        };
        self.output_tokens_known = output_tokens.is_some();
        self.cost_micros = match cost_micros {
            Some(value) => value,
            None => 0,
        };
        self.cost_known = cost_micros.is_some();
        self
    }

    /// Marks provider cost as missing/unknown while keeping token counts known.
    #[must_use]
    pub const fn with_unknown_cost(mut self) -> Self {
        self.cost_known = false;
        self
    }

    /// Adds one streamed usage event with known counters (as emitted by `OpenCode` progress
    /// events before final session stats are fetched).
    #[must_use]
    pub fn with_usage_event(self, input_tokens: u64, output_tokens: u64, cost_micros: u64) -> Self {
        self.with_partial_usage_event(Some(input_tokens), Some(output_tokens), Some(cost_micros))
    }

    /// Adds one streamed usage event preserving missing/unknown fields.
    #[must_use]
    pub fn with_partial_usage_event(
        mut self,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_micros: Option<u64>,
    ) -> Self {
        self.events.push(OpenCodeEvent {
            kind: OpenCodeEventKind::Usage,
            event_type: "message.updated".to_owned(),
            session_id: None,
            text: None,
            tool_name: None,
            tool_status: None,
            event_id: None,
            message_id: None,
            part_id: None,
            input_tokens,
            output_tokens,
            cost_micros,
            error_code: None,
            truncated: false,
        });
        self
    }

    /// Adds one streamed usage event attributed to a distinct billed message/step.
    #[must_use]
    pub fn with_step_usage_event(
        self,
        message_id: impl Into<String>,
        input_tokens: u64,
        output_tokens: u64,
        cost_micros: u64,
    ) -> Self {
        self.with_partial_step_usage_event(
            message_id,
            Some(input_tokens),
            Some(output_tokens),
            Some(cost_micros),
        )
    }

    /// Adds one partial streamed usage event for a distinct billed message/step, preserving
    /// missing/unknown counters as `None`.
    #[must_use]
    pub fn with_partial_step_usage_event(
        mut self,
        message_id: impl Into<String>,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        cost_micros: Option<u64>,
    ) -> Self {
        self.events.push(OpenCodeEvent {
            kind: OpenCodeEventKind::Usage,
            event_type: "message.updated".to_owned(),
            session_id: None,
            text: None,
            tool_name: None,
            tool_status: None,
            event_id: None,
            message_id: Some(message_id.into()),
            part_id: None,
            input_tokens,
            output_tokens,
            cost_micros,
            error_code: None,
            truncated: false,
        });
        self
    }

    /// Makes `stats` fail with the given typed error after the stream and transcript finish.
    #[must_use]
    pub fn with_stats_error(mut self, error: OpenCodeError) -> Self {
        self.stats_error = Some(error);
        self
    }

    /// Makes `prompt` fail with the given typed error (for example a lost acknowledgement after
    /// the model already started).
    #[must_use]
    pub fn with_prompt_error(mut self, error: OpenCodeError) -> Self {
        self.prompt_error = Some(error);
        self
    }

    /// Adds a scripted relative file edit.
    #[must_use]
    pub fn with_file_edit(
        mut self,
        relative_path: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        self.file_edits.push(FakeFileEdit {
            relative_path: relative_path.into(),
            content: content.into(),
        });
        self
    }

    /// Restricts the fake model catalog to the supplied model references.
    #[must_use]
    pub fn with_available_models<I, S>(mut self, models: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.available_models = Some(models.into_iter().map(Into::into).collect());
        self
    }
}

/// Recorded calls made to the fake runtime for assertions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FakeRecorded {
    /// Number of completed abort calls at each RPC start.
    pub aborts_before_rpc: Vec<usize>,
    /// Prompts sent to the fake runtime in order.
    pub prompts: Vec<String>,
    /// Session creation requests in order.
    pub sessions: Vec<CreateSessionRequest>,
    /// Session ids aborted in order.
    pub aborts: Vec<String>,
    /// Started runtime scope, when started.
    pub started_scope: Option<RuntimeScope>,
    /// Absolute paths of scripted edits applied.
    pub applied_edits: Vec<String>,
    /// True once `stop` was called.
    pub stopped: bool,
}

struct FakeState {
    queue: VecDeque<FakeScript>,
    last_script: FakeScript,
    current_script: FakeScript,
    current_session: Option<String>,
    next_session: u64,
    recorded: FakeRecorded,
    last_stream_usage: Option<(String, UsageInfo)>,
}

/// Deterministic in-memory [`OpenCodeRuntime`] implementation.
pub struct FakeRuntime {
    version: String,
    state: Mutex<FakeState>,
}

impl std::fmt::Debug for FakeRuntime {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FakeRuntime")
            .field(
                "remaining_scripts",
                &self.state.lock().map_or(0, |state| state.queue.len()),
            )
            .finish_non_exhaustive()
    }
}

impl FakeRuntime {
    /// Creates a fake runtime with a single script reused for every session.
    #[must_use]
    pub fn new(script: FakeScript) -> Self {
        Self::with_scripts(vec![script])
    }

    /// Creates a fake runtime with an ordered list of scripts (one per prompt/session); the last
    /// script is reused if more sessions are started.
    #[must_use]
    pub fn with_scripts(scripts: Vec<FakeScript>) -> Self {
        let queue: VecDeque<FakeScript> = scripts.into_iter().collect();
        let last_script = queue.back().cloned().unwrap_or_default();
        Self {
            version: "0.15.0-fake".into(),
            state: Mutex::new(FakeState {
                queue,
                last_script,
                current_script: FakeScript::default(),
                current_session: None,
                next_session: 1,
                recorded: FakeRecorded::default(),
                last_stream_usage: None,
            }),
        }
    }

    /// Selects the health response independently of scripted RPC data.
    #[must_use]
    pub fn with_version(mut self, version: &str) -> Self {
        version.clone_into(&mut self.version);
        self
    }

    /// Returns a snapshot of recorded calls for assertions.
    #[must_use]
    pub fn recorded(&self) -> FakeRecorded {
        self.state
            .lock()
            .map_or_else(|_| FakeRecorded::default(), |state| state.recorded.clone())
    }

    fn take_next_script(state: &mut FakeState) -> FakeScript {
        if let Some(script) = state.queue.pop_front() {
            state.current_script = script.clone();
            script
        } else {
            state.current_script = state.last_script.clone();
            state.last_script.clone()
        }
    }
}

impl OpenCodeRuntime for FakeRuntime {
    fn modulator_rpc<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            let (response, delay) = {
                let mut state = self.state.lock().ok()?;
                if state.current_session.as_deref() != Some(id) {
                    return None;
                }
                let aborted = state.recorded.aborts.len();
                state.recorded.aborts_before_rpc.push(aborted);
                (
                    state.current_script.modulator_rpc.clone(),
                    state.current_script.rpc_delay,
                )
            };
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            response
        })
    }

    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>> {
        Box::pin(async move {
            if let Ok(mut state) = self.state.lock() {
                state.recorded.started_scope = Some(scope);
            }
            Ok(RuntimeHealth {
                version: self.version.clone(),
                accepted_versions: vec![
                    self.version
                        .strip_suffix(".0-fake")
                        .unwrap_or(&self.version)
                        .to_owned(),
                ],
                health_path: "/fake".to_owned(),
            })
        })
    }

    fn create_session(
        &self,
        request: CreateSessionRequest,
        _cancel: CancelToken,
    ) -> BoxFuture<'_, OpenCodeResult<SessionInfo>> {
        Box::pin(async move {
            if request.title.trim().is_empty() {
                return Err(OpenCodeError::config("session title must not be empty"));
            }
            if let Some(model) = request.model.as_deref()
                && let Err(error) = super::config::validate_model_ref(model)
            {
                let label = if super::config::is_credential_model_validation_error(error.message())
                {
                    "[REDACTED]".to_owned()
                } else {
                    model.to_owned()
                };
                return Err(OpenCodeError::model_unavailable(
                    label.clone(),
                    format!(
                        "model reference '{label}' is invalid ({}); expected provider/id with optional #variant. The run was stopped before prompting; no fallback provider/model was attempted.",
                        error.message()
                    ),
                ));
            }
            let mut state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            let script = Self::take_next_script(&mut state);
            if let (Some(model), Some(available)) =
                (request.model.as_deref(), script.available_models.as_ref())
            {
                let parsed = super::config::parse_model_ref(model).map_err(|_| {
                    OpenCodeError::model_unavailable(
                        model,
                        "invalid model reference; expected provider/id with optional #variant; no fallback provider/model was attempted.",
                    )
                })?;
                if !available
                    .iter()
                    .any(|candidate| super::config::model_ref_matches(candidate, &parsed))
                {
                    return Err(OpenCodeError::model_unavailable(
                        model,
                        format!(
                            "model '{model}' is not in the fake runtime's available model list; the run was stopped before prompting and no fallback provider/model was attempted."
                        ),
                    ));
                }
            }
            let id = format!("fake-ses-{}", state.next_session);
            state.next_session = state.next_session.saturating_add(1);
            state.current_session = Some(id.clone());
            state.recorded.sessions.push(request.clone());
            Ok(SessionInfo {
                id,
                directory: Some(request.working_directory.to_string_lossy().into_owned()),
                title: Some(request.title),
            })
        })
    }

    fn prompt<'a>(
        &'a self,
        session_id: &'a str,
        prompt: &'a str,
        _cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<()>> {
        Box::pin(async move {
            if prompt.trim().is_empty() {
                return Err(OpenCodeError::config("prompt must not be empty"));
            }
            let mut state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            if state.current_session.as_deref() != Some(session_id) {
                return Err(OpenCodeError::protocol(
                    "fake runtime",
                    "prompt sent to an unknown session",
                ));
            }
            state.recorded.prompts.push(prompt.to_owned());
            let script = state.current_script.clone();
            if let Some(error) = script.prompt_error {
                return Err(error);
            }
            let working_directory = state
                .recorded
                .sessions
                .last()
                .map(|session| session.working_directory.clone());
            let mut applied = Vec::new();
            if let Some(working_directory) = working_directory {
                for edit in &script.file_edits {
                    let path = apply_file_edit(&working_directory, edit)?;
                    applied.push(path.to_string_lossy().into_owned());
                }
            }
            state.recorded.applied_edits.extend(applied);
            Ok(())
        })
    }

    fn stream<'a>(
        &'a self,
        session_id: &'a str,
        _options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>> {
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(OpenCodeError::cancelled("event stream"));
            }
            let mut state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            if state.current_session.as_deref() != Some(session_id) {
                return Err(OpenCodeError::protocol(
                    "fake runtime",
                    "stream requested for an unknown session",
                ));
            }
            let script = state.current_script.clone();
            state.last_stream_usage = None;
            drop(state);
            if let Some(error) = script.stream_error {
                return Err(error);
            }
            let mut emitted = 0u64;
            let mut observed_usage = StreamUsage::default();
            for mut event in script.events.clone() {
                if event.session_id.is_none() {
                    event.session_id = Some(session_id.to_owned());
                }
                observed_usage.observe(&event);
                on_event(&event);
                emitted = emitted.saturating_add(1);
            }
            let usage = observed_usage.usage_info();
            if let Ok(mut state) = self.state.lock() {
                state.last_stream_usage = Some((session_id.to_owned(), usage.clone()));
            }
            Ok(StreamOutcome {
                completion: CompletionSignal::Idle,
                events_seen: emitted,
                events_emitted: emitted,
                skipped_events: 0,
                events_truncated: false,
                usage,
                duration_ms: 1,
            })
        })
    }

    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>> {
        Box::pin(async move {
            let mut state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            state.recorded.aborts.push(session_id.to_owned());
            if let Some(error) = state.current_script.abort_error.clone() {
                return Err(error);
            }
            Ok(())
        })
    }

    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        _cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>> {
        Box::pin(async move {
            let state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            if state.current_session.as_deref() != Some(session_id) {
                return Err(OpenCodeError::protocol(
                    "fake runtime",
                    "transcript requested for an unknown session",
                ));
            }
            let script = state.current_script.clone();
            Ok(TranscriptSummary {
                summary: script.summary,
                outcome: Some(script.outcome),
                error: script.error,
                message_count: 2,
            })
        })
    }

    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        _cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>> {
        Box::pin(async move {
            let state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            if state.current_session.as_deref() != Some(session_id) {
                return Err(OpenCodeError::protocol(
                    "fake runtime",
                    "stats requested for an unknown session",
                ));
            }
            let script = state.current_script.clone();
            if let Some(error) = script.stats_error {
                return Err(error);
            }
            Ok(SessionStats {
                session_id: session_id.to_owned(),
                model: script.model,
                usage: UsageInfo {
                    input_tokens: script.input_tokens_known.then_some(script.input_tokens),
                    output_tokens: script.output_tokens_known.then_some(script.output_tokens),
                    reasoning_tokens: None,
                    cache_read_tokens: None,
                    cache_write_tokens: None,
                    cost_micros: script.cost_known.then_some(script.cost_micros),
                    input_complete: script.input_tokens_known,
                    output_complete: script.output_tokens_known,
                    cost_complete: script.cost_known,
                },
                outcome: Some(script.outcome),
                duration_ms: script.duration_ms.or(Some(1)),
            })
        })
    }

    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>> {
        Box::pin(async move {
            if let Ok(mut state) = self.state.lock() {
                state.recorded.stopped = true;
            }
            Ok(())
        })
    }

    fn stop_and_confirm(&self) -> BoxFuture<'_, bool> {
        // The in-process fixture has no external child or background I/O.
        Box::pin(async move { self.stop().await.is_ok() })
    }

    fn take_stream_usage(&self, session_id: &str) -> Option<UsageInfo> {
        let mut state = self.state.lock().ok()?;
        if state
            .last_stream_usage
            .as_ref()
            .is_some_and(|(id, _)| id == session_id)
        {
            state.last_stream_usage.take().map(|(_, usage)| usage)
        } else {
            None
        }
    }
}

fn apply_file_edit(directory: &Path, edit: &FakeFileEdit) -> OpenCodeResult<PathBuf> {
    let relative = Path::new(&edit.relative_path);
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(OpenCodeError::agent_failed(
            Some("fake_edit_invalid".to_owned()),
            "scripted edit path must be a safe relative path",
        ));
    }
    let canonical_root = fs::canonicalize(directory).map_err(|error| {
        OpenCodeError::agent_failed(
            Some("fake_edit_failed".to_owned()),
            format!("working directory unavailable: {error}"),
        )
    })?;
    let target = canonical_root.join(relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            OpenCodeError::agent_failed(
                Some("fake_edit_failed".to_owned()),
                format!("failed to create parent directory: {error}"),
            )
        })?;
        let canonical_parent = fs::canonicalize(parent).map_err(|error| {
            OpenCodeError::agent_failed(
                Some("fake_edit_failed".to_owned()),
                format!("failed to resolve parent directory: {error}"),
            )
        })?;
        if !canonical_parent.starts_with(&canonical_root) {
            return Err(OpenCodeError::agent_failed(
                Some("fake_edit_escape".to_owned()),
                "scripted edit escaped the working directory",
            ));
        }
    }
    fs::write(&target, &edit.content).map_err(|error| {
        OpenCodeError::agent_failed(
            Some("fake_edit_failed".to_owned()),
            format!("failed to write scripted edit: {error}"),
        )
    })?;
    Ok(target)
}
