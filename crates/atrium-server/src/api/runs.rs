//! Run read models, evidence, event history, cancellation and the gated review endpoint.
//!
//! Routes:
//! - `GET /api/v1/runs/{run_id}`
//! - `GET /api/v1/runs/{run_id}/evidence` (additive convenience over the detail evidence block)
//! - `GET /api/v1/runs/{run_id}/events`
//! - `POST /api/v1/runs/{run_id}/cancel`
//! - `POST /api/v1/runs/{run_id}/review`
//!
//! ## Review decision integration (P2-06)
//!
//! The review route authenticates, authorizes (`Capability::TaskReview`, PAT `task:review`,
//! read-only/archive checks), validates the request body and dispatches to the transactional
//! [`crate::review::submit_human_review`] service, which inserts the human decision, applies the
//! deterministic feedback gate or policy merge enqueue and returns the contract response. A run
//! that is not awaiting review or already completed returns `409 conflict`.

use atrium_contracts::common::{ActorKind, ActorRef, Metadata, TokenUsage};
use atrium_contracts::domain::{
    FailureClass as WireFailureClass, FailureReason as WireFailureReason,
    RunStatus as WireRunStatus,
};
use atrium_contracts::events::EventType;
use atrium_contracts::ids::{
    AccountId, AgentInstanceId, EventId, ProjectId, ReviewDecisionId, RunId, TaskId,
    TemporaryAgentId, WorkerId,
};
use atrium_contracts::reviews::{
    ReviewDecisionSource as WireReviewDecisionSource,
    ReviewDecisionVerdict as WireReviewDecisionVerdict, ReviewDecisionView, ReviewSubmitRequest,
    ReviewSummaryView,
};
use atrium_contracts::runs::{
    FailureSummaryView, RunCancelRequest, RunCancelResponse, RunDetailView, RunEventListQuery,
    RunEventPage, RunEventView, RunEvidenceView, RunPage, RunPromptCitationView,
    RunPromptEvidenceView, RunView, VerifyResultView,
};
use atrium_contracts::validation::Validate;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    MutationCredential, authorize_project, authorize_project_conn, load_run_authorized,
    lock_task_authorized, map_queue_error, require_actor,
};
use crate::api::http::{
    CursorPosition, check_expected_revision, database_error, datetime_from_micros, datetime_micros,
    decode_cursor, encode_cursor, invalid_query_value, json_ok, parse_if_match, parse_path_uuid,
    parse_query_pairs, parse_query_u32, parse_query_u64, parse_query_uuid, query_validation_failed,
    read_json_body, read_json_body_or_default, reject_unknown_query, single_query_value,
    timestamp_from_datetime, validate_body,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::rows::{EVENT_COLUMNS, map_event_row, map_run_row};
use crate::queue::{
    QueueService, ReviewDecisionRecord, ReviewDecisionSource, ReviewDecisionVerdict, RunRecord,
    lock_run_in_tx, parse_run_status,
};
use sqlx::Row;

const RUN_LIST_LIMIT_DEFAULT: u32 = 50;

/// Returns the runs/review router merged by [`crate::api::router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/projects/{project_id}/runs", get(list_project_runs))
        .route("/api/v1/runs/{run_id}", get(get_run))
        .route("/api/v1/runs/{run_id}/evidence", get(get_run_evidence))
        .route("/api/v1/runs/{run_id}/events", get(list_run_events))
        .route("/api/v1/runs/{run_id}/cancel", post(cancel_run))
        .route("/api/v1/runs/{run_id}/review", post(submit_review))
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn usage_view(
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    cost_usd: Option<f64>,
) -> Option<TokenUsage> {
    if tokens_in.is_none() && tokens_out.is_none() && cost_usd.is_none() {
        return None;
    }
    let input_tokens = u64::try_from(tokens_in.unwrap_or(0).max(0)).unwrap_or(0);
    let output_tokens = u64::try_from(tokens_out.unwrap_or(0).max(0)).unwrap_or(0);
    let cost_micros = cost_usd
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map_or(0, |value| (value * 1_000_000.0).round() as u64);
    Some(TokenUsage {
        input_tokens,
        output_tokens,
        cost_micros,
    })
}

/// Converts a persisted run row into the contract read model.
pub(crate) fn run_view(run: &RunRecord, project_id: Uuid) -> ApiResult<RunView> {
    Ok(RunView {
        id: RunId::from_uuid(run.id),
        task_id: TaskId::from_uuid(run.task_id),
        project_id: ProjectId::from_uuid(project_id),
        attempt_number: run.attempt_number,
        worker_id: run.worker_id.map(WorkerId::from_uuid),
        agent_id: run.agent_id.map(AgentInstanceId::from_uuid),
        temporary_agent_id: run.temporary_agent_id.map(TemporaryAgentId::from_uuid),
        status: WireRunStatus::from(run.status),
        failure_class: run.failure_class.map(WireFailureClass::from),
        failure_reason: run.failure_reason.map(WireFailureReason::from),
        branch_name: run.branch_name.clone(),
        base_branch: run.base_branch.clone(),
        base_commit: run.base_commit.clone(),
        head_commit: run.head_commit.clone(),
        merge_commit: run.merge_commit.clone(),
        verify_command: run.verify_command.clone(),
        verify_exit_code: run.verify_exit_code,
        verify_output: run.verify_output.clone(),
        usage: usage_view(run.tokens_in, run.tokens_out, run.cost_usd),
        escalation: crate::runs::run_escalation_view(run),
        agent_model: run.agent_model.clone(),
        agent_model_source: run.agent_model_source.clone(),
        agent_team_id: run.agent_team_id.map(|value| value.to_string()),
        reviewer_model: run.reviewer_model.clone(),
        reviewer_model_source: run.reviewer_model_source.clone(),
        reviewer_agent_id: run.reviewer_agent_id.map(|value| value.to_string()),
        reviewer_team_id: run.reviewer_team_id.map(|value| value.to_string()),
        started_at: run.started_at.map(timestamp_from_datetime).transpose()?,
        finished_at: run.finished_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(run.created_at)?,
        updated_at: timestamp_from_datetime(run.updated_at)?,
        revision: run.revision,
    })
}

fn review_source_view(source: ReviewDecisionSource) -> WireReviewDecisionSource {
    match source {
        ReviewDecisionSource::ReviewerAgent => WireReviewDecisionSource::ReviewerAgent,
        ReviewDecisionSource::Human => WireReviewDecisionSource::Human,
        ReviewDecisionSource::System => WireReviewDecisionSource::System,
    }
}

fn review_verdict_view(verdict: ReviewDecisionVerdict) -> WireReviewDecisionVerdict {
    match verdict {
        ReviewDecisionVerdict::Approve => WireReviewDecisionVerdict::Approve,
        ReviewDecisionVerdict::Reject => WireReviewDecisionVerdict::Reject,
        ReviewDecisionVerdict::RequestChanges => WireReviewDecisionVerdict::RequestChanges,
    }
}

fn review_decision_view(record: &ReviewDecisionRecord) -> ApiResult<ReviewDecisionView> {
    let findings = serde_json::from_value::<Vec<atrium_contracts::domain::ReviewFinding>>(
        record.findings.clone(),
    )
    .unwrap_or_default();
    let policy_snapshot = match &record.policy_snapshot {
        Value::Object(map) => map.clone(),
        _ => Metadata::new(),
    };
    Ok(ReviewDecisionView {
        id: ReviewDecisionId::from_uuid(record.id),
        run_id: RunId::from_uuid(record.run_id),
        task_id: TaskId::from_uuid(record.task_id),
        source: review_source_view(record.source),
        actor_account_id: record.actor_account_id.map(AccountId::from_uuid),
        verdict: review_verdict_view(record.verdict),
        feedback: record.feedback.clone(),
        feedback_signature: record.feedback_signature.clone(),
        findings,
        policy_snapshot,
        created_at: timestamp_from_datetime(record.created_at)?,
    })
}

fn event_actor(actor_type: &str, actor_id: &str) -> ActorRef {
    let kind = match actor_type {
        "user" => ActorKind::User,
        "agent" => ActorKind::Agent,
        "worker" => ActorKind::Worker,
        _ => ActorKind::System,
    };
    ActorRef::new(kind, actor_id)
}

fn run_event_view(
    record: &crate::queue::EventRecord,
    fallback_project_id: Uuid,
) -> ApiResult<RunEventView> {
    let event_type =
        EventType::parse(&record.event_type).map_err(|_| ApiError::internal_error())?;
    Ok(RunEventView {
        id: EventId::from_uuid(record.event_id),
        seq: record.seq,
        project_id: ProjectId::from_uuid(record.project_id.unwrap_or(fallback_project_id)),
        task_id: record.task_id.map(TaskId::from_uuid),
        run_id: record.run_id.map(RunId::from_uuid),
        worker_id: record.worker_id.map(WorkerId::from_uuid),
        event_type,
        version: record.schema_version,
        occurred_at: timestamp_from_datetime(record.occurred_at)?,
        actor: event_actor(&record.actor_type, &record.actor_id),
        payload: record.payload.clone(),
    })
}

fn find_task_result_value(value: &Value) -> Option<&Value> {
    if value.get("changed_files").is_some()
        || value.get("summary").is_some()
        || value.get("reviewer").is_some()
    {
        return Some(value);
    }
    for key in ["result", "run_task", "payload"] {
        if let Some(found) = value.get(key).and_then(find_task_result_value) {
            return Some(found);
        }
    }
    None
}

fn extract_run_summaries(result: &Value) -> (Option<String>, Option<String>) {
    let Some(inner) = find_task_result_value(result) else {
        return (None, None);
    };
    let summary = inner
        .get("summary")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(4_000).collect());
    let reviewer_summary = inner
        .get("reviewer")
        .and_then(|reviewer| reviewer.get("summary"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| text.chars().take(4_000).collect());
    (summary, reviewer_summary)
}

fn parse_prompt_citations(raw: Option<&str>) -> Vec<RunPromptCitationView> {
    raw.and_then(|text| serde_json::from_str::<Vec<RunPromptCitationView>>(text).ok())
        .unwrap_or_default()
}

async fn load_prompt_evidence(
    state: &AppState,
    run_id: Uuid,
) -> ApiResult<Option<RunPromptEvidenceView>> {
    let row = sqlx::query(
        "SELECT agent_prompt_sha256, agent_prompt_excerpt, agent_prompt_citations::text \
                AS agent_citations, reviewer_prompt_sha256, reviewer_prompt_excerpt, \
                reviewer_prompt_citations::text AS reviewer_citations \
         FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let agent_prompt_sha256: Option<String> = row
        .try_get("agent_prompt_sha256")
        .map_err(|_| ApiError::internal_error())?;
    let agent_prompt_excerpt: Option<String> = row
        .try_get("agent_prompt_excerpt")
        .map_err(|_| ApiError::internal_error())?;
    let agent_citations: Option<String> = row
        .try_get("agent_citations")
        .map_err(|_| ApiError::internal_error())?;
    let reviewer_prompt_sha256: Option<String> = row
        .try_get("reviewer_prompt_sha256")
        .map_err(|_| ApiError::internal_error())?;
    let reviewer_prompt_excerpt: Option<String> = row
        .try_get("reviewer_prompt_excerpt")
        .map_err(|_| ApiError::internal_error())?;
    let reviewer_citations: Option<String> = row
        .try_get("reviewer_citations")
        .map_err(|_| ApiError::internal_error())?;
    let agent_citations = parse_prompt_citations(agent_citations.as_deref());
    let reviewer_citations = parse_prompt_citations(reviewer_citations.as_deref());
    if agent_prompt_sha256.is_none()
        && agent_prompt_excerpt.is_none()
        && agent_citations.is_empty()
        && reviewer_prompt_sha256.is_none()
        && reviewer_prompt_excerpt.is_none()
        && reviewer_citations.is_empty()
    {
        return Ok(None);
    }
    Ok(Some(RunPromptEvidenceView {
        agent_prompt_sha256,
        agent_prompt_excerpt,
        agent_citations,
        reviewer_prompt_sha256,
        reviewer_prompt_excerpt,
        reviewer_citations,
    }))
}

#[derive(Default)]
struct LatestResultFields {
    changed_files: Vec<String>,
    diff_stat: Option<String>,
    timed_out: bool,
    duration_ms: Option<u64>,
    agent_model: Option<String>,
    reviewer_model: Option<String>,
}

fn extract_latest_result_fields(result: &Value) -> LatestResultFields {
    let inner = find_task_result_value(result).unwrap_or(result);
    let changed_files = inner
        .get("changed_files")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .take(200)
                .map(|item| item.chars().take(512).collect::<String>())
                .collect()
        });
    let diff_stat = inner
        .get("diff_stat")
        .or_else(|| inner.get("diff_summary"))
        .and_then(Value::as_str)
        .map(|text| text.chars().take(4_000).collect());
    let timed_out = inner
        .get("timed_out")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let duration_ms = inner.get("duration_ms").and_then(Value::as_u64);
    let agent_model = crate::runs::evidence::runtime_model_evidence(
        inner
            .get("agent")
            .and_then(|agent| agent.get("model"))
            .and_then(Value::as_str),
    );
    let reviewer_model = crate::runs::evidence::runtime_model_evidence(
        inner
            .get("reviewer")
            .and_then(|reviewer| reviewer.get("model"))
            .and_then(Value::as_str),
    );
    LatestResultFields {
        changed_files,
        diff_stat,
        timed_out,
        duration_ms,
        agent_model,
        reviewer_model,
    }
}

#[allow(clippy::too_many_lines)]
async fn build_run_detail(
    state: &AppState,
    run: &RunRecord,
    task_id: Uuid,
    project_id: Uuid,
) -> ApiResult<RunDetailView> {
    let service = QueueService::new(state.pool().clone());
    let decisions = service
        .list_review_decisions_for_run(run.id)
        .await
        .map_err(map_queue_error)?;
    let artifacts = crate::artifacts::list_artifacts_for_run(state.pool(), run.id).await?;

    let latest_result_row: Option<Value> = sqlx::query_scalar(
        "SELECT result FROM worker_commands \
         WHERE run_id = $1 AND kind = 'run_task' AND result IS NOT NULL \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(run.id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let LatestResultFields {
        changed_files,
        diff_stat,
        timed_out,
        duration_ms,
        agent_model,
        reviewer_model,
    } = latest_result_row
        .as_ref()
        .map_or_else(LatestResultFields::default, extract_latest_result_fields);
    let failure_message = latest_result_row
        .as_ref()
        .and_then(crate::runs::failure::stored_result_failure_message);
    let provider_auth_required = crate::runs::failure::run_provider_auth_required_for_evidence(
        state.pool(),
        run.id,
        latest_result_row.as_ref(),
    )
    .await
    .map_err(map_queue_error)?;
    let (summary, reviewer_summary) = latest_result_row
        .as_ref()
        .map_or((None, None), extract_run_summaries);
    let prompt = load_prompt_evidence(state, run.id).await?;

    let verify = (run.verify_command.is_some()
        || run.verify_exit_code.is_some()
        || run.verify_output.is_some())
    .then(|| VerifyResultView {
        command: run.verify_command.clone(),
        exit_code: run.verify_exit_code,
        output: run.verify_output.clone(),
        passed: run.verify_exit_code == Some(0),
        timed_out,
        duration_ms,
    });

    let latest_decision = decisions.last().map(review_decision_view).transpose()?;
    let reviewer_decision = decisions
        .iter()
        .rev()
        .find(|decision| decision.source == ReviewDecisionSource::ReviewerAgent);
    let reviewer_verdict = reviewer_decision.map(|decision| match decision.verdict {
        ReviewDecisionVerdict::Approve => atrium_contracts::domain::ReviewVerdict::Approve,
        ReviewDecisionVerdict::Reject | ReviewDecisionVerdict::RequestChanges => {
            atrium_contracts::domain::ReviewVerdict::Reject
        }
    });
    let reviewer_findings = reviewer_decision
        .and_then(|decision| {
            serde_json::from_value::<Vec<atrium_contracts::domain::ReviewFinding>>(
                decision.findings.clone(),
            )
            .ok()
        })
        .unwrap_or_default();
    let reviewer_feedback = reviewer_decision.and_then(|decision| decision.feedback.clone());
    let feedback_signature = decisions
        .iter()
        .rev()
        .find_map(|decision| decision.feedback_signature.clone());
    let awaiting_human = matches!(run.status, atrium_core::RunStatus::WaitingForApproval)
        && decisions
            .iter()
            .all(|decision| decision.source != ReviewDecisionSource::Human);
    let review = if latest_decision.is_some() || reviewer_verdict.is_some() || awaiting_human {
        Some(ReviewSummaryView {
            awaiting_human,
            latest_decision,
            reviewer_verdict,
            reviewer_findings,
            reviewer_feedback,
            feedback_signature,
        })
    } else {
        None
    };

    let failure = match (run.failure_class, run.failure_reason) {
        (Some(class), Some(reason)) => Some(FailureSummaryView {
            class: WireFailureClass::from(class),
            reason: WireFailureReason::from(reason),
            message: failure_message,
            provider_auth_required,
        }),
        _ => None,
    };

    let evidence = RunEvidenceView {
        run_id: RunId::from_uuid(run.id),
        task_id: TaskId::from_uuid(task_id),
        project_id: ProjectId::from_uuid(project_id),
        branch_name: run.branch_name.clone(),
        base_branch: run.base_branch.clone(),
        base_commit: run.base_commit.clone(),
        head_commit: run.head_commit.clone(),
        merge_commit: run.merge_commit.clone(),
        changed_files,
        diff_stat,
        summary,
        reviewer_summary,
        prompt,
        verify,
        review,
        agent_model,
        reviewer_model,
        usage: usage_view(run.tokens_in, run.tokens_out, run.cost_usd),
        failure,
        artifacts,
    };
    Ok(RunDetailView {
        run: run_view(run, project_id)?,
        evidence,
    })
}

/// Lists runs for a project as a cursor page of existing `RunView` records.
///
/// Query parameters: `limit` (default 50, 1..=200), `cursor`, repeatable `status`, and optional
/// `task_id`. Project visibility, deleted-project hiding, archived-project read access and the
/// `run:read`/`project:read` capability/PAT scope checks reuse the shared authorization helpers.
#[allow(clippy::too_many_lines)]
async fn list_project_runs(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::RunRead,
        &["project:read", "run:read"],
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor", "status", "task_id"])?;
    let statuses = match params.get("status") {
        Some(values) => {
            let mut parsed = Vec::with_capacity(values.len());
            for raw in values {
                let trimmed = raw.trim();
                if parse_run_status(trimmed).is_none() {
                    return Err(invalid_query_value("status", "Unknown run status."));
                }
                if !parsed.iter().any(|value: &String| value == trimmed) {
                    parsed.push(trimmed.to_owned());
                }
            }
            parsed
        }
        None => Vec::new(),
    };
    let task_id = parse_query_uuid(&params, "task_id")?;
    if let Some(task_id) = task_id
        && actor.task_project(state.pool(), task_id).await? != project_id
    {
        return Err(ApiError::not_found());
    }
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(RUN_LIST_LIMIT_DEFAULT);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::query(
                "/limit",
                "out_of_range",
                "Must be between 1 and 200.",
            ),
        ]));
    }
    let mut sorted_statuses = statuses.clone();
    sorted_statuses.sort_unstable();
    let scope = format!(
        "project_runs:v1:project={project_id}:status={}:task={}",
        sorted_statuses.join(","),
        task_id.map_or_else(String::new, |id| id.to_string())
    );
    let cursor = single_query_value(&params, "cursor")?
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;

    let mut builder = actor.runs_query(project_id);
    if let Some(task_id) = task_id {
        builder.push(" AND task_id = ").push_bind(task_id);
    }
    if !statuses.is_empty() {
        builder
            .push(" AND status = ANY(")
            .push_bind(statuses.clone())
            .push(")");
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(datetime_from_micros(cursor.key)?)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_cursor = None;
    for row in rows.iter().take(page_size) {
        let run = map_run_row(row).map_err(map_queue_error)?;
        last_cursor = Some(CursorPosition {
            key: datetime_micros(run.created_at)?,
            id: run.id,
        });
        items.push(run_view(&run, project_id)?);
    }
    actor.scope_run_views(state.pool(), &mut items).await?;
    let next_cursor = if has_more {
        last_cursor
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = RunPage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn get_run(
    State(state): State<AppState>,
    principal: Principal,
    Path(run_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let access =
        load_run_authorized(&state, &actor, run_id, Capability::RunRead, &["run:read"]).await?;
    let mut detail =
        build_run_detail(&state, &access.run, access.task.id, access.task.project_id).await?;
    actor
        .scope_run_views(state.pool(), std::slice::from_mut(&mut detail.run))
        .await?;
    json_ok(&detail, Some(access.run.revision))
}

async fn get_run_evidence(
    State(state): State<AppState>,
    principal: Principal,
    Path(run_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let access =
        load_run_authorized(&state, &actor, run_id, Capability::RunRead, &["run:read"]).await?;
    let detail =
        build_run_detail(&state, &access.run, access.task.id, access.task.project_id).await?;
    json_ok(&detail.evidence, Some(access.run.revision))
}

async fn list_run_events(
    State(state): State<AppState>,
    principal: Principal,
    Path(run_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let access =
        load_run_authorized(&state, &actor, run_id, Capability::RunRead, &["run:read"]).await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor", "after_seq"])?;
    let query = RunEventListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        after_seq: parse_query_u64(&params, "after_seq")?,
    };
    query.validate().map_err(query_validation_failed)?;
    let limit = query.limit.unwrap_or(RUN_LIST_LIMIT_DEFAULT);
    let scope = format!(
        "run_events:v1:run={run_id}:after={}",
        query
            .after_seq
            .map_or_else(String::new, |value| value.to_string())
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut after_seq = query.after_seq.unwrap_or(0);
    if let Some(cursor) = cursor {
        let cursor_seq = u64::try_from(cursor.key)
            .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;
        after_seq = after_seq.max(cursor_seq);
    }
    let after_seq_i64 = i64::try_from(after_seq)
        .map_err(|_| ApiError::new(ErrorCode::InvalidCursor, "Invalid cursor."))?;

    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events WHERE run_id = $1 AND seq > $2 \
         ORDER BY seq ASC LIMIT $3"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(run_id)
        .bind(after_seq_i64)
        .bind(i64::from(limit) + 1)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last = None;
    for row in rows.iter().take(page_size) {
        let record = map_event_row(row).map_err(map_queue_error)?;
        last = Some((record.seq, record.event_id));
        items.push(run_event_view(&record, access.task.project_id)?);
    }
    let next_cursor = if has_more {
        last.map(|(seq, id)| {
            encode_cursor(
                &scope,
                CursorPosition {
                    key: i64::try_from(seq).unwrap_or(i64::MAX),
                    id,
                },
            )
        })
        .transpose()?
    } else {
        None
    };
    let page = RunEventPage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn cancel_run(
    State(state): State<AppState>,
    principal: Principal,
    Path(run_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let if_match = parse_if_match(request.headers())?;
    let access = load_run_authorized(
        &state,
        &actor,
        run_id,
        Capability::RunAction,
        &["run:cancel"],
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: RunCancelRequest = read_json_body_or_default(request).await?;
    validate_body(&body)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    // Match claim and completion lock order, including a replacement merge
    // queued by a concurrent completion. Cancel only this run's commands.
    let locks = crate::queue::tx::lock_cancellation_in_tx(&mut tx, access.task.id)
        .await
        .map_err(map_queue_error)?;
    authorize_project_conn(
        tx.as_mut(),
        &actor,
        locks.task.project_id,
        Capability::RunAction,
        &["run:cancel"],
    )
    .await?;
    let run = lock_run_in_tx(&mut tx, run_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    actor.require_run_teams(&locks.task, &run)?;
    check_expected_revision(None, if_match, run.revision)?;
    let run = if run.status == atrium_core::RunStatus::Cancelled {
        run
    } else {
        crate::queue::tx::stop_locked_run_in_tx(
            &mut tx,
            &locks,
            &run,
            body.reason.as_deref(),
            actor.queue_actor(),
            state.auth().now(),
        )
        .await
        .map_err(map_queue_error)?
    };
    let project_id = locks.task.project_id;
    let mut view = run_view(&run, project_id)?;
    actor
        .scope_run_views(tx.as_mut(), std::slice::from_mut(&mut view))
        .await?;
    credential
        .check(&state, tx.as_mut(), project_id, Capability::RunAction)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&RunCancelResponse { run: view }, Some(run.revision))
}

#[allow(clippy::too_many_lines)]
async fn submit_review(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(run_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let run_id = parse_path_uuid(&run_id)?;
    let access = load_run_authorized(
        &state,
        &actor,
        run_id,
        Capability::TaskReview,
        &["task:review"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: ReviewSubmitRequest = read_json_body(request).await?;
    validate_body(&body)?;
    check_expected_revision(None, if_match, access.run.revision)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let task = lock_task_authorized(
        &mut tx,
        &actor,
        access.task.id,
        Capability::TaskReview,
        &["task:review"],
    )
    .await?;
    let project = task.project_id;
    let write = crate::review::ReviewService::new(state.pool().clone())
        .with_artifact_store(state.artifact_store())
        .submit_locked_human_review(
            &mut tx,
            task,
            crate::review::HumanReviewRequest {
                run_id,
                actor_account_id: actor.account_id,
                request: body,
                expected_revision: if_match,
                context: crate::review::HumanReviewContext {
                    request_id: Some(context.request_id),
                    allowed_team_ids: actor.allowed_team_ids(),
                    ip_address: context.ip_address.clone(),
                    user_agent: context.user_agent.clone(),
                    token_id: actor
                        .principal
                        .token_id
                        .map(atrium_contracts::PatId::as_uuid),
                },
                now: state.auth().now(),
            },
        )
        .await
        .map_err(map_queue_error)?;
    let checked = credential
        .check(&state, tx.as_mut(), project, Capability::TaskReview)
        .await?;
    let outcome = write.commit(tx, checked).await.map_err(map_queue_error)?;
    json_ok(&outcome.response, Some(outcome.run.revision))
}
