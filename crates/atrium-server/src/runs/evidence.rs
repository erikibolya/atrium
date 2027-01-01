//! Redacted, bounded run evidence persistence and `run.event` emission.
//!
//! The completion hook stores the core run columns through the P2-01 `update_run_in_tx` helper
//! and records the richer evidence envelope (commits, changed files, diff summary, verify output,
//! agent stats/session/tokens/cost, reviewer verdict/findings/feedback/summary, failure
//! diagnostics, dirty flag and artifact refs) as a bounded `run.event` payload. Every string is
//! redacted through `atrium_core::redaction` before storage; the event helper re-redacts and caps
//! payloads again before insert.

use atrium_contracts::common::TokenUsage;
use atrium_contracts::validation::JsonSize;
use atrium_contracts::worker::{CommandError, ReviewerOutcome, RunTaskResult, WorkerArtifactRef};
use atrium_core::redaction::{RedactionConfig, bound_text};
use serde_json::{Map, Value, json};
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::{
    CompletionContext, MAX_VERIFY_OUTPUT_CHARS, NewEvent, QueueActor, QueueError, RunRecord,
    TaskRecord, UpdateRunInput, append_event_in_tx, record_audit_in_tx, update_run_in_tx,
};
use crate::runs::result::{MAX_EVIDENCE_BYTES, ParsedStoredResult};

/// Maximum findings/commits/artifacts kept in one evidence event payload.
const MAX_EVIDENCE_LIST_ITEMS: usize = 50;
/// Maximum changed file paths kept in one evidence event payload.
const MAX_CHANGED_FILES: usize = 200;

/// Redacts and bounds a text field to at most `max_chars` Unicode scalar values.
#[must_use]
pub(crate) fn redact_bounded(input: &str, max_chars: usize) -> String {
    let redacted = RedactionConfig::default()
        .with_max_chars(max_chars)
        .redact_text(input);
    bound_text(&redacted, max_chars)
}

/// Bounds a structural identifier (branch, commit SHA, relative path) without applying
/// free-text secret patterns that would false-positive on names such as `atrium/task-<uuid>`.
#[must_use]
pub(crate) fn bound_identifier(input: &str, max_chars: usize) -> String {
    bound_text(input.trim(), max_chars)
}

/// Returns a bounded runtime-reported model identity only when it is a valid credential-safe
/// model reference. Malformed or credential-bearing reported models are dropped so they can never
/// enter persisted run evidence or run detail (including for failed sessions).
#[must_use]
pub(crate) fn runtime_model_evidence(input: Option<&str>) -> Option<String> {
    let value = atrium_contracts::model_defaults::valid_model_reference(input?)?;
    let bounded = redact_bounded(value, 256);
    (!bounded.is_empty()).then_some(bounded)
}

fn trim_redact_bounded(input: &str, max_chars: usize) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        None
    } else {
        let value = bound_identifier(trimmed, max_chars);
        (!value.is_empty()).then_some(value)
    }
}

#[allow(clippy::cast_precision_loss)]
fn cost_usd_from_micros(cost_micros: u64) -> f64 {
    (cost_micros as f64) / 1_000_000.0
}

fn token_parts(usage: Option<&TokenUsage>) -> (Option<i64>, Option<i64>, Option<f64>) {
    match usage {
        Some(usage) => (
            Some(i64::try_from(usage.input_tokens).unwrap_or(i64::MAX)),
            Some(i64::try_from(usage.output_tokens).unwrap_or(i64::MAX)),
            Some(cost_usd_from_micros(usage.cost_micros)),
        ),
        None => (None, None, None),
    }
}

fn usage_json(usage: &TokenUsage) -> Value {
    json!({
        "input_tokens": usage.input_tokens,
        "output_tokens": usage.output_tokens,
        "cost_micros": usage.cost_micros,
    })
}

fn error_json(error: &CommandError) -> Value {
    json!({
        "code": redact_bounded(&error.code, 128),
        "classification": error.classification.as_str(),
        "retryable": error.retryable,
        "message": redact_bounded(&error.message, 1_000),
        "details": bounded_json(&Value::Object(error.details.clone()), 2_000),
    })
}

fn bounded_json(value: &Value, max_bytes: usize) -> Value {
    let redacted = RedactionConfig::default().redact_json_value(value);
    match JsonSize::measure(&redacted) {
        Ok(size) if size.required() <= max_bytes => redacted,
        Ok(size) => json!({ "truncated": true, "bytes": size.compact }),
        Err(_) => json!({ "truncated": true }),
    }
}

fn artifact_json(artifact: &WorkerArtifactRef) -> Value {
    json!({
        "kind": bound_identifier(&artifact.kind, 64),
        "path": bound_identifier(&artifact.path, 512),
        "sha256": artifact.sha256.as_str(),
        "size_bytes": artifact.size_bytes,
        "mime": bound_identifier(&artifact.mime, 100),
    })
}

fn findings_json(reviewer: &ReviewerOutcome) -> Vec<Value> {
    reviewer
        .findings
        .iter()
        .take(MAX_EVIDENCE_LIST_ITEMS)
        .map(|finding| {
            json!({
                "file": bound_identifier(&finding.file, 512),
                "line": finding.line,
                "severity": finding.severity.as_str(),
                "message": redact_bounded(&finding.message, 1_000),
            })
        })
        .collect()
}

fn reviewer_json(reviewer: &ReviewerOutcome) -> Value {
    json!({
        "verdict": reviewer.verdict.map(atrium_contracts::domain::ReviewVerdict::as_str),
        "findings": findings_json(reviewer),
        "feedback": reviewer.feedback.as_deref().map(|text| redact_bounded(text, 8_000)),
        "summary": reviewer.summary.as_deref().map(|text| redact_bounded(text, 2_000)),
        "session_id": reviewer.session_id.as_deref().map(|text| redact_bounded(text, 512)),
        "model": runtime_model_evidence(reviewer.model.as_deref()),
        "failure": reviewer.failure.as_ref().map(error_json),
    })
}

/// Bound the redacted text, counting any additional truncation at this surface.
/// Redaction itself (including a shorter replacement) is not a truncation.
pub(crate) fn verify_output(text: &str, limit: usize) -> (String, bool) {
    let redacted = RedactionConfig::default().redact_text(text);
    let truncated = redacted.chars().nth(limit).is_some();
    (bound_text(&redacted, limit), truncated)
}

fn verify_json(result: &RunTaskResult) -> Option<Value> {
    result.verify.as_ref().map(|verify| {
        let (output, truncated) = verify_output(&verify.output, 8_000);
        json!({
            "command": redact_bounded(&verify.command, 4_000),
            "exit_code": verify.exit_code,
            "timed_out": verify.timed_out,
            "duration_ms": verify.duration_ms,
            "output_truncated": verify.output_truncated || truncated,
            "output": output,
        })
    })
}

fn agent_json(result: &RunTaskResult) -> Option<Value> {
    result.agent.as_ref().map(|agent| {
        json!({
            "session_id": agent.session_id.as_deref().map(|text| redact_bounded(text, 512)),
            "model": runtime_model_evidence(agent.model.as_deref()),
            "duration_ms": agent.duration_ms,
            "usage": usage_json(&agent.usage),
            "stats": bounded_json(&Value::Object(agent.stats.clone()), 4_000),
        })
    })
}

fn failure_json(result: &RunTaskResult) -> Option<Value> {
    result.failure.as_ref().map(|failure| {
        json!({
            "reason": failure.reason.as_str(),
            "proposed_classification": failure.classification.as_str(),
            "message": redact_bounded(&failure.message, 1_000),
            "diagnostics": bounded_json(&Value::Object(failure.diagnostics.clone()), 2_000),
            "retryable": failure.retryable,
        })
    })
}

fn compact_evidence_payload(
    parsed: &ParsedStoredResult,
    result: Option<&RunTaskResult>,
    task: &TaskRecord,
    run: &RunRecord,
) -> Value {
    let mut map = Map::new();
    map.insert("truncated".to_owned(), Value::Bool(true));
    map.insert("attempt_number".to_owned(), Value::from(run.attempt_number));
    map.insert(
        "status".to_owned(),
        Value::String(parsed.status.as_str().to_owned()),
    );
    map.insert(
        "task_kind".to_owned(),
        Value::String(task.kind.as_str().to_owned()),
    );
    if let Some(result) = result {
        map.insert("dirty_tree".to_owned(), Value::Bool(result.dirty_tree));
        if let Some(summary) = result.summary.as_deref() {
            map.insert(
                "summary".to_owned(),
                Value::String(redact_bounded(summary, 2_000)),
            );
        }
        if let Some(verify) = result.verify.as_ref() {
            map.insert("verify_exit_code".to_owned(), json!(verify.exit_code));
            map.insert("verify_timed_out".to_owned(), Value::Bool(verify.timed_out));
            map.insert("verify_duration_ms".to_owned(), json!(verify.duration_ms));
            map.insert(
                "verify_output_truncated".to_owned(),
                json!(verify.output_truncated),
            );
            map.insert("verify_output_omitted".to_owned(), Value::Bool(true));
        }
        if let Some(reviewer) = result.reviewer.as_ref() {
            map.insert(
                "reviewer_verdict".to_owned(),
                json!(
                    reviewer
                        .verdict
                        .map(atrium_contracts::domain::ReviewVerdict::as_str)
                ),
            );
        }
        if let Some(failure) = result.failure.as_ref() {
            map.insert(
                "failure_reason".to_owned(),
                Value::String(failure.reason.as_str().to_owned()),
            );
        }
        map.insert(
            "changed_files_count".to_owned(),
            Value::from(u64::try_from(result.changed_files.len()).unwrap_or(u64::MAX)),
        );
        map.insert(
            "commits_count".to_owned(),
            Value::from(u64::try_from(result.commits.len()).unwrap_or(u64::MAX)),
        );
    }
    if let Some(error) = parsed.error.as_ref() {
        map.insert(
            "error_code".to_owned(),
            Value::String(redact_bounded(&error.code, 128)),
        );
        map.insert(
            "error_message".to_owned(),
            Value::String(redact_bounded(&error.message, 1_000)),
        );
    }
    Value::Object(map)
}

#[allow(clippy::too_many_lines)]
fn evidence_payload(
    parsed: &ParsedStoredResult,
    result: Option<&RunTaskResult>,
    task: &TaskRecord,
    run: &RunRecord,
) -> Value {
    let mut map = Map::new();
    map.insert("attempt_number".to_owned(), Value::from(run.attempt_number));
    map.insert(
        "status".to_owned(),
        Value::String(parsed.status.as_str().to_owned()),
    );
    map.insert(
        "task_kind".to_owned(),
        Value::String(task.kind.as_str().to_owned()),
    );
    map.insert("worker_id".to_owned(), json!(parsed.envelope.worker_id));
    map.insert("lease_id".to_owned(), json!(parsed.envelope.lease_id));
    map.insert(
        "worker_started_at_ms".to_owned(),
        json!(parsed.envelope.started_at_ms),
    );
    map.insert(
        "worker_finished_at_ms".to_owned(),
        json!(parsed.envelope.finished_at_ms),
    );
    if let Some(usage) = parsed.envelope.usage.as_ref() {
        map.insert("worker_usage".to_owned(), usage_json(usage));
    }
    if let Some(error) = parsed.error.as_ref() {
        map.insert("error".to_owned(), error_json(error));
    }
    if let Some(result) = result {
        map.insert(
            "branch_name".to_owned(),
            json!(
                result
                    .branch_name
                    .as_deref()
                    .map(|value| redact_bounded(value.trim(), 256))
            ),
        );
        map.insert(
            "base_branch".to_owned(),
            json!(
                result
                    .base_branch
                    .as_deref()
                    .map(|value| redact_bounded(value.trim(), 255))
            ),
        );
        map.insert(
            "base_commit".to_owned(),
            json!(
                result
                    .base_commit
                    .as_deref()
                    .map(|value| redact_bounded(value.trim(), 128))
            ),
        );
        map.insert(
            "head_commit".to_owned(),
            json!(
                result
                    .head_commit
                    .as_deref()
                    .map(|value| redact_bounded(value.trim(), 128))
            ),
        );
        map.insert(
            "commits".to_owned(),
            Value::Array(
                result
                    .commits
                    .iter()
                    .take(MAX_EVIDENCE_LIST_ITEMS)
                    .map(|commit| {
                        json!({
                            "sha": bound_identifier(&commit.sha, 128),
                            "subject": redact_bounded(&commit.subject, 200),
                        })
                    })
                    .collect(),
            ),
        );
        map.insert(
            "changed_files".to_owned(),
            Value::Array(
                result
                    .changed_files
                    .iter()
                    .take(MAX_CHANGED_FILES)
                    .map(|path| Value::String(bound_identifier(path, 512)))
                    .collect(),
            ),
        );
        map.insert(
            "diff_stat".to_owned(),
            json!(
                result
                    .diff_stat
                    .as_deref()
                    .map(|text| redact_bounded(text, 4_000))
            ),
        );
        map.insert(
            "diff_summary".to_owned(),
            json!(
                result
                    .diff_summary
                    .as_deref()
                    .map(|text| redact_bounded(text, 4_000))
            ),
        );
        map.insert(
            "summary".to_owned(),
            json!(
                result
                    .summary
                    .as_deref()
                    .map(|text| redact_bounded(text, 2_000))
            ),
        );
        map.insert("dirty_tree".to_owned(), Value::Bool(result.dirty_tree));
        if let Some(verify) = verify_json(result) {
            map.insert("verify".to_owned(), verify);
        }
        if let Some(agent) = agent_json(result) {
            map.insert("agent".to_owned(), agent);
        }
        if let Some(reviewer) = result.reviewer.as_ref() {
            map.insert("reviewer".to_owned(), reviewer_json(reviewer));
        }
        if let Some(failure) = failure_json(result) {
            map.insert("failure".to_owned(), failure);
        }
    }
    let artifacts: Vec<Value> = match result {
        Some(result) if !result.artifacts.is_empty() => result
            .artifacts
            .iter()
            .take(MAX_EVIDENCE_LIST_ITEMS)
            .map(artifact_json)
            .collect(),
        _ => parsed
            .envelope
            .artifacts
            .iter()
            .take(MAX_EVIDENCE_LIST_ITEMS)
            .map(artifact_json)
            .collect(),
    };
    map.insert("artifacts".to_owned(), Value::Array(artifacts));

    let redacted = RedactionConfig::default().redact_json_value(&Value::Object(map));
    if JsonSize::measure(&redacted).is_ok_and(|size| size.required() <= MAX_EVIDENCE_BYTES) {
        redacted
    } else {
        compact_evidence_payload(parsed, result, task, run)
    }
}

/// Emits a typed `run.event` envelope event with bounded/redacted inner payload.
///
/// # Errors
///
/// Returns queue validation/payload/conflict/database errors from the append helper.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn append_run_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    run_id: Uuid,
    worker_id: Option<Uuid>,
    event_type: &'static str,
    payload: Value,
    actor: QueueActor,
    now: OffsetDateTime,
    run_revision: Option<u64>,
) -> Result<(), QueueError> {
    let mut object = match payload {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    object.insert(
        "event_type".to_owned(),
        Value::String(event_type.to_owned()),
    );
    object.insert("run_id".to_owned(), Value::String(run_id.to_string()));
    object.insert("task_id".to_owned(), Value::String(task_id.to_string()));
    // Centralized assignment injection so every `run.event` payload exposes the persisted
    // run-to-agent assignment (permanent or temporary externalist) when present.
    if let Some(row) = sqlx::query("SELECT agent_id, temporary_agent_id FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await?
    {
        if let Some(agent_id) = row.try_get::<Option<Uuid>, _>("agent_id")? {
            object.insert("agent_id".to_owned(), Value::String(agent_id.to_string()));
        }
        if let Some(temporary_agent_id) = row.try_get::<Option<Uuid>, _>("temporary_agent_id")? {
            object.insert(
                "temporary_agent_id".to_owned(),
                Value::String(temporary_agent_id.to_string()),
            );
        }
    }
    let event = NewEvent::new(
        "run.event",
        Some(project_id),
        actor,
        Value::Object(object),
        now,
    )
    .with_links(Some(task_id), Some(run_id), worker_id)
    .with_resource("run", run_id.to_string(), run_revision);
    append_event_in_tx(tx, &event).await?;
    Ok(())
}

/// Persists run evidence columns and the bounded evidence event for one `run_task` result.
///
/// # Errors
///
/// Returns validation/conflict/database errors from `update_run_in_tx`, event append or audit.
#[allow(clippy::too_many_lines)]
pub(crate) async fn persist_run_task_evidence_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
    run: &RunRecord,
    task: &TaskRecord,
    parsed: &ParsedStoredResult,
    actor: QueueActor,
    now: OffsetDateTime,
) -> Result<RunRecord, QueueError> {
    let result = parsed.run_task.as_ref();
    let branch_name = result
        .and_then(|result| result.branch_name.as_deref())
        .and_then(|value| trim_redact_bounded(value, 256));
    let base_branch = result
        .and_then(|result| result.base_branch.as_deref())
        .and_then(|value| trim_redact_bounded(value, 255));
    let base_commit = result
        .and_then(|result| result.base_commit.as_deref())
        .and_then(|value| trim_redact_bounded(value, 128));
    let head_commit = result
        .and_then(|result| result.head_commit.as_deref())
        .and_then(|value| trim_redact_bounded(value, 128));
    let verify = result.and_then(|result| {
        result.verify.as_ref().map(|verify| {
            (
                redact_bounded(verify.command.trim(), 4_000),
                verify.exit_code,
                redact_bounded(&verify.output, MAX_VERIFY_OUTPUT_CHARS),
            )
        })
    });
    let usage = parsed
        .envelope
        .usage
        .as_ref()
        .or_else(|| result.and_then(|result| result.agent.as_ref().map(|agent| &agent.usage)));
    let (tokens_in, tokens_out, cost_usd) = token_parts(usage);
    let has_update = branch_name.is_some()
        || base_branch.is_some()
        || base_commit.is_some()
        || head_commit.is_some()
        || verify.is_some()
        || usage.is_some();
    let updated_run = if has_update {
        update_run_in_tx(
            tx,
            &UpdateRunInput {
                run_id: run.id,
                expected_revision: Some(run.revision),
                branch_name: branch_name.map(Some),
                base_branch: base_branch.map(Some),
                base_commit: base_commit.map(Some),
                head_commit: head_commit.map(Some),
                merge_commit: None,
                verify_command: verify.as_ref().map(|value| Some(value.0.clone())),
                verify_exit_code: verify.as_ref().map(|value| value.1),
                verify_output: verify.as_ref().map(|value| Some(value.2.clone())),
                tokens_in,
                tokens_out,
                cost_usd,
                started_at: None,
                finished_at: None,
                actor,
                now,
            },
        )
        .await?
    } else {
        run.clone()
    };

    let payload = evidence_payload(parsed, result, task, &updated_run);
    append_run_event_in_tx(
        tx,
        task.project_id,
        task.id,
        run.id,
        context.worker_id,
        "run.evidence_recorded",
        payload,
        actor,
        now,
        Some(updated_run.revision),
    )
    .await?;

    let mut metadata = Map::new();
    metadata.insert("task_id".to_owned(), json!(task.id));
    metadata.insert("status".to_owned(), json!(parsed.status.as_str()));
    metadata.insert(
        "changed_files_count".to_owned(),
        json!(result.map_or(0, |value| value.changed_files.len())),
    );
    metadata.insert(
        "commit_count".to_owned(),
        json!(result.map_or(0, |value| value.commits.len())),
    );
    if let Some(verify) = verify.as_ref() {
        metadata.insert("verify_exit_code".to_owned(), json!(verify.1));
    }
    if let Some(result) = result {
        metadata.insert("dirty_tree".to_owned(), json!(result.dirty_tree));
        metadata.insert(
            "reviewer_verdict".to_owned(),
            json!(
                result
                    .reviewer
                    .as_ref()
                    .and_then(|reviewer| reviewer.verdict)
                    .map(atrium_contracts::domain::ReviewVerdict::as_str)
            ),
        );
    }
    record_audit_in_tx(
        tx,
        actor,
        "run.evidence_recorded",
        Some(task.project_id),
        "run",
        run.id,
        Value::Object(metadata),
    )
    .await?;
    Ok(updated_run)
}
