//! Shared task attention projection. Apply before board grouping or response limits.

use atrium_contracts::visual::NeedsAttentionReason as Reason;
use atrium_core::TaskStatus;
use atrium_core::redaction::RedactionConfig;
use sqlx::{Row, postgres::PgRow};

use crate::api::http::database_error;
use crate::error::{ApiError, ApiResult};
use crate::queue::TaskRecord;

// Each lateral lookup returns at most one row. Check historical team assignments
// after selecting the latest run/round: an inaccessible successor must never
// resurrect an old failure or an outdated proof.
pub(crate) fn joins(teams: &'static str) -> String {
    format!(
        "LEFT JOIN LATERAL (
            SELECT r.status AS attention_status, r.failure_class AS attention_class,
                   r.failure_reason AS attention_failure,
                   ({teams}::uuid[] IS NULL OR
                    array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ {teams}::uuid[])
                     AS attention_visible
            FROM runs r WHERE r.task_id=tasks.id ORDER BY r.attempt_number DESC LIMIT 1
         ) latest_run ON true
         LEFT JOIN LATERAL (
            SELECT v.kind='proof' AND NOT EXISTS (
                SELECT 1 FROM visual_confirmations c WHERE c.round_id=v.id
            ) AND ({teams}::uuid[] IS NULL OR EXISTS (
                SELECT 1 FROM runs r WHERE r.id=v.run_id AND r.task_id=v.task_id
                AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ {teams}::uuid[]
            )) AS proof_ready
            FROM visual_rounds v WHERE v.project_id=tasks.project_id AND v.task_id=tasks.id
            ORDER BY v.round_number DESC LIMIT 1
         ) latest_round ON true"
    )
}

pub(crate) const COLUMNS: &str =
    "attention_status, attention_class, attention_failure, attention_visible, proof_ready";

pub(crate) struct Attention {
    pub(crate) reasons: Vec<Reason>,
    pub(crate) detail: Option<String>,
}

impl Attention {
    pub(crate) fn board_reason(self) -> ApiResult<Option<String>> {
        if self.detail.is_some() {
            return Ok(self.detail);
        }
        self.reasons
            .first()
            .map(|reason| {
                let serde_json::Value::String(label) =
                    serde_json::to_value(reason).map_err(|_| ApiError::internal_error())?
                else {
                    return Err(ApiError::internal_error());
                };
                Ok(label)
            })
            .transpose()
    }
}

pub(crate) fn project(
    task: &TaskRecord,
    row: &PgRow,
    redaction: &RedactionConfig,
) -> ApiResult<Attention> {
    project_facts(
        &TaskFacts {
            status: task.status,
            needs_attention_reason: task.needs_attention_reason.as_deref(),
            last_feedback_signature: task.last_feedback_signature.as_deref(),
            same_signature_streak: task.same_signature_streak,
            attempts_used: task.attempts_used,
            max_attempts: task.max_attempts,
            infra_attempts: task.infra_attempts,
            max_infra_attempts: task.max_infra_attempts,
        },
        row,
        redaction,
    )
}

// Keep global Ops scans independent of large task descriptions, acceptance
// criteria, etc. Both paths use the same classification and board reason.
struct TaskFacts<'a> {
    status: TaskStatus,
    needs_attention_reason: Option<&'a str>,
    last_feedback_signature: Option<&'a str>,
    same_signature_streak: u32,
    attempts_used: u32,
    max_attempts: u32,
    infra_attempts: u32,
    max_infra_attempts: u32,
}

pub(crate) const TASK_FACT_COLUMNS: &str =
    "status, needs_attention_reason, last_feedback_signature, same_signature_streak,
     attempts_used, max_attempts, infra_attempts, max_infra_attempts";

pub(crate) fn needs_attention(row: &PgRow, redaction: &RedactionConfig) -> ApiResult<bool> {
    let count = |column| {
        let value: i32 = row.try_get(column).map_err(|e| database_error(&e))?;
        u32::try_from(value).map_err(|_| ApiError::internal_error())
    };
    let status =
        crate::queue::parse_task_status(row.try_get("status").map_err(|e| database_error(&e))?)
            .ok_or_else(ApiError::internal_error)?;
    let facts = TaskFacts {
        status,
        needs_attention_reason: row
            .try_get("needs_attention_reason")
            .map_err(|e| database_error(&e))?,
        last_feedback_signature: row
            .try_get("last_feedback_signature")
            .map_err(|e| database_error(&e))?,
        same_signature_streak: count("same_signature_streak")?,
        attempts_used: count("attempts_used")?,
        max_attempts: count("max_attempts")?,
        infra_attempts: count("infra_attempts")?,
        max_infra_attempts: count("max_infra_attempts")?,
    };
    let reason = project_facts(&facts, row, redaction)?.board_reason()?;
    Ok(atrium_core::board::task_needs_attention(
        status,
        reason.as_deref(),
    ))
}

fn project_facts(
    task: &TaskFacts<'_>,
    row: &PgRow,
    redaction: &RedactionConfig,
) -> ApiResult<Attention> {
    let mut reasons = Vec::new();
    if matches!(task.status, TaskStatus::Done | TaskStatus::Cancelled) {
        return Ok(Attention {
            reasons,
            detail: None,
        });
    }
    let detail = task
        .needs_attention_reason
        .filter(|value| !value.trim().is_empty())
        .map(|value| atrium_core::visual::sanitize_plain_text(value, 500, redaction));
    if task.status == TaskStatus::Blocked {
        reasons.push(Reason::Blocked);
    }
    if task.last_feedback_signature.is_some() && task.same_signature_streak >= 2 {
        reasons.push(Reason::RepeatedFailureSignature);
    }
    if matches!(
        task.status,
        TaskStatus::Backlog | TaskStatus::Ready | TaskStatus::Blocked
    ) && (task.attempts_used >= task.max_attempts
        || task.infra_attempts >= task.max_infra_attempts)
    {
        reasons.push(Reason::AttemptsExhausted);
    }
    let visible: Option<bool> = row
        .try_get("attention_visible")
        .map_err(|e| database_error(&e))?;
    if visible != Some(false) {
        let text = |name| {
            row.try_get::<Option<&str>, _>(name)
                .map_err(|e| database_error(&e))
        };
        if text("attention_class")? == Some("configuration") {
            reasons.push(Reason::ConfigurationFailure);
        }
        // Review without a run is a manual handoff. A merge in flight keeps
        // the task in Review but the run is running, not waiting for approval.
        if task.status == TaskStatus::Review
            && matches!(
                text("attention_status")?,
                None | Some("waiting_for_approval")
            )
        {
            reasons.push(Reason::AwaitingHumanReview);
        }
        if matches!(
            text("attention_failure")?,
            Some("sandbox_unavailable" | "renderer_environment_failed")
        ) {
            reasons.push(Reason::IntegrationRenderAttention);
        }
    }
    if row
        .try_get::<Option<bool>, _>("proof_ready")
        .map_err(|e| database_error(&e))?
        == Some(true)
    {
        reasons.push(Reason::ProofReady);
    }
    if detail
        .as_deref()
        .is_some_and(|s| s.contains("merge_conflict"))
    {
        reasons.push(Reason::MergeConflict);
    }
    reasons.sort_unstable();
    Ok(Attention { reasons, detail })
}
