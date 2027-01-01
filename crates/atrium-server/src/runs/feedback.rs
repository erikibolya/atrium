//! Task queue feedback access shared with worker payload construction.
//!
//! The worker `run_task` payload is rendered when a worker claims a command; it reads the latest
//! review decision feedback/findings, the previous run failure reason and the task's feedback
//! signature/streak/attention reason from persisted rows. Keeping this read model in one public
//! function gives P2-07/CLI/tests a stable seam and ensures completed review feedback is carried
//! into the next attempt's prompt and `RunTaskFeedback`.

use atrium_contracts::worker::{ReviewDiagnosis, RunTaskResult};
use atrium_core::prompt::PromptCaps;
use atrium_core::{FailureReason, ReviewFeedbackPolicy};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::audit::{AuditActor, AuditError, AuditRecord, AuditRepository};
use crate::queue::{CompletionContext, QueueError, WorkerCommandRecord, parse_failure_reason};
use crate::runs::evidence::redact_bounded;

const DIAGNOSIS_OFFER: &str = "run.review_diagnosis_offered";
const HANDOFF_CHARS: usize = 16_000;

mod findings;

/// Bind the optional session to this delivery, before returning its configuration.
/// The worker must still renew its live reviewer reservation immediately before use.
pub(crate) async fn record_diagnosis_offer(
    tx: &mut Transaction<'_, Postgres>,
    run_id: Uuid,
    command: &WorkerCommandRecord,
) -> Result<(), AuditError> {
    let offer = AuditRecord::custom(AuditActor::system(), DIAGNOSIS_OFFER)
        .with_project_id(command.project_id)
        .with_target_ref("run", run_id)
        .with_metadata(json!({
            "command_id": command.id, "worker_id": command.worker_id, "attempt": command.attempt
        }));
    AuditRepository::record_in_tx(tx, &offer).await?;
    Ok(())
}

/// Unsolicited diagnostics cannot stop a retry, even under full autonomy.
pub(super) async fn authorized_diagnosis(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
    result: &RunTaskResult,
) -> Result<Option<ReviewDiagnosis>, QueueError> {
    let Some(advice) = result
        .failure
        .as_ref()
        .and_then(|f| f.diagnostics.get("review_diagnosis"))
        .and_then(|v| ReviewDiagnosis::parse(&v.to_string()))
    else {
        return Ok(None);
    };
    let offered: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM audit_events WHERE target_type='run' AND target_id=$1
         AND project_id=$2 AND actor_type='system' AND action=$3 AND outcome='success'
         AND metadata @> $4)",
    )
    .bind(context.run_id)
    .bind(context.project_id)
    .bind(DIAGNOSIS_OFFER)
    .bind(Json(json!({
        "command_id":context.command_id, "worker_id":context.worker_id, "attempt":context.attempt
    })))
    .fetch_one(tx.as_mut())
    .await?;
    Ok(offered.then_some(advice))
}

/// Before 0.1.5 a genuine rejection could be stored as an empty system
/// decision. Recover just its findings after the decision passed team scoping.
/// Never replay diagnostic advice or rewrite the historical signature.
async fn legacy_findings(
    conn: &mut PgConnection,
    task: Uuid,
    run: Uuid,
) -> Result<Option<Value>, QueueError> {
    let row: Option<(Json<Value>, String)> = sqlx::query_as(
        "SELECT c.result->'result', p.verify_command FROM worker_commands c
         JOIN runs r ON r.id=c.run_id AND r.task_id=c.task_id
         JOIN tasks t ON t.id=r.task_id AND t.project_id=c.project_id
         JOIN projects p ON p.id=t.project_id
         WHERE r.task_id=$1 AND r.id=$2 AND t.kind='implementation' AND c.kind='run_task'
           AND c.status='failed' AND r.failure_reason='review_rejected' AND r.verify_exit_code=0
           AND r.head_commit=c.result#>>'{result,head_commit}' AND r.verify_command=p.verify_command
           AND c.result#>>'{error,code}'='review_rejected'",
    )
    .bind(task)
    .bind(run)
    .fetch_optional(conn)
    .await?;
    if let Some((Json(value), command)) = row
        && let Ok(result) = serde_json::from_value::<RunTaskResult>(value)
        && let Some(review) = super::completion::verified_rejection(&result, Some(&command))
        && !review.findings.is_empty()
    {
        return Ok(Some(json!(review.findings)));
    }
    Ok(None)
}

/// Persisted feedback/failure context for a task's next worker attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskFeedbackContext {
    /// Latest review/human/verify feedback text, including structured findings.
    pub previous_feedback: Option<String>,
    /// The scoped decision was an independent rejection, not a human or system action.
    pub(crate) reviewer_rejected: bool,
    /// Canonical feedback signature of the latest rejection or the task's stored signature.
    pub feedback_signature: Option<String>,
    /// Typed failure reason of the previous run when available.
    pub failure_reason: Option<FailureReason>,
    /// Consecutive repeats of the current feedback signature.
    pub same_signature_streak: u32,
    /// Why the task currently needs human attention, when blocked.
    pub needs_attention_reason: Option<String>,
}

/// Reserve space for the already bounded handoff in both the preview and the
/// actual worker prompt. The extra space covers escaped untrusted delimiters.
pub(crate) fn retry_caps(mut caps: PromptCaps, previous: Option<&str>) -> PromptCaps {
    if let Some(text) = previous {
        caps.previous_feedback_bytes = caps.previous_feedback_bytes.max(text.len());
        caps.total_bytes += text.len() * 2;
    }
    caps
}

fn format_previous_feedback(
    feedback: Option<&str>,
    findings: &Value,
    diagnosis: Option<&str>,
    reviewer_summary: Option<&str>,
) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(advice) = diagnosis {
        parts.push(format!("Orchestrator diagnosis: {advice}"));
    }
    // The policy can block on the summary even if a separate feedback field
    // exists. Don't let a long list of comments hide the actual request.
    for request in [reviewer_summary, feedback]
        .into_iter()
        .flatten()
        .filter_map(ReviewFeedbackPolicy::human_evidence_request)
    {
        let request = redact_bounded(request, 2_000);
        if !parts.contains(&request) {
            parts.push(request);
        }
    }
    if let Ok(findings) =
        serde_json::from_value::<Vec<atrium_contracts::domain::ReviewFinding>>(findings.clone())
    {
        findings::append(&mut parts, &findings);
    }
    if let Some(feedback) = feedback.map(str::trim).filter(|text| !text.is_empty())
        && !parts.iter().any(|part| part == feedback)
    {
        let left = findings::remaining(&parts);
        if left > 0 {
            parts.push(redact_bounded(feedback, left));
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(redact_bounded(&parts.join("\n"), HANDOFF_CHARS))
    }
}

/// Loads the task feedback context for worker payload construction.
///
/// `current_run_id` excludes the run currently being built from the "previous failure reason"
/// lookup so its own row is not reported as prior failure context.
///
/// # Errors
///
/// Returns database errors when PostgreSQL queries fail.
pub async fn load_task_feedback_for_run(
    pool: &PgPool,
    task_id: Uuid,
    current_run_id: Option<Uuid>,
) -> Result<Option<TaskFeedbackContext>, QueueError> {
    load_scoped_feedback(&mut *pool.acquire().await?, task_id, current_run_id, None).await
}

/// Never replay an earlier, obsolete decision when the latest decision is
/// outside the worker's grant. Preserve the task's retry counters either way.
pub(crate) async fn load_scoped_feedback(
    conn: &mut PgConnection,
    task_id: Uuid,
    current_run_id: Option<Uuid>,
    teams: Option<&[Uuid]>,
) -> Result<Option<TaskFeedbackContext>, QueueError> {
    let task_row = sqlx::query(
        "SELECT last_feedback_signature, same_signature_streak, needs_attention_reason \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(task_row) = task_row else {
        return Ok(None);
    };
    let task_signature: Option<String> = task_row.try_get("last_feedback_signature")?;
    let streak_i32: i32 = task_row.try_get("same_signature_streak")?;
    let same_signature_streak = u32::try_from(streak_i32.max(0)).unwrap_or(0);
    let needs_attention_reason: Option<String> = task_row.try_get("needs_attention_reason")?;

    let decision_row = sqlx::query(
        "SELECT run_id,feedback,feedback_signature,findings,diagnosis,reviewer_summary,reviewer_rejected,legacy FROM (
            SELECT run_id,feedback,feedback_signature,findings,
                   policy_snapshot #>> '{review_diagnosis,guidance}' AS diagnosis,
                   policy_snapshot->>'reviewer_summary' AS reviewer_summary,
                   (source='reviewer_agent' AND verdict='reject') AS reviewer_rejected,
                   (source='system' AND verdict='reject' AND findings='[]'
                    AND policy_snapshot @> '{\"decision\":\"system_failure\",\"failure_reason\":\"review_rejected\"}') AS legacy
            FROM review_decisions
            WHERE task_id = $1 AND policy_snapshot->>'action' IS DISTINCT FROM 'human_unblock'
            ORDER BY created_at DESC, id DESC LIMIT 1
         ) d WHERE $2::uuid[] IS NULL OR EXISTS(
            SELECT 1 FROM runs r WHERE r.id=d.run_id AND r.task_id=$1
              AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $2)",
    )
    .bind(task_id)
    .bind(teams)
    .fetch_optional(&mut *conn)
    .await?;
    let mut previous_feedback = None;
    let mut reviewer_rejected = false;
    let mut decision_signature = None;
    if let Some(row) = decision_row {
        let feedback: Option<String> = row.try_get("feedback")?;
        let signature: Option<String> = row.try_get("feedback_signature")?;
        let Json(mut findings): Json<Value> = row.try_get("findings")?;
        reviewer_rejected = row.try_get("reviewer_rejected")?;
        let advice: Option<String> = row.try_get("diagnosis")?;
        let trusted_advice = advice.as_deref().filter(|_| reviewer_rejected);
        let summary: Option<String> = row.try_get("reviewer_summary")?;
        let reviewer_summary = summary.as_deref().filter(|_| reviewer_rejected);
        if row.try_get::<bool, _>("legacy")?
            && let Some(recovered) = legacy_findings(conn, task_id, row.try_get("run_id")?).await?
        {
            findings = recovered;
            reviewer_rejected = true;
        }
        previous_feedback = format_previous_feedback(
            feedback.as_deref(),
            &findings,
            trusted_advice,
            reviewer_summary,
        );
        decision_signature = signature.filter(|value| !value.trim().is_empty());
    }
    let feedback_signature =
        decision_signature.or_else(|| task_signature.filter(|value| !value.trim().is_empty()));

    let previous_failure_raw: Option<String> = sqlx::query_scalar(
        "SELECT failure_reason FROM (
            SELECT failure_reason,agent_team_id,reviewer_team_id FROM runs
            WHERE task_id = $1 AND failure_reason IS NOT NULL AND ($2::uuid IS NULL OR id <> $2)
            ORDER BY attempt_number DESC, id DESC LIMIT 1
         ) r WHERE $3::uuid[] IS NULL OR array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $3",
    )
    .bind(task_id)
    .bind(current_run_id)
    .bind(teams)
    .fetch_optional(conn)
    .await?;
    let failure_reason = previous_failure_raw
        .as_deref()
        .and_then(parse_failure_reason);
    Ok(Some(TaskFeedbackContext {
        previous_feedback,
        reviewer_rejected,
        feedback_signature,
        failure_reason,
        same_signature_streak,
        needs_attention_reason,
    }))
}
