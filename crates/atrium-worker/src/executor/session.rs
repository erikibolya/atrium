//! One bounded `OpenCode` prompt session (start, create session, prompt, stream, transcript,
//! stats, abort/stop) on the P2-05 [`OpenCodeRuntime`] trait.
//!
//! The P2-05 high-level `run_agent_prompt` helper passes `run_root: None` to `start`, which the
//! worker-managed `OpenCode` process launcher rejects because it needs an isolated run root. The
//! executor therefore drives the runtime trait directly with an explicit run-scoped directory and
//! also gets finer cancellation/abort and partial-evidence control.

#![allow(clippy::too_many_lines, clippy::result_large_err)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use atrium_contracts::quota::Edge;
use serde_json::json;
use tokio::sync::mpsc;

use crate::exec::CancelToken;
use crate::opencode::{
    CompletionSignal, CreateSessionRequest, OpenCodeError, OpenCodeEvent, OpenCodeEventKind,
    OpenCodeRuntime, RuntimeScope, SessionOutcome, SessionStats, StreamOptions, StreamUsage,
    is_credential_model_validation_error, validate_model_ref,
};

use super::{ExecEvents, ExecRedactor, events_for};

/// Maximum events forwarded to the event sink per session.
///
/// Long autonomous runs emit many progress events; keep enough headroom to retain a useful trace
/// and emit one explicit truncation notice when the cap is reached instead of silently stopping.
const MAX_FORWARDED_EVENTS: usize = 4096;
/// Bounded time allowed to fetch final stats after cancellation/error so actual model usage is
/// not lost while cancellation still returns promptly.
const BEST_EFFORT_STATS_TIMEOUT: Duration = Duration::from_secs(2);
/// Channel depth between the runtime event callback and the async event emitter.
const EVENT_CHANNEL_DEPTH: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ForwardDecision {
    Emit,
    NotifyTruncation,
    Drop,
}

struct EventForwardBudget {
    emitted: usize,
    truncation_notified: bool,
}

impl EventForwardBudget {
    const fn new() -> Self {
        Self {
            emitted: 0,
            truncation_notified: false,
        }
    }

    fn next(&mut self, limit: usize) -> ForwardDecision {
        if self.emitted < limit {
            self.emitted = self.emitted.saturating_add(1);
            ForwardDecision::Emit
        } else if !self.truncation_notified {
            self.truncation_notified = true;
            ForwardDecision::NotifyTruncation
        } else {
            ForwardDecision::Drop
        }
    }
}

/// Request for one bounded prompt session.
pub(super) struct SessionRequest {
    pub(super) working_directory: PathBuf,
    pub(super) run_root: PathBuf,
    pub(super) title: String,
    pub(super) prompt: String,
    /// Effective full model reference (`provider/id#variant`) overriding the worker default.
    pub(super) model: Option<String>,
    pub(super) timeout: Duration,
    pub(super) source: &'static str,
    /// `OpenCode` agent name selected from role configuration.
    pub(super) agent: Option<String>,
    /// Logical role and read-only constraint, independent of the runtime's agent ID.
    pub(super) role: Option<(String, bool)>,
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

async fn best_effort_stats(
    runtime: &dyn OpenCodeRuntime,
    session_id: &str,
    streamed_usage: &StreamUsage,
    requested_safe: Option<&str>,
) -> Option<SessionStats> {
    let cancel = CancelToken::new();
    match tokio::time::timeout(BEST_EFFORT_STATS_TIMEOUT, runtime.stats(session_id, cancel)).await {
        Ok(Ok(mut stats)) => {
            streamed_usage.fill_missing(&mut stats);
            let _ =
                crate::opencode::validate_and_sanitize_session_stats(requested_safe, &mut stats);
            Some(stats)
        }
        Ok(Err(_)) | Err(_) => (!streamed_usage.is_empty())
            .then(|| streamed_usage.fallback_stats(session_id, None, None)),
    }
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

struct SessionProgress {
    started: Instant,
    session_id: Option<String>,
    usage: StreamUsage,
}

/// Runs one prompt session through `runtime`, forwarding bounded/redacted progress events.
///
/// `runtime.stop()` is always attempted before returning (cancels any managed process group).
pub(super) async fn run_prompt_session(
    runtime: &Arc<dyn OpenCodeRuntime>,
    request: &SessionRequest,
    cancel: CancelToken,
    context: &crate::runtime::CommandContext,
    redactor: &ExecRedactor,
    mut review: Option<&mut super::run_task::ReviewTrace>,
) -> Result<SessionSuccess, SessionFailure> {
    let started = Instant::now();
    let mut progress = SessionProgress {
        started,
        session_id: None,
        usage: StreamUsage::default(),
    };
    // Keep the HTTP/SSE state machine out of the parent task and the
    // reviewer's cancellation/deadline select. Moving the full future through
    // both can exhaust the Windows executable's 1 MiB stack on V2 review.
    let run = Box::pin(run_prompt_session_inner(
        runtime,
        request,
        cancel,
        context,
        redactor,
        &mut progress,
        review.as_mut().map(|trace| &mut trace.meter),
    ));
    // Both the Designer's frozen budget and the reviewer's remaining budget apply
    // to the whole session, including preflight, transcript and stats. Cleanup
    // may collect usage briefly after expiry; it never submits another prompt.
    let result = if matches!(request.source, "reviewer" | "design.generate") {
        let completed = tokio::select! {
            biased;
            () = context.cancellation.cancelled() => Err(OpenCodeError::cancelled(request.source)),
            () = tokio::time::sleep(request.timeout) => Err(OpenCodeError::timeout(request.source, request.timeout)),
            result = run => Ok(result),
        };
        match completed {
            Ok(result) => result,
            Err(error) => {
                let stats = if let Some(id) = progress.session_id.as_deref() {
                    if let Some(usage) = runtime.take_stream_usage(id) {
                        progress.usage.observe_usage_info(&usage);
                    }
                    let _ =
                        tokio::time::timeout(BEST_EFFORT_STATS_TIMEOUT, runtime.abort(id)).await;
                    best_effort_stats(
                        runtime.as_ref(),
                        id,
                        &progress.usage,
                        request.model.as_deref(),
                    )
                    .await
                } else {
                    None
                };
                Err(error_failure(error, progress.session_id, stats, started))
            }
        }
    } else {
        run.await
    };
    if let Some(trace) = review {
        trace.unconfirmed_stop |= !runtime.stop_and_confirm().await;
    } else {
        let _ = runtime.stop().await;
    }
    result
}

async fn run_prompt_session_inner(
    runtime: &Arc<dyn OpenCodeRuntime>,
    request: &SessionRequest,
    cancel: CancelToken,
    context: &crate::runtime::CommandContext,
    redactor: &ExecRedactor,
    progress: &mut SessionProgress,
    mut review: Option<&mut super::quota::ReviewMeter>,
) -> Result<SessionSuccess, SessionFailure> {
    let started = progress.started;
    let events = events_for(context, redactor);
    if cancel.is_cancelled() {
        return Err(cancelled_failure(None, None, started, "start"));
    }
    if let Some(model) = request.model.as_deref() {
        if let Err(error) = validate_model_ref(model) {
            let label = if is_credential_model_validation_error(error.message()) {
                "[REDACTED]".to_owned()
            } else {
                redactor.text(model, 200)
            };
            return Err(error_failure(
                OpenCodeError::model_unavailable(
                    label.clone(),
                    format!(
                        "model reference '{label}' is invalid ({}); expected provider/id with optional #variant. The run was stopped before prompting; no fallback provider/model was attempted.",
                        error.message()
                    ),
                ),
                None,
                None,
                started,
            ));
        }
        if let Err(error) = runtime.check_model_available(model).await {
            return Err(error_failure(
                normalize_cancel(&cancel, error, "model preflight"),
                None,
                None,
                started,
            ));
        }
    }
    if cancel.is_cancelled() {
        return Err(cancelled_failure(None, None, started, "start"));
    }
    let health = runtime
        .start(RuntimeScope {
            working_directory: Some(request.working_directory.clone()),
            run_root: Some(request.run_root.clone()),
        })
        .await
        .map_err(|error| {
            error_failure(
                normalize_cancel(&cancel, error, "start"),
                None,
                None,
                started,
            )
        })?;
    if cancel.is_cancelled() {
        return Err(cancelled_failure(None, None, started, "start"));
    }
    let _probe = context.services.track_runtime(Arc::clone(runtime));
    let runtime = runtime.as_ref();
    let mut create = CreateSessionRequest {
        working_directory: request.working_directory.clone(),
        title: request.title.clone(),
        agent: request.agent.clone(),
        model: request.model.clone(),
    };
    if request.source == "reviewer"
        && request
            .role
            .as_ref()
            .is_some_and(|(role, _)| role == "orchestrator")
        && !health.version.starts_with("2.")
    {
        return Err(error_failure(
            OpenCodeError::config("Review diagnosis requires verified V2 inspection permissions."),
            None,
            None,
            started,
        ));
    }
    if health.version.starts_with("2.")
        && let Some((role, read_only)) = &request.role
    {
        create.agent = runtime
            .resolve_role_agent(&create, role, *read_only, &cancel)
            .await
            .map_err(|error| {
                error_failure(
                    normalize_cancel(&cancel, error, "agent preflight"),
                    None,
                    None,
                    started,
                )
            })?;
        if create.agent != request.agent {
            events
                .signal(
                    "info",
                    "agent.profile_resolved",
                    json!({
                        "role":redactor.text(role, 64),
                        "phase":request.source,
                        "runtime_agent":create.agent.as_ref().map(|name|redactor.text(name, 120)),
                        "project_default":create.agent.is_none(),
                    }),
                )
                .await;
        }
    }
    let session = match runtime.create_session(create, cancel.clone()).await {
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
    progress.session_id = Some(session_id.clone());
    if cancel.is_cancelled() {
        let _ = runtime.abort(&session_id).await;
        return Err(cancelled_failure(
            Some(session_id),
            None,
            started,
            "create session",
        ));
    }
    super::quota::capture(
        context,
        request,
        runtime,
        &health.version,
        Edge::Before,
        false,
        review.as_deref_mut(),
    )
    .await;
    let result = drive_prompt(
        runtime,
        request,
        cancel.clone(),
        events,
        redactor,
        session_id,
        progress,
    )
    .await;
    super::quota::capture(
        context,
        request,
        runtime,
        &health.version,
        Edge::After,
        result.is_err(),
        review,
    )
    .await;
    // Collect optional plugin diagnostics only after stats and metering. A missing
    // or stalled RPC must not change the prompt result or lose its accounting.
    if !cancel.is_cancelled()
        && health.version == crate::opencode::modulator::PIN
        && let Some(activation) = crate::opencode::Activation::for_command(context, request.source)
        && let Some(id) = progress.session_id.as_deref()
        && !crate::opencode::modulator::project_configuration(&request.working_directory)
    {
        let _ = tokio::time::timeout(Duration::from_millis(400), async {
            if let Some(raw) = runtime.modulator_rpc(id).await {
                for mut fields in activation.decode(id, &raw) {
                    fields["level"] = json!("info");
                    fields["signal"] = json!("agent.modulator");
                    context.events.try_modulator(&redactor.json(&fields));
                }
            }
        })
        .await;
    }
    result
}

async fn drive_prompt(
    runtime: &dyn OpenCodeRuntime,
    request: &SessionRequest,
    cancel: CancelToken,
    events: ExecEvents,
    redactor: &ExecRedactor,
    session_id: String,
    progress: &mut SessionProgress,
) -> Result<SessionSuccess, SessionFailure> {
    let started = progress.started;
    let streamed_usage = &mut progress.usage;
    let requested_safe = request
        .model
        .as_deref()
        .map(|model| redactor.text(model, 200));
    if cancel.is_cancelled() {
        let _ = runtime.abort(&session_id).await;
        return Err(cancelled_failure(Some(session_id), None, started, "prompt"));
    }
    if let Err(error) = runtime
        .prompt(&session_id, &request.prompt, cancel.clone())
        .await
    {
        let _ = runtime.abort(&session_id).await;
        // The prompt request may have reached OpenCode and started a paid model call even when
        // the HTTP acknowledgement failed (timeout, dropped connection or cancelled response).
        // Always try to fetch actual session usage so consumption is never lost; if stats are
        // unavailable the failed phase still records an honest unknown-usage entry.
        let stats = best_effort_stats(
            runtime,
            &session_id,
            streamed_usage,
            requested_safe.as_deref(),
        )
        .await;
        return Err(error_failure(
            normalize_cancel(&cancel, error, "prompt"),
            Some(session_id),
            stats,
            started,
        ));
    }
    if cancel.is_cancelled() {
        let _ = runtime.abort(&session_id).await;
        let stats = best_effort_stats(
            runtime,
            &session_id,
            streamed_usage,
            requested_safe.as_deref(),
        )
        .await;
        return Err(cancelled_failure(
            Some(session_id),
            stats,
            started,
            "prompt",
        ));
    }

    let (event_tx, mut event_rx) = mpsc::channel::<OpenCodeEvent>(EVENT_CHANNEL_DEPTH);
    let forward_events: ExecEvents = events;
    let forward_redactor = redactor.clone();
    let source = request.source;
    let forward_task = tokio::spawn(async move {
        let mut budget = EventForwardBudget::new();
        while let Some(event) = event_rx.recv().await {
            match budget.next(MAX_FORWARDED_EVENTS) {
                ForwardDecision::Emit => {
                    emit_open_code_event(&forward_events, &forward_redactor, source, &event).await;
                }
                ForwardDecision::NotifyTruncation => {
                    forward_events
                        .signal(
                            "warn",
                            &format!("{source}.events_truncated"),
                            json!({
                                "limit": MAX_FORWARDED_EVENTS,
                                "message": "Further progress events are not stored for this run; the agent continues running.",
                            }),
                        )
                        .await;
                }
                ForwardDecision::Drop => {}
            }
        }
    });
    let stream_result = {
        let mut on_event = |event: &OpenCodeEvent| {
            streamed_usage.observe(event);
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
    // Stop a failed stream before waiting on either event forwarding or the
    // optional snapshot. Capture cancellation at the original failure boundary.
    let stream_result =
        stream_result.map_err(|error| normalize_cancel(&cancel, error, "event stream"));
    if stream_result.is_err() {
        // The adapter may have observed billable usage beyond the callback event
        // cap. Retain the full aggregate before abort or any other await point.
        if let Some(usage) = runtime.take_stream_usage(&session_id) {
            streamed_usage.observe_usage_info(&usage);
        }
        let _ = runtime.abort(&session_id).await;
    }
    let _ = tokio::time::timeout(Duration::from_millis(500), forward_task).await;

    let stream_outcome = match stream_result {
        Ok(outcome) => {
            streamed_usage.observe_usage_info(&outcome.usage);
            outcome
        }
        Err(error) => {
            let stats = best_effort_stats(
                runtime,
                &session_id,
                streamed_usage,
                requested_safe.as_deref(),
            )
            .await;
            return Err(error_failure(error, Some(session_id), stats, started));
        }
    };
    if let CompletionSignal::Error { code, message } = stream_outcome.completion {
        let error = if code.as_deref() == Some("session_deleted") {
            OpenCodeError::interrupted(message)
        } else {
            OpenCodeError::agent_failed(code, message)
        };
        let stats = best_effort_stats(
            runtime,
            &session_id,
            streamed_usage,
            requested_safe.as_deref(),
        )
        .await;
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
        let stats = best_effort_stats(
            runtime,
            &session_id,
            streamed_usage,
            requested_safe.as_deref(),
        )
        .await;
        return Err(cancelled_failure(
            Some(session_id),
            stats,
            started,
            "event stream",
        ));
    }
    let transcript = match runtime.transcript(&session_id, cancel.clone()).await {
        Ok(transcript) => transcript,
        Err(error) => {
            let normalized = normalize_cancel(&cancel, error, "transcript");
            let stats = best_effort_stats(
                runtime,
                &session_id,
                streamed_usage,
                requested_safe.as_deref(),
            )
            .await;
            return Err(error_failure(normalized, Some(session_id), stats, started));
        }
    };
    match transcript.outcome {
        Some(SessionOutcome::Failed) => {
            let (code, message) = transcript.error.map_or_else(
                || (None, "OpenCode session failed".to_owned()),
                |error| (error.code, error.message),
            );
            let stats = best_effort_stats(
                runtime,
                &session_id,
                streamed_usage,
                requested_safe.as_deref(),
            )
            .await;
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
            let stats = best_effort_stats(
                runtime,
                &session_id,
                streamed_usage,
                requested_safe.as_deref(),
            )
            .await;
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
    let (mut stats, stats_from_runtime) = match runtime.stats(&session_id, cancel.clone()).await {
        Ok(mut stats) => {
            streamed_usage.fill_missing(&mut stats);
            (stats, true)
        }
        Err(_) if cancel.is_cancelled() => {
            let stats = best_effort_stats(
                runtime,
                &session_id,
                streamed_usage,
                requested_safe.as_deref(),
            )
            .await
            .or_else(|| {
                (!streamed_usage.is_empty()).then(|| {
                    streamed_usage.fallback_stats(
                        &session_id,
                        transcript.outcome,
                        Some(elapsed_ms(started)),
                    )
                })
            });
            return Err(cancelled_failure(Some(session_id), stats, started, "stats"));
        }
        Err(_) => (
            // Final stats failed after the stream/transcript succeeded; retain streamed usage
            // rather than losing actual consumption or retrying a completed model call.
            streamed_usage.fallback_stats(
                &session_id,
                transcript.outcome,
                Some(elapsed_ms(started)),
            ),
            false,
        ),
    };
    let identity_result = if stats_from_runtime {
        crate::opencode::validate_and_sanitize_session_stats(requested_safe.as_deref(), &mut stats)
    } else {
        Ok(())
    };
    if cancel.is_cancelled() {
        return Err(cancelled_failure(
            Some(session_id),
            Some(stats),
            started,
            "stats",
        ));
    }
    if let Err(error) = identity_result {
        return Err(error_failure(error, Some(session_id), Some(stats), started));
    }
    if stats_from_runtime {
        let actual = stats.model.as_deref().map_or("", str::trim);
        if let Some(requested) = request.model.as_deref()
            && let Some(mismatch) = crate::opencode::model_identity_mismatch(requested, actual)
        {
            let requested_safe = redactor.text(requested, 200);
            let actual_safe = redactor.text(actual, 200);
            let error = crate::opencode::model_identity_mismatch_error(
                &requested_safe,
                &actual_safe,
                &mismatch,
            );
            return Err(error_failure(error, Some(session_id), Some(stats), started));
        }
    }
    let outcome = match transcript.confirmed_outcome(&stats) {
        Ok(outcome) => outcome,
        Err(error) => return Err(error_failure(error, Some(session_id), Some(stats), started)),
    };
    let duration_ms = stats.duration_ms.unwrap_or_else(|| elapsed_ms(started));
    Ok(SessionSuccess {
        session_id,
        summary: transcript.summary,
        outcome,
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

#[cfg(test)]
mod tests {
    use super::{EventForwardBudget, ForwardDecision, MAX_FORWARDED_EVENTS};

    #[test]
    fn event_forward_budget_notifies_once_after_cap() {
        let mut budget = EventForwardBudget::new();
        for _ in 0..3 {
            assert_eq!(budget.next(3), ForwardDecision::Emit);
        }
        assert_eq!(budget.next(3), ForwardDecision::NotifyTruncation);
        assert_eq!(budget.next(3), ForwardDecision::Drop);
        assert_eq!(budget.next(3), ForwardDecision::Drop);
    }

    #[test]
    fn event_forward_budget_keeps_headroom_beyond_old_cap() {
        const OLD_CAP: usize = 256;
        let mut budget = EventForwardBudget::new();
        for _ in 0..MAX_FORWARDED_EVENTS {
            assert_eq!(budget.next(MAX_FORWARDED_EVENTS), ForwardDecision::Emit);
        }
        assert_eq!(
            budget.next(MAX_FORWARDED_EVENTS),
            ForwardDecision::NotifyTruncation
        );
        let mut old_budget = EventForwardBudget::new();
        for _ in 0..OLD_CAP {
            assert_eq!(old_budget.next(OLD_CAP), ForwardDecision::Emit);
        }
        assert_eq!(old_budget.next(OLD_CAP), ForwardDecision::NotifyTruncation);
    }
}
