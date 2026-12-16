//! One bounded `OpenCode` prompt session (start, create session, prompt, stream, transcript,
//! stats, abort/stop) on the P2-05 [`OpenCodeRuntime`] trait.
//!
//! The P2-05 high-level `run_agent_prompt` helper passes `run_root: None` to `start`, which the
//! worker-managed `OpenCode` process launcher rejects because it needs an isolated run root. The
//! executor therefore drives the runtime trait directly with an explicit run-scoped directory and
//! also gets finer cancellation/abort and partial-evidence control.

#![allow(clippy::too_many_lines, clippy::result_large_err)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::json;
use tokio::sync::mpsc;

use crate::exec::CancelToken;
use crate::opencode::{
    CompletionSignal, CreateSessionRequest, OpenCodeError, OpenCodeEvent, OpenCodeEventKind,
    OpenCodeRuntime, RuntimeScope, SessionOutcome, SessionStats, StreamOptions,
};

use super::{ExecEvents, ExecRedactor, events_for};

/// Maximum events forwarded to the event sink per session (additional events are dropped).
const MAX_FORWARDED_EVENTS: usize = 256;
/// Channel depth between the runtime event callback and the async event emitter.
const EVENT_CHANNEL_DEPTH: usize = 128;

/// Request for one bounded prompt session.
pub(super) struct SessionRequest {
    pub(super) working_directory: PathBuf,
    pub(super) run_root: PathBuf,
    pub(super) title: String,
    pub(super) prompt: String,
    pub(super) timeout: Duration,
    pub(super) source: &'static str,
}

/// Successful session output.
pub(super) struct SessionSuccess {
    pub(super) session_id: String,
    pub(super) summary: String,
    pub(super) outcome: SessionOutcome,
    pub(super) stats: SessionStats,
    pub(super) duration_ms: u64,
    pub(super) events_emitted: u64,
    pub(super) skipped_events: u64,
    pub(super) events_truncated: bool,
}

/// Failed/cancelled session output with optional session identity and stats evidence.
pub(super) struct SessionFailure {
    pub(super) error: OpenCodeError,
    pub(super) session_id: Option<String>,
    pub(super) stats: Option<SessionStats>,
    pub(super) duration_ms: u64,
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn normalize_cancel(cancel: &CancelToken, error: OpenCodeError, stage: &str) -> OpenCodeError {
    if cancel.is_cancelled() {
        OpenCodeError::cancelled(stage)
    } else {
        error
    }
}

fn cancelled_failure(
    session_id: Option<String>,
    stats: Option<SessionStats>,
    started: Instant,
    stage: &str,
) -> SessionFailure {
    SessionFailure {
        error: OpenCodeError::cancelled(stage),
        session_id,
        stats,
        duration_ms: elapsed_ms(started),
    }
}

fn error_failure(
    error: OpenCodeError,
    session_id: Option<String>,
    stats: Option<SessionStats>,
    started: Instant,
) -> SessionFailure {
    SessionFailure {
        error,
        session_id,
        stats,
        duration_ms: elapsed_ms(started),
    }
}

/// Runs one prompt session through `runtime`, forwarding bounded/redacted progress events.
///
/// `runtime.stop()` is always attempted before returning (cancels any managed process group).
pub(super) async fn run_prompt_session(
    runtime: &dyn OpenCodeRuntime,
    request: &SessionRequest,
    cancel: CancelToken,
    context: &crate::runtime::CommandContext,
    redactor: &ExecRedactor,
) -> Result<SessionSuccess, SessionFailure> {
    let result = run_prompt_session_inner(runtime, request, cancel, context, redactor).await;
    let _ = runtime.stop().await;
    result
}

async fn run_prompt_session_inner(
    runtime: &dyn OpenCodeRuntime,
    request: &SessionRequest,
    cancel: CancelToken,
    context: &crate::runtime::CommandContext,
    redactor: &ExecRedactor,
) -> Result<SessionSuccess, SessionFailure> {
    let started = Instant::now();
    let events = events_for(context, redactor);
    if cancel.is_cancelled() {
        return Err(cancelled_failure(None, None, started, "start"));
    }
    if let Err(error) = runtime
        .start(RuntimeScope {
            working_directory: Some(request.working_directory.clone()),
            run_root: Some(request.run_root.clone()),
        })
        .await
    {
        return Err(error_failure(
            normalize_cancel(&cancel, error, "start"),
            None,
            None,
            started,
        ));
    }
    if cancel.is_cancelled() {
        return Err(cancelled_failure(None, None, started, "start"));
    }
    let session = match runtime
        .create_session(
            CreateSessionRequest {
                working_directory: request.working_directory.clone(),
                title: request.title.clone(),
                agent: None,
                model: None,
            },
            cancel.clone(),
        )
        .await
    {
        Ok(session) => session,
        Err(error) => {
            return Err(error_failure(
                normalize_cancel(&cancel, error, "create session"),
                None,
                None,
                started,
            ));
        }
    };
    let session_id = session.id;
    if cancel.is_cancelled() {
        let _ = runtime.abort(&session_id).await;
        return Err(cancelled_failure(
            Some(session_id),
            None,
            started,
            "create session",
        ));
    }
    if let Err(error) = runtime
        .prompt(&session_id, &request.prompt, cancel.clone())
        .await
    {
        let _ = runtime.abort(&session_id).await;
        return Err(error_failure(
            normalize_cancel(&cancel, error, "prompt"),
            Some(session_id),
            None,
            started,
        ));
    }
    if cancel.is_cancelled() {
        let _ = runtime.abort(&session_id).await;
        return Err(cancelled_failure(Some(session_id), None, started, "prompt"));
    }

    let (event_tx, mut event_rx) = mpsc::channel::<OpenCodeEvent>(EVENT_CHANNEL_DEPTH);
    let forward_events: ExecEvents = events.clone();
    let forward_redactor = redactor.clone();
    let source = request.source;
    let forward_task = tokio::spawn(async move {
        let mut emitted = 0usize;
        while let Some(event) = event_rx.recv().await {
            if emitted >= MAX_FORWARDED_EVENTS {
                continue;
            }
            emit_open_code_event(&forward_events, &forward_redactor, source, &event).await;
            emitted = emitted.saturating_add(1);
        }
    });
    let stream_result = {
        let mut on_event = |event: &OpenCodeEvent| {
            let _ = event_tx.try_send(event.clone());
        };
        runtime
            .stream(
                &session_id,
                StreamOptions {
                    timeout: Some(request.timeout),
                    idle_timeout: None,
                },
                cancel.clone(),
                &mut on_event,
            )
            .await
    };
    drop(event_tx);
    let _ = tokio::time::timeout(Duration::from_millis(500), forward_task).await;

    let stream_outcome = match stream_result {
        Ok(outcome) => outcome,
        Err(error) => {
            let error = normalize_cancel(&cancel, error, "event stream");
            let _ = runtime.abort(&session_id).await;
            return Err(error_failure(error, Some(session_id), None, started));
        }
    };
    if let CompletionSignal::Error { code, message } = stream_outcome.completion {
        let error = if code.as_deref() == Some("session_deleted") {
            OpenCodeError::interrupted(message)
        } else {
            OpenCodeError::agent_failed(code, message)
        };
        let stats = if cancel.is_cancelled() {
            None
        } else {
            runtime.stats(&session_id, cancel.clone()).await.ok()
        };
        if cancel.is_cancelled() {
            return Err(cancelled_failure(
                Some(session_id),
                stats,
                started,
                "event stream",
            ));
        }
        return Err(error_failure(error, Some(session_id), stats, started));
    }
    if cancel.is_cancelled() {
        let _ = runtime.abort(&session_id).await;
        return Err(cancelled_failure(
            Some(session_id),
            None,
            started,
            "event stream",
        ));
    }
    let transcript = match runtime.transcript(&session_id, cancel.clone()).await {
        Ok(transcript) => transcript,
        Err(error) => {
            return Err(error_failure(
                normalize_cancel(&cancel, error, "transcript"),
                Some(session_id),
                None,
                started,
            ));
        }
    };
    match transcript.outcome {
        Some(SessionOutcome::Failed) => {
            let (code, message) = transcript.error.map_or_else(
                || (None, "OpenCode session failed".to_owned()),
                |error| (error.code, error.message),
            );
            let stats = if cancel.is_cancelled() {
                None
            } else {
                runtime.stats(&session_id, cancel.clone()).await.ok()
            };
            if cancel.is_cancelled() {
                return Err(cancelled_failure(
                    Some(session_id),
                    stats,
                    started,
                    "transcript",
                ));
            }
            return Err(error_failure(
                OpenCodeError::agent_failed(code, message),
                Some(session_id),
                stats,
                started,
            ));
        }
        Some(SessionOutcome::Interrupted) => {
            let message = transcript.error.map_or_else(
                || "OpenCode session was interrupted".to_owned(),
                |error| error.message,
            );
            let stats = if cancel.is_cancelled() {
                None
            } else {
                runtime.stats(&session_id, cancel.clone()).await.ok()
            };
            if cancel.is_cancelled() {
                return Err(cancelled_failure(
                    Some(session_id),
                    stats,
                    started,
                    "transcript",
                ));
            }
            return Err(error_failure(
                OpenCodeError::interrupted(message),
                Some(session_id),
                stats,
                started,
            ));
        }
        Some(SessionOutcome::Succeeded) | None => {}
    }
    let stats = match runtime.stats(&session_id, cancel.clone()).await {
        Ok(stats) => stats,
        Err(error) => {
            return Err(error_failure(
                normalize_cancel(&cancel, error, "stats"),
                Some(session_id),
                None,
                started,
            ));
        }
    };
    if cancel.is_cancelled() {
        return Err(cancelled_failure(
            Some(session_id),
            Some(stats),
            started,
            "stats",
        ));
    }
    let duration_ms = stats.duration_ms.unwrap_or_else(|| elapsed_ms(started));
    Ok(SessionSuccess {
        session_id,
        summary: transcript.summary,
        outcome: transcript.outcome.unwrap_or(SessionOutcome::Succeeded),
        stats,
        duration_ms,
        events_emitted: stream_outcome.events_emitted,
        skipped_events: stream_outcome.skipped_events,
        events_truncated: stream_outcome.events_truncated,
    })
}

async fn emit_open_code_event(
    events: &ExecEvents,
    redactor: &ExecRedactor,
    source: &str,
    event: &OpenCodeEvent,
) {
    let kind = match event.kind {
        OpenCodeEventKind::Session => "session",
        OpenCodeEventKind::Status => "status",
        OpenCodeEventKind::Text => "text",
        OpenCodeEventKind::Reasoning => "reasoning",
        OpenCodeEventKind::Tool => "tool",
        OpenCodeEventKind::Permission => "permission",
        OpenCodeEventKind::Usage => "usage",
        OpenCodeEventKind::Error => "error",
        OpenCodeEventKind::Idle => "idle",
        OpenCodeEventKind::Unknown => "unknown",
    };
    let signal = format!("{source}.{kind}");
    let text = event
        .text
        .as_deref()
        .map_or_else(String::new, |text| redactor.text(text, 1000));
    let level = if event.kind == OpenCodeEventKind::Error {
        "error"
    } else {
        "info"
    };
    let mut fields = json!({
        "source": source,
        "event_type": redactor.text(&event.event_type, 160),
        "text": text,
        "truncated": event.truncated,
    });
    if let Some(object) = fields.as_object_mut() {
        if let Some(tool) = event.tool_name.as_deref() {
            object.insert("tool".to_owned(), json!(redactor.text(tool, 128)));
        }
        if let Some(status) = event.tool_status.as_deref() {
            object.insert("status".to_owned(), json!(redactor.text(status, 64)));
        }
        if let Some(code) = event.error_code.as_deref() {
            object.insert("error_code".to_owned(), json!(redactor.text(code, 128)));
        }
        if event.input_tokens.is_some()
            || event.output_tokens.is_some()
            || event.cost_micros.is_some()
        {
            object.insert(
                "usage".to_owned(),
                json!({
                    "input_tokens": event.input_tokens,
                    "output_tokens": event.output_tokens,
                    "cost_micros": event.cost_micros,
                }),
            );
        }
    }
    events.signal(level, &signal, fields).await;
}
