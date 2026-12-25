//! Task queue feedback access shared with worker payload construction.
//!
//! The worker `run_task` payload is rendered when a worker claims a command; it reads the latest
//! review decision feedback/findings, the previous run failure reason and the task's feedback
//! signature/streak/attention reason from persisted rows. Keeping this read model in one public
//! function gives P2-07/CLI/tests a stable seam and ensures completed review feedback is carried
//! into the next attempt's prompt and `RunTaskFeedback`.

use atrium_core::FailureReason;
use atrium_core::prompt::PromptCaps;
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::queue::{QueueError, parse_failure_reason};
use crate::runs::evidence::redact_bounded;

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
) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(advice) = diagnosis {
        parts.push(format!("Orchestrator diagnosis: {advice}"));
    }
    // Give actionable evidence priority over a potentially long general summary.
    if let Ok(findings) =
        serde_json::from_value::<Vec<atrium_contracts::domain::ReviewFinding>>(findings.clone())
    {
        for finding in findings {
            let file = finding.file.trim();
            let location = match (file.is_empty(), finding.line) {
                (false, Some(line)) => format!("{file}:{line}"),
                (false, None) => file.to_owned(),
                (true, Some(line)) => format!("line {line}"),
                (true, None) => "general".to_owned(),
            };
            parts.push(format!(
                "- [{}] {location}: {}",
                finding.severity.as_str(),
                finding.message.trim()
            ));
        }
    }
    if let Some(feedback) = feedback.map(str::trim).filter(|text| !text.is_empty()) {
        parts.push(feedback.to_owned());
    }
    if parts.is_empty() {
        None
    } else {
        Some(redact_bounded(&parts.join("\n"), 16_000))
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
    load_scoped_feedback(pool, task_id, current_run_id, None).await
}

/// Never replay an earlier, obsolete decision when the latest decision is
/// outside the worker's grant. Preserve the task's retry counters either way.
pub(crate) async fn load_scoped_feedback(
    pool: &PgPool,
    task_id: Uuid,
    current_run_id: Option<Uuid>,
    teams: Option<&[Uuid]>,
) -> Result<Option<TaskFeedbackContext>, QueueError> {
    let task_row = sqlx::query(
        "SELECT last_feedback_signature, same_signature_streak, needs_attention_reason \
         FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await?;
    let Some(task_row) = task_row else {
        return Ok(None);
    };
    let task_signature: Option<String> = task_row.try_get("last_feedback_signature")?;
    let streak_i32: i32 = task_row.try_get("same_signature_streak")?;
    let same_signature_streak = u32::try_from(streak_i32.max(0)).unwrap_or(0);
    let needs_attention_reason: Option<String> = task_row.try_get("needs_attention_reason")?;

    let decision_row = sqlx::query(
        "SELECT feedback, feedback_signature, findings, diagnosis, reviewer_rejected FROM (
            SELECT run_id,feedback,feedback_signature,findings,
                   policy_snapshot #>> '{review_diagnosis,guidance}' AS diagnosis,
                   (source='reviewer_agent' AND verdict='reject') AS reviewer_rejected
            FROM review_decisions
            WHERE task_id = $1 AND policy_snapshot->>'action' IS DISTINCT FROM 'human_unblock'
            ORDER BY created_at DESC, id DESC LIMIT 1
         ) d WHERE $2::uuid[] IS NULL OR EXISTS(
            SELECT 1 FROM runs r WHERE r.id=d.run_id AND r.task_id=$1
              AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $2)",
    )
    .bind(task_id)
    .bind(teams)
    .fetch_optional(pool)
    .await?;
    let mut previous_feedback = None;
    let mut reviewer_rejected = false;
    let mut decision_signature = None;
    if let Some(row) = decision_row {
        let feedback: Option<String> = row.try_get("feedback")?;
        let signature: Option<String> = row.try_get("feedback_signature")?;
        let findings: Json<Value> = row.try_get("findings")?;
        reviewer_rejected = row.try_get("reviewer_rejected")?;
        let advice: Option<String> = row.try_get("diagnosis")?;
        previous_feedback = format_previous_feedback(
            feedback.as_deref(),
            &findings.0,
            advice.as_deref().filter(|_| reviewer_rejected),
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
    .fetch_optional(pool)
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
