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
    StreamOptions, StreamOutcome, TranscriptSummary, UsageInfo,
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
    /// Output tokens reported by stats.
    pub output_tokens: u64,
    /// Cost in micro-USD reported by stats.
    pub cost_micros: u64,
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
}

impl Default for FakeScript {
    fn default() -> Self {
        Self {
            summary: String::new(),
            outcome: SessionOutcome::Succeeded,
            error: None,
            events: Vec::new(),
            input_tokens: 0,
            output_tokens: 0,
            cost_micros: 0,
            model: None,
            duration_ms: None,
            file_edits: Vec::new(),
            stream_error: None,
            prompt_error: None,
            abort_error: None,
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
            message_id: None,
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

    /// Sets usage stats.
    #[must_use]
    pub const fn with_usage(
        mut self,
        input_tokens: u64,
        output_tokens: u64,
        cost_micros: u64,
    ) -> Self {
        self.input_tokens = input_tokens;
        self.output_tokens = output_tokens;
        self.cost_micros = cost_micros;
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
}

/// Recorded calls made to the fake runtime for assertions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FakeRecorded {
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
}

/// Deterministic in-memory [`OpenCodeRuntime`] implementation.
pub struct FakeRuntime {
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
            state: Mutex::new(FakeState {
                queue,
                last_script,
                current_script: FakeScript::default(),
                current_session: None,
                next_session: 1,
                recorded: FakeRecorded::default(),
            }),
        }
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
    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>> {
        Box::pin(async move {
            if let Ok(mut state) = self.state.lock() {
                state.recorded.started_scope = Some(scope);
            }
            Ok(RuntimeHealth {
                version: "0.15.0-fake".to_owned(),
                accepted_versions: vec!["0.15".to_owned()],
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
            let mut state = self
                .state
                .lock()
                .map_err(|_| OpenCodeError::protocol("fake runtime", "state poisoned"))?;
            let _script = Self::take_next_script(&mut state);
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
            let state = self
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
            drop(state);
            if let Some(error) = script.stream_error {
                return Err(error);
            }
            let mut emitted = 0u64;
            for mut event in script.events.clone() {
                if event.session_id.is_none() {
                    event.session_id = Some(session_id.to_owned());
                }
                on_event(&event);
                emitted = emitted.saturating_add(1);
            }
            Ok(StreamOutcome {
                completion: CompletionSignal::Idle,
                events_seen: emitted,
                events_emitted: emitted,
                skipped_events: 0,
                events_truncated: false,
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
            Ok(SessionStats {
                session_id: session_id.to_owned(),
                model: script.model,
                usage: UsageInfo {
                    input_tokens: Some(script.input_tokens),
                    output_tokens: Some(script.output_tokens),
                    reasoning_tokens: None,
                    cache_read_tokens: None,
                    cache_write_tokens: None,
                    cost_micros: Some(script.cost_micros),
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
