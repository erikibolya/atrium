//! Next-attempt prompt context assembled through the shared P2-05 prompt renderer.
//!
//! Worker `run_task` payloads are rendered at claim time by the P2-06 worker API using the same
//! persisted feedback inputs (`runs::load_task_feedback_for_run`, task retry guidance and the
//! previous run failure reason). This helper exposes that read path to orchestrator hooks and
//! tests so the next attempt's prompt can be verified without executing a worker.

use atrium_contracts::projects::{OutputLanguage, output_language_from_settings_value};
use atrium_core::FailureReason;
use atrium_core::prompt::{AgentPromptInput, PromptCaps, RenderedPrompt, render_agent_prompt};
use atrium_core::redaction::{RedactionConfig, bound_text};
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::queue::{QueueError, parse_task_kind};
use crate::runs::load_task_feedback_for_run;

/// Persisted feedback and rendered prompt context for a task's next attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextPromptContext {
    /// Task id.
    pub task_id: Uuid,
    /// Human retry guidance carried into the next prompt (redacted/bounded).
    pub retry_guidance: Option<String>,
    /// Latest review/verify feedback and findings (redacted/bounded).
    pub previous_feedback: Option<String>,
    /// Typed failure reason of the previous failed run, when present.
    pub failure_reason: Option<FailureReason>,
    /// Latest canonical feedback signature.
    pub feedback_signature: Option<String>,
    /// Consecutive repeats of the current signature.
    pub same_signature_streak: u32,
    /// Human-attention reason when the task is blocked.
    pub needs_attention_reason: Option<String>,
    /// Deterministically rendered, redacted and byte-capped agent prompt.
    pub rendered_prompt: RenderedPrompt,
}

fn redact_guidance(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let redacted = RedactionConfig::default()
        .with_max_chars(16_000)
        .redact_text(trimmed);
    let redacted = redacted.trim();
    if redacted.is_empty() {
        return None;
    }
    let bounded = bound_text(redacted, 16_000);
    (!bounded.is_empty()).then_some(bounded)
}

/// Loads the next-attempt feedback context and renders the agent prompt for a task.
///
/// Returns `Ok(None)` when the task does not exist. `current_run_id` excludes the run currently
/// being built from the previous-failure lookup, matching the worker payload builder.
///
/// # Errors
///
/// Returns database errors or [`QueueError::CorruptRow`] for malformed persisted task rows.
#[allow(clippy::too_many_lines)]
pub async fn load_next_prompt_context(
    pool: &PgPool,
    task_id: Uuid,
    current_run_id: Option<Uuid>,
) -> Result<Option<NextPromptContext>, QueueError> {
    let row = sqlx::query(
        "SELECT t.title, t.description, t.kind, t.priority, t.role_key, \
                t.acceptance_criteria, t.retry_guidance, \
                p.name AS project_name, p.default_branch, p.verify_command, \
                p.settings AS project_settings, \
                (COALESCE((SELECT MAX(attempt_number) FROM runs WHERE task_id = t.id), 0) + 1) \
                    ::bigint AS next_attempt \
         FROM tasks t JOIN projects p ON p.id = t.project_id \
         WHERE t.id = $1 AND t.deleted_at IS NULL AND p.deleted_at IS NULL",
    )
    .bind(task_id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let title: String = row.try_get("title")?;
    let description: String = row.try_get("description")?;
    let kind_raw: String = row.try_get("kind")?;
    let task_kind = parse_task_kind(&kind_raw).ok_or(QueueError::CorruptRow("task kind"))?;
    let priority: i32 = row.try_get("priority")?;
    let role_key: Option<String> = row.try_get("role_key")?;
    let acceptance_criteria: Option<String> = row.try_get("acceptance_criteria")?;
    let retry_guidance_raw: Option<String> = row.try_get("retry_guidance")?;
    let project_name: String = row.try_get("project_name")?;
    let default_branch: String = row.try_get("default_branch")?;
    let verify_command: Option<String> = row.try_get("verify_command")?;
    let project_settings: Json<serde_json::Value> = row.try_get("project_settings")?;
    let output_language = output_language_from_settings_value(&project_settings.0)
        .map(OutputLanguage::to_prompt_language);
    let next_attempt_raw: i64 = row.try_get("next_attempt")?;
    let next_attempt = u32::try_from(next_attempt_raw.max(1)).unwrap_or(1);

    let Some(feedback) = load_task_feedback_for_run(pool, task_id, current_run_id).await? else {
        return Ok(None);
    };
    let retry_guidance = retry_guidance_raw.as_deref().and_then(redact_guidance);

    let input = AgentPromptInput {
        project_name,
        role_key,
        role_instructions: None,
        agent_instructions: None,
        default_branch,
        verify_command: verify_command.filter(|value| !value.trim().is_empty()),
        task_title: title,
        task_description: description,
        acceptance_criteria: acceptance_criteria.unwrap_or_default(),
        task_kind,
        priority: Some(priority),
        attempt: next_attempt,
        retry_guidance: retry_guidance.clone(),
        previous_feedback: feedback.previous_feedback.clone(),
        failure_reason: feedback.failure_reason,
        knowledge: Vec::new(),
        evidence: Vec::new(),
        visual_context: Vec::new(),
        output_language,
    };
    let caps = crate::runs::feedback::retry_caps(
        PromptCaps::default(),
        feedback.previous_feedback.as_deref(),
    );
    let rendered_prompt = render_agent_prompt(&input, &caps);
    Ok(Some(NextPromptContext {
        task_id,
        retry_guidance,
        previous_feedback: feedback.previous_feedback,
        failure_reason: feedback.failure_reason,
        feedback_signature: feedback.feedback_signature,
        same_signature_streak: feedback.same_signature_streak,
        needs_attention_reason: feedback.needs_attention_reason,
        rendered_prompt,
    }))
}
