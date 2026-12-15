//! `OpenCode` runtime trait, shared request/result types and the high-level prompt orchestration.
//!
//! P2-02 worker shell / P2-06 executor can depend on [`OpenCodeRuntime`] and
//! [`run_agent_prompt`] without reaching into HTTP/SSE internals. [`super::OpenCodeClient`] is the
//! real implementation and [`super::FakeRuntime`] is the deterministic in-memory runtime for CI.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::exec::CancelToken;

use super::error::{OpenCodeError, OpenCodeResult};
use super::events::OpenCodeEvent;

/// Boxed future used by the object-safe runtime trait.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Callback receiving bounded, redacted events while a session runs.
pub type EventCallback<'a> = &'a mut (dyn FnMut(&OpenCodeEvent) + Send);

/// Scope for starting/attaching to the runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeScope {
    /// Prepared worktree directory used as the `OpenCode` working directory.
    pub working_directory: Option<PathBuf>,
    /// Run-scoped temp/root directory for isolated `OpenCode` config/data/cache subdirectories.
    pub run_root: Option<PathBuf>,
}

/// Result of a successful health/version probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealth {
    /// Reported `OpenCode` version.
    pub version: String,
    /// Accepted version prefixes/exact versions configured for this adapter.
    pub accepted_versions: Vec<String>,
    /// Health endpoint path that answered.
    pub health_path: String,
}

/// Session creation request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateSessionRequest {
    /// Working directory the session runs in (the prepared worktree).
    pub working_directory: PathBuf,
    /// Human-readable session title.
    pub title: String,
    /// Optional `OpenCode` agent name.
    pub agent: Option<String>,
    /// Optional `OpenCode` model reference (`provider/id#variant`).
    pub model: Option<String>,
}

/// Session identity returned by `POST /api/session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    /// `OpenCode` session id.
    pub id: String,
    /// Directory reported by `OpenCode`, when present.
    pub directory: Option<String>,
    /// Session title reported by `OpenCode`, when present.
    pub title: Option<String>,
}

/// Options for waiting for stream completion.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamOptions {
    /// Optional overall wait deadline overriding the adapter default.
    pub timeout: Option<Duration>,
    /// Optional idle timeout overriding the adapter default.
    pub idle_timeout: Option<Duration>,
}

/// Terminal signal observed by the stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CompletionSignal {
    /// Session became idle normally; check the transcript outcome for success/failure.
    Idle,
    /// Session emitted an explicit agent/session error.
    Error {
        /// Redacted, bounded error code/type.
        code: Option<String>,
        /// Redacted, bounded message.
        message: String,
    },
}

/// Bounded result of consuming the event stream until completion/error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamOutcome {
    /// Terminal completion signal.
    pub completion: CompletionSignal,
    /// Total valid SSE events observed for the expected session.
    pub events_seen: u64,
    /// Mapped events emitted to the callback (bounded by `max_events`).
    pub events_emitted: u64,
    /// Events skipped due to malformed JSON/oversized payload/non-attributable session.
    pub skipped_events: u64,
    /// True when mapped event count/text hit a configured cap.
    pub events_truncated: bool,
    /// Stream wait duration in milliseconds.
    pub duration_ms: u64,
}

/// Token/cost usage values; absent fields stay `None` rather than being invented.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageInfo {
    /// Input/prompt tokens.
    pub input_tokens: Option<u64>,
    /// Output/completion tokens.
    pub output_tokens: Option<u64>,
    /// Reasoning tokens when reported.
    pub reasoning_tokens: Option<u64>,
    /// Cache-read tokens when reported.
    pub cache_read_tokens: Option<u64>,
    /// Cache-write tokens when reported.
    pub cache_write_tokens: Option<u64>,
    /// Cost in integer micro-units.
    pub cost_micros: Option<u64>,
}

impl UsageInfo {
    /// Total tokens (`input + output`) when either is reported.
    #[must_use]
    pub fn total_tokens(&self) -> Option<u64> {
        match (self.input_tokens, self.output_tokens) {
            (None, None) => None,
            (input, output) => Some(input.unwrap_or(0).saturating_add(output.unwrap_or(0))),
        }
    }

    /// Returns `(input_tokens, output_tokens, cost_micros)` with missing values as zero for the
    /// shared worker `TokenUsage` contract.
    #[must_use]
    pub const fn to_contract_usage(&self) -> (u64, u64, u64) {
        (
            match self.input_tokens {
                Some(value) => value,
                None => 0,
            },
            match self.output_tokens {
                Some(value) => value,
                None => 0,
            },
            match self.cost_micros {
                Some(value) => value,
                None => 0,
            },
        )
    }
}

/// Session outcome reported by `OpenCode`'s idle message/session info.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionOutcome {
    /// The session finished normally.
    Succeeded,
    /// The session failed with an agent/provider error.
    Failed,
    /// The session was interrupted (for example by abort/cancellation).
    Interrupted,
}

impl SessionOutcome {
    /// Stable lowercase wire name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }
}

impl fmt::Display for SessionOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Session statistics parsed from `OpenCode` with missing fields preserved as `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStats {
    /// Session id these stats belong to.
    pub session_id: String,
    /// Model id/reference when reported.
    pub model: Option<String>,
    /// Token/cost usage.
    pub usage: UsageInfo,
    /// Outcome when reported by the session info.
    pub outcome: Option<SessionOutcome>,
    /// Session duration in milliseconds when derivable from created/updated timestamps.
    pub duration_ms: Option<u64>,
}

/// Structured error attached to an `OpenCode` idle/failed message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionError {
    /// Redacted, bounded error code/type.
    pub code: Option<String>,
    /// Redacted, bounded message.
    pub message: String,
}

/// Bounded transcript summary derived from `OpenCode` session messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptSummary {
    /// Latest non-empty assistant text, redacted and bounded.
    pub summary: String,
    /// Outcome from the latest idle message, when present.
    pub outcome: Option<SessionOutcome>,
    /// Error from the latest idle message, when present.
    pub error: Option<SessionError>,
    /// Number of message entries examined (bounded by the adapter limit).
    pub message_count: usize,
}

/// High-level prompt request used by the worker executor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptRunRequest {
    /// Prepared worktree directory.
    pub working_directory: PathBuf,
    /// Session title (for example `run:{run_id}`).
    pub title: String,
    /// Server-rendered, redacted prompt text.
    pub prompt: String,
    /// Optional `OpenCode` agent name overriding the config default.
    pub agent: Option<String>,
    /// Optional `OpenCode` model reference overriding the config default.
    pub model: Option<String>,
    /// Optional prompt wall-clock timeout overriding the config default.
    pub timeout: Option<Duration>,
    /// Optional SSE idle timeout overriding the config default.
    pub idle_timeout: Option<Duration>,
}

/// Successful result of running one prompt to completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRunResult {
    /// `OpenCode` session id.
    pub session_id: String,
    /// Bounded, redacted latest assistant summary.
    pub summary: String,
    /// Session outcome.
    pub outcome: SessionOutcome,
    /// Session token/cost stats.
    pub stats: SessionStats,
    /// Total mapped events emitted to the callback.
    pub events_emitted: u64,
    /// Events skipped due to malformed/oversized/non-matching content.
    pub skipped_events: u64,
    /// True when event emission hit the configured cap.
    pub events_truncated: bool,
    /// Total orchestration duration in milliseconds.
    pub duration_ms: u64,
}

/// Object-safe `OpenCode` runtime interface used by the worker shell and run executor.
///
/// Implementations: [`super::OpenCodeClient`] (HTTP+SSE adapter) and [`super::FakeRuntime`]
/// (deterministic in-memory runtime for tests/e2e).
pub trait OpenCodeRuntime: Send + Sync {
    /// Ensures the runtime is healthy and version-compatible, launching a managed process when
    /// configured.
    fn start(&self, scope: RuntimeScope) -> BoxFuture<'_, OpenCodeResult<RuntimeHealth>>;

    /// Creates an `OpenCode` session and selects the requested agent/model when configured.
    fn create_session(
        &self,
        request: CreateSessionRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, OpenCodeResult<SessionInfo>>;

    /// Sends a prompt to a session (fire/queue; completion is observed via [`Self::stream`]).
    fn prompt<'a>(
        &'a self,
        session_id: &'a str,
        prompt: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<()>>;

    /// Consumes events until the session becomes idle, errors or the deadline/cancellation fires.
    fn stream<'a>(
        &'a self,
        session_id: &'a str,
        options: StreamOptions,
        cancel: CancelToken,
        on_event: EventCallback<'a>,
    ) -> BoxFuture<'a, OpenCodeResult<StreamOutcome>>;

    /// Aborts/interrupts the session. Implementations tolerate an already-idle/missing session.
    fn abort<'a>(&'a self, session_id: &'a str) -> BoxFuture<'a, OpenCodeResult<()>>;

    /// Reads the final transcript summary/outcome for a session.
    fn transcript<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<TranscriptSummary>>;

    /// Reads token/cost/outcome stats for a session.
    fn stats<'a>(
        &'a self,
        session_id: &'a str,
        cancel: CancelToken,
    ) -> BoxFuture<'a, OpenCodeResult<SessionStats>>;

    /// Stops a managed runtime process (no-op for externally managed/fake runtimes).
    fn stop(&self) -> BoxFuture<'_, OpenCodeResult<()>>;
}

/// Runs one prompt through the runtime trait: health/start, create session, send prompt, stream
/// events, inspect the transcript outcome, fetch stats and return a bounded result.
///
/// On timeout, cancellation or a stream transport failure it attempts a best-effort `abort` before
/// returning the typed error. An `OpenCode` agent error (`session.error` or failed idle outcome)
/// returns [`OpenCodeError::AgentFailed`] (task-attributable); transport/version/protocol/timeout
/// errors are infrastructure-shaped via the shared core classifier.
///
/// # Errors
///
/// Returns a typed [`OpenCodeError`] classified by the shared core failure rules.
pub async fn run_agent_prompt(
    runtime: &dyn OpenCodeRuntime,
    request: &PromptRunRequest,
    cancel: CancelToken,
    on_event: EventCallback<'_>,
) -> OpenCodeResult<PromptRunResult> {
    let started = Instant::now();
    let health = runtime
        .start(RuntimeScope {
            working_directory: Some(request.working_directory.clone()),
            run_root: None,
        })
        .await?;
    let _ = health;
    let session = runtime
        .create_session(
            CreateSessionRequest {
                working_directory: request.working_directory.clone(),
                title: request.title.clone(),
                agent: request.agent.clone(),
                model: request.model.clone(),
            },
            cancel.clone(),
        )
        .await?;
    if let Err(error) = runtime
        .prompt(&session.id, &request.prompt, cancel.clone())
        .await
    {
        let _ = runtime.abort(&session.id).await;
        return Err(error);
    }
    let stream_options = StreamOptions {
        timeout: request.timeout,
        idle_timeout: request.idle_timeout,
    };
    let stream_outcome = match runtime
        .stream(&session.id, stream_options, cancel.clone(), on_event)
        .await
    {
        Ok(outcome) => outcome,
        Err(error) => {
            if error.is_cancelled() || matches!(error, OpenCodeError::Timeout { .. }) {
                let _ = runtime.abort(&session.id).await;
            }
            return Err(error);
        }
    };
    if let CompletionSignal::Error { code, message } = stream_outcome.completion {
        if code.as_deref() == Some("session_deleted") {
            return Err(OpenCodeError::interrupted(message));
        }
        return Err(OpenCodeError::agent_failed(code, message));
    }
    let transcript = runtime.transcript(&session.id, cancel.clone()).await?;
    match transcript.outcome {
        Some(SessionOutcome::Failed) => {
            let (code, message) = transcript.error.map_or_else(
                || (None, "OpenCode session failed".to_owned()),
                |error| (error.code, error.message),
            );
            return Err(OpenCodeError::agent_failed(code, message));
        }
        Some(SessionOutcome::Interrupted) => {
            let message = transcript.error.map_or_else(
                || "OpenCode session was interrupted".to_owned(),
                |error| error.message,
            );
            return Err(OpenCodeError::interrupted(message));
        }
        Some(SessionOutcome::Succeeded) | None => {}
    }
    let stats = runtime.stats(&session.id, cancel).await?;
    Ok(PromptRunResult {
        session_id: session.id,
        summary: transcript.summary,
        outcome: transcript.outcome.unwrap_or(SessionOutcome::Succeeded),
        stats,
        events_emitted: stream_outcome.events_emitted,
        skipped_events: stream_outcome.skipped_events,
        events_truncated: stream_outcome.events_truncated,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}
