//! Strict parsing of the stored worker command result envelope and kind-specific results.
//!
//! `QueueService::complete_command` stores a redacted, bounded envelope with the shape
//! `{lease_id, worker_id, idempotency_key, status, started_at_ms, finished_at_ms, result, error,
//! usage, artifacts}`. The completion hook parses this envelope with `deny_unknown_fields` and
//! deserializes `result` into the exact DTO for the command kind (`RunTaskResult` or
//! `MergeRunResult`). Malformed or mismatched payloads return typed [`QueueError::Validation`]
//! errors so the caller's transaction rolls back without fabricating transitions.

use atrium_contracts::common::TokenUsage;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{CommandError, MergeRunResult, RunTaskResult, WorkerArtifactRef};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::queue::{CommandCompletionStatus, CommandKind, CompletionContext, QueueError};

/// Maximum stored result payload bytes accepted by the queue (aligned with P2-01).
pub(crate) const MAX_EVIDENCE_BYTES: usize = 48 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredResultEnvelope {
    lease_id: Uuid,
    worker_id: Uuid,
    idempotency_key: Option<String>,
    status: String,
    started_at_ms: Option<i64>,
    finished_at_ms: Option<i64>,
    #[serde(default)]
    result: Option<Value>,
    #[serde(default)]
    error: Option<Value>,
    #[serde(default)]
    usage: Option<TokenUsage>,
    #[serde(default)]
    artifacts: Vec<WorkerArtifactRef>,
}

/// Parsed stored command result envelope shared with evidence persistence.
#[derive(Debug, Clone)]
pub(crate) struct ParsedStoredResult {
    pub envelope: StoredResultEnvelopeView,
    pub status: CommandCompletionStatus,
    pub error: Option<CommandError>,
    pub run_task: Option<RunTaskResult>,
    pub merge_run: Option<MergeRunResult>,
}

/// Public-side view of the parsed envelope fields (avoids exposing the private serde struct).
#[derive(Debug, Clone)]
pub(crate) struct StoredResultEnvelopeView {
    pub lease_id: Uuid,
    pub worker_id: Uuid,
    pub started_at_ms: Option<i64>,
    pub finished_at_ms: Option<i64>,
    pub usage: Option<TokenUsage>,
    pub artifacts: Vec<WorkerArtifactRef>,
}

fn is_empty_run_task_result(result: &RunTaskResult) -> bool {
    result.branch_name.is_none()
        && result.base_branch.is_none()
        && result.base_commit.is_none()
        && result.head_commit.is_none()
        && result.commits.is_empty()
        && result.changed_files.is_empty()
        && result.diff_stat.is_none()
        && result.diff_summary.is_none()
        && result.verify.is_none()
        && result.agent.is_none()
        && result.reviewer.is_none()
        && result.failure.is_none()
        && !result.dirty_tree
        && result.summary.is_none()
        && result.orchestrator_plan.is_none()
        && result.artifacts.is_empty()
}

/// Parses and validates the stored result envelope for the completion context.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] for malformed JSON, unknown fields, status/worker/kind
/// mismatches, missing required `result`/`error` objects or invalid `MergeRunResult` invariants.
#[allow(clippy::too_many_lines)]
pub(crate) fn parse_stored_result(
    context: &CompletionContext,
) -> Result<ParsedStoredResult, QueueError> {
    let envelope: StoredResultEnvelope = serde_json::from_value(context.stored_result.clone())
        .map_err(|_| QueueError::Validation("Malformed stored command result envelope."))?;
    let status = CommandCompletionStatus::parse(&envelope.status)
        .ok_or(QueueError::Validation("Malformed command result status."))?;
    if status != context.status {
        return Err(QueueError::Validation(
            "Command result status does not match the stored envelope.",
        ));
    }
    if let Some(worker_id) = context.worker_id
        && envelope.worker_id != worker_id
    {
        return Err(QueueError::Validation(
            "Command result worker does not match the stored envelope.",
        ));
    }
    let error = match &envelope.error {
        Some(value) if !value.is_null() => Some(
            serde_json::from_value::<CommandError>(value.clone())
                .map_err(|_| QueueError::Validation("Malformed command error object."))?,
        ),
        _ => None,
    };
    if status == CommandCompletionStatus::Failed && error.is_none() {
        return Err(QueueError::Validation(
            "Failed command result requires an error object.",
        ));
    }
    let _ = envelope.idempotency_key.as_deref();
    let view = StoredResultEnvelopeView {
        lease_id: envelope.lease_id,
        worker_id: envelope.worker_id,
        started_at_ms: envelope.started_at_ms,
        finished_at_ms: envelope.finished_at_ms,
        usage: envelope.usage,
        artifacts: envelope.artifacts,
    };
    match context.kind {
        CommandKind::RunTask => {
            let result = match &envelope.result {
                Some(value) if !value.is_null() => Some(
                    serde_json::from_value::<RunTaskResult>(value.clone()).map_err(|_| {
                        QueueError::Validation("Malformed run_task result payload.")
                    })?,
                ),
                _ => None,
            };
            if status == CommandCompletionStatus::Succeeded && result.is_none() {
                return Err(QueueError::Validation(
                    "Succeeded run_task result is missing its result payload.",
                ));
            }
            if let Some(result) = &result
                && is_empty_run_task_result(result)
            {
                return Err(QueueError::Validation("run_task result payload is empty."));
            }
            Ok(ParsedStoredResult {
                envelope: view,
                status,
                error,
                run_task: result,
                merge_run: None,
            })
        }
        CommandKind::MergeRun => {
            let result = match &envelope.result {
                Some(value) if !value.is_null() => {
                    let mut result = serde_json::from_value::<MergeRunResult>(value.clone())
                        .map_err(|_| {
                            QueueError::Validation("Malformed merge_run result payload.")
                        })?;
                    // The queue redactor can false-positive on standard task branch names such
                    // as `atrium/task-<uuid>`; fall back to the server-known run branch.
                    if result
                        .task_branch
                        .as_deref()
                        .is_some_and(|branch| branch.contains("[REDACTED]"))
                    {
                        result.task_branch = None;
                    }
                    Some(result)
                }
                _ => None,
            };
            if status == CommandCompletionStatus::Succeeded && result.is_none() {
                return Err(QueueError::Validation(
                    "Succeeded merge_run result is missing its result payload.",
                ));
            }
            if let Some(result) = &result
                && let Err(_issues) = result.validate()
            {
                return Err(QueueError::Validation(
                    "merge_run result failed contract validation.",
                ));
            }
            Ok(ParsedStoredResult {
                envelope: view,
                status,
                error,
                run_task: None,
                merge_run: result,
            })
        }
    }
}

/// Combines optional text fragments into a single bounded classifier feedback string.
#[must_use]
pub(crate) fn combine_feedback(fragments: &[Option<&str>]) -> Option<String> {
    let mut combined = String::new();
    for fragment in fragments.iter().flatten() {
        let trimmed = fragment.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(trimmed);
    }
    if combined.is_empty() {
        None
    } else {
        // Keep classifier feedback bounded well below event/result caps.
        Some(combined.chars().take(16_000).collect())
    }
}
