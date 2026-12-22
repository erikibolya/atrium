//! Server-side construction of worker command envelopes and payloads.
//!
//! `run_task` prompts and reviewer templates are rendered server-side through the pure
//! `atrium_core::prompt` renderer (ADR-009) from task/project/feedback inputs. Project settings and
//! repository URLs are redacted and bounded before they reach a worker. `merge_run` payloads carry
//! only the project repository context, task branch, default branch target (never `main`/`master`)
//! and expected base/head commits.

use atrium_contracts::common::Metadata;
use atrium_contracts::domain::{
    FailureReason as WireFailureReason, MergePolicy as WireMergePolicy, TaskKind as WireTaskKind,
};
use atrium_contracts::ids::{CommandId, LeaseId, ProjectId, RunId, Sha256Hash, TaskId};
use atrium_contracts::orchestrator::ORCHESTRATOR_ROLE_KEY;
use atrium_contracts::projects::{OutputLanguage, output_language_from_settings_value};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    CommandEnvelope, CommandPayload, KnowledgeCitation, MAX_AGENT_TIMEOUT_MS, MergeRunPayload,
    ProjectRepoContext, PromptCitationScope, PromptPayload, ReviewerTemplate, RunTaskAttachment,
    RunTaskFeedback, RunTaskPayload, RunTaskProject, RunTaskTask, WORKER_PROTOCOL_VERSION,
    WorktreeSpec, is_protected_branch,
};
use atrium_core::prompt::{
    AgentPromptInput, EvidenceItem, EvidenceKind, PromptCaps, RenderedPrompt, ReviewerPromptInput,
    render_agent_prompt, render_reviewer_prompt,
};
use atrium_core::redaction::RedactionConfig;
use serde_json::{Value, json};
use sqlx::{Row, types::Json};
use std::fmt::Write as _;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::timestamp_from_datetime;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::knowledge::ActiveKnowledgeProvider;
use crate::queue::{ClaimedCommand, CommandKind as QueueCommandKind, QueueService};
use crate::worker_api::http::internal_error;

/// Maximum serialized redacted project settings embedded in a command payload.
const MAX_EMBEDDED_SETTINGS_BYTES: usize = 32 * 1024;

struct ProjectContext {
    name: String,
    default_branch: String,
    repository_url: Option<String>,
    verify_command: Option<String>,
    review_policy: WireMergePolicy,
    settings: Metadata,
    agent_timeout_ms: Option<u64>,
    output_language: Option<atrium_core::prompt::OutputLanguage>,
}

fn project_agent_timeout_ms(settings: &Value) -> Option<u64> {
    settings
        .get("agent_timeout_ms")
        .and_then(Value::as_u64)
        .filter(|timeout| (1..=MAX_AGENT_TIMEOUT_MS).contains(timeout))
}

fn parse_review_policy(raw: &str) -> ApiResult<WireMergePolicy> {
    match raw {
        "human_approval" => Ok(WireMergePolicy::HumanApproval),
        "full_autonomy" => Ok(WireMergePolicy::FullAutonomy),
        _ => Err(internal_error(
            "stored project review policy is malformed",
            &"review_policy",
        )),
    }
}

fn redact_optional_url(value: Option<String>) -> Option<String> {
    let redactor = RedactionConfig::default();
    value
        .map(|url| redactor.redact_text(url.trim()))
        .filter(|url| !url.is_empty())
}

fn bounded_settings(value: &Value) -> Metadata {
    let redacted = RedactionConfig::default().redact_json_value(value);
    if let Value::Object(map) = redacted {
        let serialized = serde_json::to_vec(&Value::Object(map.clone())).unwrap_or_default();
        if serialized.len() <= MAX_EMBEDDED_SETTINGS_BYTES {
            return map;
        }
        let mut truncated = Metadata::new();
        truncated.insert("truncated".to_owned(), Value::Bool(true));
        truncated.insert("bytes".to_owned(), Value::from(serialized.len() as u64));
        return truncated;
    }
    Metadata::new()
}

async fn load_project_context(state: &AppState, project_id: Uuid) -> ApiResult<ProjectContext> {
    let row = sqlx::query(
        "SELECT name, default_branch, repository_url, verify_command, review_policy, settings \
         FROM projects WHERE id = $1",
    )
    .bind(project_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| internal_error("worker project lookup failed", &error))?
    .ok_or_else(|| internal_error("worker command project is missing", &"project"))?;
    let name: String = row
        .try_get("name")
        .map_err(|_| ApiError::internal_error())?;
    let default_branch: String = row
        .try_get("default_branch")
        .map_err(|_| ApiError::internal_error())?;
    let repository_url: Option<String> = row
        .try_get("repository_url")
        .map_err(|_| ApiError::internal_error())?;
    let verify_command: Option<String> = row
        .try_get("verify_command")
        .map_err(|_| ApiError::internal_error())?;
    let review_policy_raw: String = row
        .try_get("review_policy")
        .map_err(|_| ApiError::internal_error())?;
    let settings: Json<Value> = row
        .try_get("settings")
        .map_err(|_| ApiError::internal_error())?;
    let agent_timeout_ms = project_agent_timeout_ms(&settings.0);
    let output_language =
        output_language_from_settings_value(&settings.0).map(OutputLanguage::to_prompt_language);
    Ok(ProjectContext {
        name,
        default_branch,
        repository_url: redact_optional_url(repository_url),
        verify_command: verify_command
            .map(|command| command.trim().to_owned())
            .filter(|command| !command.is_empty()),
        review_policy: parse_review_policy(&review_policy_raw)?,
        settings: bounded_settings(&settings.0),
        agent_timeout_ms,
        output_language,
    })
}

fn prompt_citations_json(rendered: &RenderedPrompt) -> Value {
    Value::Array(
        rendered
            .citations
            .iter()
            .map(|citation| {
                json!({
                    "marker": citation.marker,
                    "document_id": citation.document_id,
                    "scope": citation.scope.as_str(),
                    "title": citation.title,
                })
            })
            .collect(),
    )
}

async fn persist_run_prompt_evidence(
    state: &AppState,
    run_id: Uuid,
    rendered_agent: &RenderedPrompt,
    reviewer: Option<&RenderedPrompt>,
) -> ApiResult<()> {
    let agent_excerpt = crate::runs::evidence::redact_bounded(&rendered_agent.text, 4_000);
    let citations = prompt_citations_json(rendered_agent);
    if let Some(reviewer) = reviewer {
        persist_reviewer_prompt_evidence(state, run_id, reviewer).await?;
    }
    sqlx::query(
        "UPDATE runs SET agent_prompt_sha256 = $2, agent_prompt_excerpt = $3, \
         agent_prompt_citations = $4, updated_at = updated_at WHERE id = $1",
    )
    .bind(run_id)
    .bind(rendered_agent.sha256_prefixed())
    .bind(agent_excerpt)
    .bind(Json(citations))
    .execute(state.pool())
    .await
    .map_err(|error| internal_error("run prompt evidence update failed", &error))?;
    Ok(())
}

async fn persist_reviewer_prompt_evidence(
    state: &AppState,
    run_id: Uuid,
    rendered_reviewer: &RenderedPrompt,
) -> ApiResult<()> {
    let reviewer_excerpt = crate::runs::evidence::redact_bounded(&rendered_reviewer.text, 4_000);
    let citations = prompt_citations_json(rendered_reviewer);
    sqlx::query(
        "UPDATE runs SET reviewer_prompt_sha256 = $2, reviewer_prompt_excerpt = $3, \
         reviewer_prompt_citations = $4 WHERE id = $1",
    )
    .bind(run_id)
    .bind(rendered_reviewer.sha256_prefixed())
    .bind(reviewer_excerpt)
    .bind(Json(citations))
    .execute(state.pool())
    .await
    .map_err(|error| internal_error("reviewer prompt evidence update failed", &error))?;
    Ok(())
}

fn rendered_prompt_payload(rendered: &RenderedPrompt) -> ApiResult<PromptPayload> {
    let sha256 = Sha256Hash::parse(&rendered.sha256_prefixed())
        .map_err(|_| internal_error("rendered prompt hash is invalid", &"sha256"))?;
    let bytes = u64::try_from(rendered.bytes)
        .map_err(|_| internal_error("rendered prompt size overflowed", &"bytes"))?;
    Ok(PromptPayload {
        text: rendered.text.clone(),
        sha256,
        bytes,
    })
}

fn wire_task_kind(kind: atrium_core::TaskKind) -> WireTaskKind {
    WireTaskKind::from(kind)
}

fn safe_attachment_segment(filename: &str) -> String {
    let base = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(filename)
        .trim()
        .trim_matches('.');
    let cleaned: String = base
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('.').trim_matches('_');
    if cleaned.is_empty() {
        "attachment".to_owned()
    } else if cleaned.chars().count() > 80 {
        cleaned.chars().take(80).collect()
    } else {
        cleaned.to_owned()
    }
}

async fn load_task_attachments(
    state: &AppState,
    project_id: Uuid,
    task_id: Uuid,
) -> ApiResult<Vec<RunTaskAttachment>> {
    let rows = sqlx::query(
        "SELECT id, filename, mime, size_bytes, sha256 FROM artifacts \
         WHERE project_id = $1 AND task_id = $2 AND kind = 'intake_attachment' \
           AND deleted_at IS NULL AND purged_at IS NULL \
         ORDER BY created_at ASC, id ASC LIMIT 20",
    )
    .bind(project_id)
    .bind(task_id)
    .fetch_all(state.pool())
    .await
    .map_err(|error| internal_error("worker attachment lookup failed", &error))?;
    let mut attachments = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let filename: String = row
            .try_get("filename")
            .map_err(|_| ApiError::internal_error())?;
        let mime: String = row
            .try_get("mime")
            .map_err(|_| ApiError::internal_error())?;
        let size_raw: i64 = row
            .try_get("size_bytes")
            .map_err(|_| ApiError::internal_error())?;
        let size_bytes = u64::try_from(size_raw).map_err(|_| ApiError::internal_error())?;
        let sha256_raw: String = row
            .try_get("sha256")
            .map_err(|_| ApiError::internal_error())?;
        let sha256 = Sha256Hash::parse(&sha256_raw).map_err(|_| ApiError::internal_error())?;
        let relative_path = format!(
            ".atrium/intake/{task_id}/{}-{}",
            index + 1,
            safe_attachment_segment(&filename)
        );
        attachments.push(RunTaskAttachment {
            artifact_id: atrium_contracts::ids::ArtifactId::from_uuid(id),
            filename,
            mime,
            size_bytes,
            sha256,
            relative_path,
        });
    }
    Ok(attachments)
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedRole {
    pub key: String,
    model: Option<String>,
}

/// Resolves an active role for a task team, preferring the team's role with the same key and
/// falling back to a project-wide role (or the default team's canonical role).
pub(crate) async fn resolve_role_for_task(
    state: &AppState,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: Option<&str>,
) -> ApiResult<Option<ResolvedRole>> {
    let Some(role_key) = role_key.map(str::trim).filter(|key| !key.is_empty()) else {
        return Ok(None);
    };
    let row = sqlx::query(
        "SELECT r.key, NULLIF(btrim(r.model), '') AS model FROM roles r \
         LEFT JOIN teams t ON t.id = r.team_id \
         WHERE r.project_id = $1 AND r.key = $2 AND r.status = 'active' \
           AND (r.team_id = $3 OR r.team_id IS NULL OR t.is_default) \
         ORDER BY (r.team_id = $3) DESC NULLS LAST, (r.team_id IS NULL) DESC, \
                  COALESCE(t.is_default, false) DESC, r.id ASC LIMIT 1",
    )
    .bind(project_id)
    .bind(role_key)
    .bind(team_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| internal_error("worker role lookup failed", &error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(ResolvedRole {
        key: row.try_get("key").map_err(|_| ApiError::internal_error())?,
        model: row
            .try_get("model")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

async fn orchestrator_evidence(
    state: &AppState,
    project_id: Uuid,
    team_id: Option<Uuid>,
    task_id: Uuid,
) -> ApiResult<Vec<EvidenceItem>> {
    let roles = sqlx::query(
        "SELECT r.key, r.name, r.description FROM roles r \
         LEFT JOIN teams t ON t.id = r.team_id \
         WHERE r.project_id = $1 AND r.status = 'active' \
           AND ($2::uuid IS NULL OR r.team_id = $2 OR r.team_id IS NULL OR t.is_default) \
         ORDER BY r.key ASC, r.id ASC",
    )
    .bind(project_id)
    .bind(team_id)
    .fetch_all(state.pool())
    .await
    .map_err(|error| internal_error("worker role lookup failed", &error))?;
    let mut role_lines = String::new();
    for row in &roles {
        let key: String = row.try_get("key").map_err(|_| ApiError::internal_error())?;
        if key == ORCHESTRATOR_ROLE_KEY || key == "reviewer" {
            continue;
        }
        let name: String = row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?;
        let description: String = row
            .try_get::<Option<String>, _>("description")
            .ok()
            .flatten()
            .unwrap_or_default();
        let _ = writeln!(role_lines, "- {} ({}): {}", key, name, description.trim());
    }
    if role_lines.is_empty() {
        role_lines.push_str("- programmer (Programmer): Implements tasks in a task worktree.\n");
    }
    let tasks = sqlx::query(
        "SELECT title FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND id <> $2 \
         ORDER BY created_at DESC LIMIT 30",
    )
    .bind(project_id)
    .bind(task_id)
    .fetch_all(state.pool())
    .await
    .map_err(|error| internal_error("worker task title lookup failed", &error))?;
    let mut existing = String::new();
    for row in &tasks {
        let title: String = row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?;
        let _ = writeln!(existing, "- {title}");
    }
    if existing.is_empty() {
        existing.push_str("- No other tasks exist in this project.\n");
    }
    Ok(vec![
        EvidenceItem {
            id: "orchestrator-roles".to_owned(),
            kind: EvidenceKind::Note,
            title: "Available roles".to_owned(),
            content: role_lines,
            path: None,
        },
        EvidenceItem {
            id: "orchestrator-existing-tasks".to_owned(),
            kind: EvidenceKind::Note,
            title: "Existing project tasks (avoid duplicates)".to_owned(),
            content: existing,
            path: None,
        },
    ])
}

fn reviewer_template(rendered: &RenderedPrompt) -> ApiResult<ReviewerTemplate> {
    let citations = rendered
        .citations
        .iter()
        .map(|citation| KnowledgeCitation {
            marker: citation.marker.clone(),
            document_id: citation.document_id.clone(),
            scope: match citation.scope {
                atrium_core::prompt::KnowledgeScope::Role => PromptCitationScope::Role,
                atrium_core::prompt::KnowledgeScope::Project => PromptCitationScope::Project,
            },
            title: citation.title.clone(),
        })
        .collect();
    Ok(ReviewerTemplate {
        prompt: rendered_prompt_payload(rendered)?,
        citations,
        truncated: rendered.truncated,
    })
}

#[allow(clippy::too_many_lines)]
async fn build_run_task_payload(
    state: &AppState,
    service: &QueueService,
    claimed: &ClaimedCommand,
    project: ProjectContext,
    run: &crate::queue::RunRecord,
    now: OffsetDateTime,
) -> ApiResult<RunTaskPayload> {
    let command = &claimed.command;
    let limits = state.config().run_task_limits(project.agent_timeout_ms);
    let task = service
        .get_task(command.task_id)
        .await
        .map_err(|error| internal_error("worker task lookup failed", &error))?
        .ok_or_else(|| internal_error("worker command task is missing", &"task"))?;
    let feedback = crate::runs::load_task_feedback_for_run(state.pool(), task.id, Some(run.id))
        .await
        .map_err(|error| internal_error("worker feedback lookup failed", &error))?;
    let previous_failure = feedback
        .as_ref()
        .and_then(|feedback| feedback.failure_reason)
        .map(WireFailureReason::from);
    let task_branch = task
        .branch_name
        .clone()
        .filter(|branch| !branch.trim().is_empty())
        .unwrap_or_else(|| format!("atrium/task-{}", task.id));
    let acceptance_criteria = task.acceptance_criteria.clone().unwrap_or_default();
    let previous_feedback = feedback
        .as_ref()
        .and_then(|feedback| feedback.previous_feedback.clone());
    let reviewer_head_commit = run.head_commit.clone();
    let reviewer_base_commit = run.base_commit.clone();
    let caps = PromptCaps::default();
    let visual_context =
        crate::visual_proof::load_prompt_visual_context(state, task.id, &caps).await?;
    let attachments = load_task_attachments(state, task.project_id, task.id).await?;
    let evidence = if task.role_key.as_deref() == Some(ORCHESTRATOR_ROLE_KEY) {
        orchestrator_evidence(state, task.project_id, task.team_id, task.id).await?
    } else {
        Vec::new()
    };
    let knowledge_provider = ActiveKnowledgeProvider::new(state.pool().clone());
    let agent_knowledge = knowledge_provider
        .load_prompt_entries_for_team(task.project_id, task.role_key.as_deref(), task.team_id)
        .await
        .map_err(|error| internal_error("worker knowledge lookup failed", &error))?;
    let agent_model = if let Some(id) = run.agent_id {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT NULLIF(btrim(model), '') FROM agent_instances \
             WHERE project_id = $1 AND id = $2 AND status = 'active'",
        )
        .bind(task.project_id)
        .bind(id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| internal_error("worker model lookup failed", &error))?
        .flatten()
    } else {
        None
    };
    let model = match agent_model {
        Some(model) => Some(model),
        None => resolve_role_for_task(
            state,
            task.project_id,
            task.team_id,
            task.role_key.as_deref(),
        )
        .await?
        .and_then(|role| role.model),
    };
    let reviewer_role =
        resolve_role_for_task(state, task.project_id, task.team_id, Some("reviewer")).await?;
    let reviewer_role_key = reviewer_role
        .as_ref()
        .map_or_else(|| "reviewer".to_owned(), |role| role.key.clone());
    let reviewer_knowledge = knowledge_provider
        .load_prompt_entries_for_team(task.project_id, Some(&reviewer_role_key), task.team_id)
        .await
        .map_err(|error| internal_error("worker knowledge lookup failed", &error))?;

    let agent_input = AgentPromptInput {
        project_name: project.name.clone(),
        role_key: task.role_key.clone(),
        default_branch: project.default_branch.clone(),
        verify_command: project.verify_command.clone(),
        task_title: task.title.clone(),
        task_description: task.description.clone(),
        acceptance_criteria: acceptance_criteria.clone(),
        task_kind: task.kind,
        priority: Some(task.priority),
        attempt: run.attempt_number.max(1),
        retry_guidance: task.retry_guidance.clone(),
        previous_feedback: previous_feedback.clone(),
        failure_reason: previous_failure.map(Into::into),
        knowledge: agent_knowledge,
        evidence,
        visual_context: visual_context.clone(),
        output_language: project.output_language,
    };
    let rendered_agent = render_agent_prompt(&agent_input, &caps);
    if let Err(error) = persist_run_prompt_evidence(state, run.id, &rendered_agent, None).await {
        tracing::warn!(
            error = %crate::audit::redact_log_message(&error.to_string()),
            run_id = %run.id,
            "failed to persist agent prompt evidence"
        );
    }

    let reviewer_input = ReviewerPromptInput {
        project_name: project.name.clone(),
        reviewer_role_key: Some(reviewer_role_key),
        default_branch: project.default_branch.clone(),
        task_title: task.title.clone(),
        task_description: task.description.clone(),
        acceptance_criteria,
        task_kind: task.kind,
        attempt: run.attempt_number.max(1),
        branch_name: Some(task_branch.clone()),
        head_commit: reviewer_head_commit,
        base_commit: reviewer_base_commit,
        run_summary: None,
        knowledge: reviewer_knowledge,
        evidence: Vec::new(),
        visual_context,
        output_language: project.output_language,
    };
    let rendered_reviewer = render_reviewer_prompt(&reviewer_input, &caps);
    if let Err(error) = persist_reviewer_prompt_evidence(state, run.id, &rendered_reviewer).await {
        tracing::warn!(
            error = %crate::audit::redact_log_message(&error.to_string()),
            run_id = %run.id,
            "failed to persist reviewer prompt evidence"
        );
    }

    let worktree = WorktreeSpec {
        worktree_key: format!(
            "{}/task-{}/run-{}",
            command.project_id, command.task_id, run.id
        ),
        branch: task_branch,
        base_ref: project.default_branch.clone(),
    };
    let feedback_signature = feedback
        .as_ref()
        .and_then(|feedback| feedback.feedback_signature.clone())
        .or_else(|| task.last_feedback_signature.clone());
    let same_signature_streak = feedback
        .as_ref()
        .map_or(task.same_signature_streak, |feedback| {
            feedback.same_signature_streak
        });
    let needs_attention_reason = feedback
        .as_ref()
        .and_then(|feedback| feedback.needs_attention_reason.clone())
        .or_else(|| task.needs_attention_reason.clone());
    let payload = RunTaskPayload {
        model,
        reviewer_model: reviewer_role.and_then(|role| role.model),
        task: RunTaskTask {
            title: task.title.clone(),
            description: task.description.clone(),
            kind: wire_task_kind(task.kind),
            priority: task.priority,
            role_key: task.role_key.clone(),
            acceptance_criteria: task.acceptance_criteria.clone(),
            retry_guidance: task.retry_guidance.clone(),
            run_attempt: run.attempt_number.max(1),
            attempts_used: task.attempts_used,
            max_attempts: task.max_attempts,
        },
        project: RunTaskProject {
            name: project.name,
            default_branch: project.default_branch,
            repository_url: project.repository_url,
            verify_command: project.verify_command,
            review_policy: project.review_policy,
            settings: project.settings,
        },
        worktree,
        agent_prompt: rendered_prompt_payload(&rendered_agent)?,
        reviewer_template: reviewer_template(&rendered_reviewer)?,
        feedback: RunTaskFeedback {
            previous_feedback,
            failure_reason: previous_failure,
            feedback_signature,
            same_signature_streak,
            needs_attention_reason,
        },
        limits,
        attachments,
    };
    // Keep the timestamp parameter in the signature for future server-side timing fields.
    let _ = now;
    Ok(payload)
}

fn build_merge_run_payload(
    service_task: Option<crate::queue::TaskRecord>,
    project: ProjectContext,
    run: &crate::queue::RunRecord,
    now: OffsetDateTime,
) -> ApiResult<MergeRunPayload> {
    let _ = (service_task.as_ref(), now);
    let task_branch = run
        .branch_name
        .clone()
        .or_else(|| service_task.and_then(|task| task.branch_name))
        .filter(|branch| !branch.trim().is_empty())
        .unwrap_or_else(|| format!("atrium/task-{}", run.task_id));
    if is_protected_branch(&project.default_branch) {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Merge target branch is protected and cannot be merged automatically.",
        ));
    }
    if task_branch == project.default_branch {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Task branch must differ from the project default branch.",
        ));
    }
    Ok(MergeRunPayload {
        project: ProjectRepoContext {
            project_name: project.name,
            default_branch: project.default_branch.clone(),
            repository_url: project.repository_url,
        },
        task_branch,
        target_branch: project.default_branch,
        expected_base_commit: run.base_commit.clone(),
        expected_head_commit: run.head_commit.clone(),
        run_attempt: run.attempt_number,
    })
}

/// Builds the wire command envelope for a claimed queue command and validates it.
///
/// # Errors
///
/// Returns a typed API error when referenced project/task/run rows are missing or the generated
/// envelope fails contract validation.
pub(crate) async fn build_command_envelope(
    state: &AppState,
    service: &QueueService,
    claimed: &ClaimedCommand,
    now: OffsetDateTime,
) -> ApiResult<CommandEnvelope> {
    let command = &claimed.command;
    let project = load_project_context(state, command.project_id).await?;
    let run = if let Some(run) = &claimed.run {
        run.clone()
    } else {
        let run_id = command
            .run_id
            .ok_or_else(|| internal_error("worker command is missing a run", &"run_id"))?;
        service
            .get_run(run_id)
            .await
            .map_err(|error| internal_error("worker run lookup failed", &error))?
            .ok_or_else(|| internal_error("worker command run is missing", &"run"))?
    };
    let (kind, payload) = match command.kind {
        QueueCommandKind::RunTask => {
            let payload =
                build_run_task_payload(state, service, claimed, project, &run, now).await?;
            (
                atrium_contracts::worker::CommandKind::RunTask,
                CommandPayload::RunTask(payload),
            )
        }
        QueueCommandKind::MergeRun => {
            let task = service
                .get_task(command.task_id)
                .await
                .map_err(|error| internal_error("worker merge task lookup failed", &error))?;
            let payload = build_merge_run_payload(task, project, &run, now)?;
            (
                atrium_contracts::worker::CommandKind::MergeRun,
                CommandPayload::MergeRun(payload),
            )
        }
    };
    let issued_at = timestamp_from_datetime(command.claimed_at.unwrap_or(now))?;
    let expires_at = timestamp_from_datetime(claimed.lease_expires_at)?;
    let envelope = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::from_uuid(command.id),
        idempotency_key: command.idempotency_key.clone(),
        attempt: claimed.attempt.max(1),
        kind,
        lease_id: LeaseId::from_uuid(claimed.lease_id),
        lease_token: claimed.lease_token.clone(),
        project_id: ProjectId::from_uuid(command.project_id),
        task_id: Some(TaskId::from_uuid(command.task_id)),
        run_id: command.run_id.or(Some(run.id)).map(RunId::from_uuid),
        issued_at,
        expires_at,
        payload,
    };
    if let Err(issues) = envelope.validate() {
        return Err(internal_error(
            "generated worker command envelope failed validation",
            &json!({ "issue_count": issues.len() }),
        ));
    }
    Ok(envelope)
}

/// Builds the wire command envelope for a claimed `design.render` command (P4-06 seam).
///
/// # Errors
///
/// Returns a typed API error when timestamps cannot be encoded or the envelope fails validation.
pub(crate) fn build_design_render_envelope(
    claimed: &crate::design::worker::ClaimedDesignRender,
) -> ApiResult<CommandEnvelope> {
    use atrium_contracts::worker::CommandKind as WireCommandKind;
    let envelope = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: atrium_contracts::ids::CommandId::from_uuid(claimed.command_id),
        idempotency_key: claimed.idempotency_key.clone(),
        attempt: claimed.attempt.max(1),
        kind: WireCommandKind::DesignRender,
        lease_id: atrium_contracts::ids::LeaseId::from_uuid(claimed.lease_id),
        lease_token: claimed.lease_token.clone(),
        project_id: ProjectId::from_uuid(claimed.project_id),
        task_id: Some(TaskId::from_uuid(claimed.task_id)),
        run_id: None,
        issued_at: timestamp_from_datetime(claimed.issued_at)?,
        expires_at: timestamp_from_datetime(claimed.lease_expires_at)?,
        payload: CommandPayload::DesignRender(claimed.payload.clone()),
    };
    if let Err(issues) = envelope.validate() {
        return Err(internal_error(
            "generated design.render command envelope failed validation",
            &json!({ "issue_count": issues.len() }),
        ));
    }
    Ok(envelope)
}

/// Builds the shared `worker.registered`/`worker.status_changed`/`worker.stale_build` payload.
#[must_use]
pub(crate) fn worker_event_payload(
    worker_id: Uuid,
    name: &str,
    version: &str,
    build_commit: &str,
    status: &str,
    stale_build: Option<bool>,
) -> Value {
    let mut payload = json!({
        "worker_id": worker_id,
        "name": name,
        "version": version,
        "build_commit": build_commit,
        "status": status,
    });
    if let Some(stale_build) = stale_build
        && let Some(object) = payload.as_object_mut()
    {
        object.insert("stale_build".to_owned(), Value::Bool(stale_build));
    }
    payload
}

/// Returns true when `build_commit` is stale relative to the configured expected commit.
///
/// A missing/empty/`unknown` build commit is treated as stale whenever an expected commit is
/// configured. Short/full commit comparisons accept case-insensitive 7+ hex prefix matches.
#[must_use]
pub(crate) fn build_is_stale(build_commit: &str, expected_commit: Option<&str>) -> bool {
    let Some(expected) = expected_commit
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return false;
    };
    let actual = build_commit.trim();
    if actual.is_empty() || actual.eq_ignore_ascii_case("unknown") {
        return true;
    }
    let actual = actual.to_ascii_lowercase();
    let expected = expected.to_ascii_lowercase();
    if actual == expected {
        return false;
    }
    if actual.len() >= 7 && expected.starts_with(&actual) {
        return false;
    }
    if expected.len() >= 7 && actual.starts_with(&expected) {
        return false;
    }
    true
}
