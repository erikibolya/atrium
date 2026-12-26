//! Design Studio transactional services: studies, brief edits, human decisions, render job
//! orchestration, comments and implementation handoff.

use atrium_contracts::common::{CursorPage, Metadata};
use atrium_contracts::design::{
    CreateDesignCommentRequest, CreateDesignDecisionRequest, CreateDesignHandoffRequest,
    CreateDesignHandoffResponse, CreateDesignStudyRequest, DesignCommentView, DesignDecisionKind,
    DesignDecisionPage, DesignDecisionResponse, DesignHandoffEventPayload,
    DesignHandoffReferenceView, DesignRenderJobEventPayload, DesignRenderJobPage,
    DesignRenderJobView, DesignRoundView, DesignStudioActivityCounts, DesignStudioActivityView,
    DesignStudyActivityView, DesignStudyDetailView, DesignStudyPage, DesignStudyStatus,
    DesignVariantPage, RequestDesignRenderRequest, RequestDesignRenderResponse,
    UpdateDesignBriefRequest,
};
use atrium_contracts::design::{DesignRenderJobId, DesignRoundId};
use atrium_contracts::design_brief_link::{
    CreateBriefDesignStudyRequest, CreateBriefDesignStudyResponse,
};
use atrium_contracts::events::DesignDecisionEventPayload;
use atrium_contracts::ids::RenderRequestId;
use atrium_contracts::ids::{
    AccountId, ArtifactId, CommandId, DesignDecisionId, DesignStudyId, DesignVariantId, TaskId,
};
use atrium_contracts::renderer::{RenderLimits, RendererAdapter};
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_contracts::worker::DesignRenderCommandPayload;
use atrium_core::design::{
    DesignDecisionAction, DesignDecisionActor, DesignRenderJobState, DesignStudyState,
    ImplementationHandoffInput, MAX_FEEDBACK_CHARS, MAX_RENDER_INFRA_ATTEMPTS,
    MAX_RENDER_TASK_ATTEMPTS, authorize_design_decision, can_edit_brief, can_request_render,
    can_retry_render_job, evaluate_decision, plan_implementation_handoff, sanitize_design_text,
    validate_brief_input, validate_comment_body, validate_decision_feedback,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, map_queue_error, record_audit_in_tx};
use crate::api::http::{
    CursorPosition, body_validation_failed, check_expected_revision, conflict_error,
    database_error, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
    forbidden_error, insufficient_scope_error, internal_error, revision_conflict_error,
};
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::brief::lock_brief_in_tx;
use crate::design::artifacts::Inspection;
use crate::design::brief_link::{
    clear_brief_link_variant_in_tx, get_brief_link, insert_brief_link_in_tx,
    load_brief_revision_snapshot, resolve_study_brief_link, set_brief_link_variant_in_tx,
};
use crate::design::handoff;
use crate::design::model::{
    COMMENT_SELECT, DECISION_SELECT, HandoffRecord, JOB_SELECT, ROUND_SELECT, STUDY_SELECT,
    StudyRecord, VARIANT_SELECT, VariantRecord, comment_view, decision_view, handoff_view,
    job_view, map_comment_row, map_decision_row, map_job_row, map_round_row, map_study_row,
    map_variant_row, round_view, study_view, variant_view,
};
use crate::design::mutation::DesignWrite;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::{
    CreateTaskInput, NewEvent, QueueActor, QueueError, append_event_in_tx, create_task_in_tx,
    load_task_in_tx,
};
use crate::tokens::principal_has_scope;

mod creation;
use creation::CreationKey;

/// Server-side render limits caps (aligned with CONTRACTS §7.1 and `RenderLimits::default`).
pub(crate) const SERVER_RENDER_CAPS: RenderLimits = RenderLimits {
    wall_timeout_ms: 180_000,
    cpu_seconds: 120,
    memory_bytes: 2_147_483_648,
    address_space_bytes: 6_442_450_944,
    max_artifacts: 200,
    max_artifact_bytes: 26_214_400,
    max_total_artifact_bytes: 134_217_728,
    max_output_bytes: 1_048_576,
};

/// Outcome of recording a human decision.
pub(crate) struct DecisionSubmitOutcome {
    pub response: DesignDecisionResponse,
    pub study_revision: u64,
}

/// Outcome of creating/updating a study or comment.
pub(crate) struct StudyOutcome {
    pub study: DesignStudyDetailView,
    pub revision: u64,
}

/// Converts a pure design rule error into the API error envelope.
pub(crate) fn design_rule_error(error: atrium_core::design::DesignRuleError) -> ApiError {
    use atrium_core::design::DesignRuleError as Rule;
    match error {
        Rule::Validation(issues) => {
            let issues = issues
                .into_iter()
                .map(|issue| ValidationIssue::body(issue.path, issue.code, issue.message))
                .collect();
            body_validation_failed(issues)
        }
        Rule::RevisionFeedbackRequired => body_validation_failed(vec![ValidationIssue::body(
            "/feedback",
            "required",
            "Revision requests require feedback.",
        )]),
        Rule::BriefRequired => body_validation_failed(vec![ValidationIssue::body(
            "/brief",
            "required",
            "A non-empty brief is required.",
        )]),
        Rule::NonHumanActor | Rule::MissingHumanAccount | Rule::RoleDenied => forbidden_error(),
        Rule::ReadOnlyCredential | Rule::MissingDecideScope => {
            insufficient_scope_error("Token lacks permission for design decisions.")
        }
        Rule::InvalidStudyTransition
        | Rule::InvalidRoundTransition
        | Rule::InvalidVariantTransition
        | Rule::InvalidRenderJobTransition
        | Rule::BriefNotApproved
        | Rule::NoReadyVariant
        | Rule::VariantNotReady
        | Rule::SelectedVariantMismatch
        | Rule::StudyNotApproved
        | Rule::VariantNotApproved
        | Rule::RenderLimitExceeded(_)
        | Rule::RenderNotRetryable => conflict_error(error_message(&error)),
    }
}

fn error_message(error: &atrium_core::design::DesignRuleError) -> &'static str {
    use atrium_core::design::DesignRuleError as Rule;
    match error {
        Rule::InvalidStudyTransition => "Study state does not allow this action.",
        Rule::InvalidRoundTransition => "Round state does not allow this action.",
        Rule::InvalidVariantTransition => "Variant state does not allow this action.",
        Rule::InvalidRenderJobTransition => "Render job state does not allow this action.",
        Rule::BriefNotApproved => "The brief must be approved before rendering.",
        Rule::NoReadyVariant => "No ready variants are available.",
        Rule::VariantNotReady => "Variant is not ready for a decision.",
        Rule::SelectedVariantMismatch => "Variant does not match the approved selection.",
        Rule::StudyNotApproved => "Study is not approved for handoff.",
        Rule::VariantNotApproved => "Variant is not approved for handoff.",
        Rule::RenderLimitExceeded(_) => "Render job limit exceeded.",
        Rule::RenderNotRetryable => "Render job cannot be retried.",
        _ => "Design action conflicts with the current state.",
    }
}

fn legacy_status_label(state: DesignStudyState) -> &'static str {
    state.legacy_status()
}

fn bounded_validation_issues(error: Vec<ValidationIssue>) -> ApiError {
    body_validation_failed(error)
}

/// For a mutation, acquire the study lock in a *separate* statement first.
/// The active round is a subquery and needs the snapshot after any lock wait.
pub(crate) async fn load_study<'a>(
    executor: impl sqlx::Executor<'a, Database = Postgres>,
    project_id: Uuid,
    study_id: Uuid,
) -> Result<Option<StudyRecord>, QueueError> {
    let sql =
        format!("SELECT {STUDY_SELECT} FROM design_studies WHERE id = $1 AND project_id = $2");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .bind(project_id)
        .fetch_optional(executor)
        .await?;
    row.as_ref()
        .map(map_study_row)
        .transpose()
        .map_err(|_| QueueError::CorruptRow("design_study"))
}

async fn latest_round_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    for_update: bool,
) -> ApiResult<Option<crate::design::model::RoundRecord>> {
    let suffix = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT {ROUND_SELECT} FROM design_rounds WHERE study_id = $1 \
         ORDER BY round_number DESC, id DESC LIMIT 1{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_round_row).transpose()
}

pub(super) async fn load_variant_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    variant_id: Uuid,
    for_update: bool,
) -> Result<Option<VariantRecord>, QueueError> {
    let suffix = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT {VARIANT_SELECT} FROM design_variants \
         WHERE id = $1 AND study_id = $2{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(variant_id)
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref()
        .map(map_variant_row)
        .transpose()
        .map_err(|_| QueueError::CorruptRow("design_variant"))
}

async fn load_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    study_id: Uuid,
    job_id: Uuid,
    for_update: bool,
) -> ApiResult<Option<crate::design::model::RenderJobRecord>> {
    let suffix = if for_update { " FOR UPDATE NOWAIT" } else { "" };
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs \
         WHERE id = $1 AND study_id = $2 AND project_id = $3{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .bind(study_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(super::cancel::design_lock_error)?;
    row.as_ref().map(map_job_row).transpose()
}

async fn load_decision_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    decision_id: Uuid,
) -> ApiResult<Option<crate::design::model::DecisionRecord>> {
    let sql =
        format!("SELECT {DECISION_SELECT} FROM design_decisions WHERE id = $1 AND study_id = $2");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(decision_id)
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_decision_row).transpose()
}

#[allow(clippy::too_many_arguments)]
async fn audit(
    tx: &mut Transaction<'_, Postgres>,
    context: &RequestContext,
    actor: &Actor<'_>,
    action: &str,
    project_id: Uuid,
    target_type: &str,
    target_id: Uuid,
    metadata: Value,
) -> ApiResult<()> {
    let record = AuditRecord::custom(actor.audit_actor(), action)
        .with_project_id(project_id)
        .with_target_ref(target_type, target_id)
        .with_metadata(metadata);
    record_audit_in_tx(tx, context, record).await
}

async fn append_study_event(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    study: &StudyRecord,
    actor: &Actor<'_>,
    payload: Value,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let event = NewEvent::new(
        event_type,
        Some(study.project_id),
        actor.queue_actor(),
        payload,
        now,
    )
    .with_links(study.task_id, None, None)
    .with_resource("design_study", study.id.to_string(), Some(study.revision));
    append_event_in_tx(tx, &event)
        .await
        .map(|_| ())
        .map_err(map_queue_error)
}

/// Cancels an active automatically-requested generation job for a study (used when a human
/// edits the brief or supersedes automatic generation with an explicit render request).
pub(crate) async fn cancel_active_auto_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<Option<Uuid>> {
    let row = sqlx::query(
        "SELECT id, command_id FROM design_render_jobs \
         WHERE study_id = $1 AND state IN ('queued', 'running') AND auto_generated \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE NOWAIT",
    )
    .bind(study_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(super::cancel::design_lock_error)?;
    let Some(row) = row else {
        return Ok(None);
    };
    let job_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let command_id: Option<Uuid> = row
        .try_get("command_id")
        .map_err(|_| ApiError::internal_error())?;
    if let Some(command_id) = command_id {
        sqlx::query(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1, \
             lease_token_hash = NULL WHERE id = (SELECT id FROM worker_commands
              WHERE id=$2 AND kind='design.render' AND status IN ('queued','claimed','running') FOR UPDATE NOWAIT)",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await
        .map_err(super::cancel::design_lock_error)?;
    }
    sqlx::query(
        "UPDATE design_render_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
         failure_code = 'cancelled', failure_message = 'Automatic generation was superseded.', \
         retryable = false, finished_at = $1, updated_at = $1 WHERE id = $2",
    )
    .bind(now)
    .bind(job_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(Some(job_id))
}

/// Encodes the deterministic first automatic generation job in a transaction. Used by the
/// supervisor trigger to recover studies left in `generating` without an active job.
#[allow(clippy::too_many_lines)]
pub(crate) async fn ensure_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    now: OffsetDateTime,
    agent_timeout_ms: u64,
) -> ApiResult<Option<Uuid>> {
    // Recovery has no initiating credential with which to authorize capture reads.
    if study.state != DesignStudyState::Generating
        || study.source_capture_id.is_some()
        || study.task_id.is_some()
    {
        return Ok(None);
    }
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM design_generation_jobs \
         WHERE study_id = $1 AND state IN ('queued', 'running'))",
    )
    .bind(study.id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if active {
        return Ok(None);
    }
    let Some(round_id) = study.active_round_id else {
        crate::design::generation::reject_recovery(tx, study, now)
            .await
            .map_err(map_queue_error)?;
        return Ok(None);
    };
    let _ = crate::design::generation::cancel_active_generation_in_tx(
        tx,
        study.id,
        crate::queue::QueueActor::System,
        now,
    )
    .await?;
    let generation = crate::design::generation::create_generation_job_in_tx(
        tx,
        study.project_id,
        study.id,
        round_id,
        study.task_id,
        study.created_by,
        crate::queue::QueueActor::System,
        now,
        None,
        agent_timeout_ms,
        &mut Inspection::locked(None), // recovery never reads a visual source
    )
    .await;
    match generation {
        Ok(Some(job)) => return Ok(Some(job.id)),
        Ok(None) => {}
        Err(error) if error.code() == ErrorCode::ValidationFailed => {}
        Err(error) => return Err(error),
    }
    crate::design::generation::reject_recovery(tx, study, now)
        .await
        .map_err(map_queue_error)?;
    Ok(None)
}

struct NewStudyBriefLink {
    brief_id: Uuid,
    brief_revision: u64,
    node_id: String,
    screen: String,
    state: Metadata,
}

enum StudyOrigin<'a> {
    Studio(Option<atrium_contracts::design::DesignCaptureSource>),
    Brief(&'a NewStudyBriefLink),
}

fn compose_brief_from_node(
    snapshot: &crate::design::brief_link::BriefRevisionSnapshot,
    node: &crate::design::brief_link::SourceNode<'_>,
    request: &CreateBriefDesignStudyRequest,
) -> String {
    let mut lines = vec![format!("Brief step: {}", node.title)];
    if let Some(sketch_title) = node.screen_title {
        lines.push(format!("Screen: {sketch_title}"));
    }
    if !node.text.trim().is_empty() {
        lines.push(String::new());
        lines.push(node.text.trim().to_owned());
    }
    let criteria: Vec<&str> = node
        .criteria
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if !criteria.is_empty() {
        lines.push(String::new());
        lines.push("Acceptance criteria:".to_owned());
        for item in criteria {
            lines.push(format!("- {item}"));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "Source brief: {} (revision {}, step {}, screen {})",
        snapshot.title, request.brief_revision, request.node_id, request.screen
    ));
    lines.join("\n")
}

/// Persists a new independent study, round, automatic generation job and optional Brief origin
/// link inside the caller transaction.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
async fn persist_created_study(
    tx: &mut Transaction<'_, Postgres>,
    write: &DesignWrite<'_>,
    inspection: &mut Inspection<'_>,
    title: &str,
    brief: &str,
    origin: StudyOrigin<'_>,
    key: Option<&CreationKey>,
    now: OffsetDateTime,
) -> ApiResult<(StudyOutcome, bool)> {
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (link, capture) = match origin {
        StudyOrigin::Brief(link) => (Some(link), None),
        StudyOrigin::Studio(source) => (None, source),
    };
    if let Some(source) = capture {
        crate::design::generation::authorize_source(tx, actor, project_id, None).await?;
        let valid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM visual_captures \
             WHERE project_id=$1 AND id=$2 AND round_id=$3 AND kind='screenshot')",
        )
        .bind(project_id)
        .bind(source.capture_id.as_uuid())
        .bind(source.round_id.as_uuid())
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if !valid {
            return Err(ApiError::not_found());
        }
    }
    // Both origin types have been authorized and validated under the project lock.
    if let Some(key) = key
        && let Some(previous) = key.begin(tx, actor, project_id, inspection, now).await?
    {
        return Ok((previous, true));
    }
    let study_id = Uuid::now_v7();
    let round_id = Uuid::now_v7();
    let insert_study = format!(
        "INSERT INTO design_studies \
         (id, project_id, task_id, title, brief, status, state, brief_approved_by, \
          brief_approved_at, created_by, revision, created_at, updated_at, source_capture_id, source_round_id) \
         VALUES ($1, $2, NULL, $3, $4, 'brief_ready', 'generating', $5, $6, $5, 1, $6, $6, $7, $8) \
         RETURNING {STUDY_SELECT}"
    );
    sqlx::query(sqlx::AssertSqlSafe(insert_study))
        .bind(study_id)
        .bind(project_id)
        .bind(title)
        .bind(brief)
        .bind(actor.account_id)
        .bind(now)
        .bind(capture.map(|source| source.capture_id.as_uuid()))
        .bind(capture.map(|source| source.round_id.as_uuid()))
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let insert_round = format!(
        "INSERT INTO design_rounds \
         (id, study_id, round_number, brief_snapshot, adapter, adapter_config, state, created_by, created_at, updated_at) \
         VALUES ($1, $2, 1, $3, 'static-html', '{{}}'::jsonb, 'brief_ready', $4, $5, $5) \
         RETURNING {ROUND_SELECT}"
    );
    sqlx::query(sqlx::AssertSqlSafe(insert_round))
        .bind(round_id)
        .bind(study_id)
        .bind(brief)
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(link) = link {
        insert_brief_link_in_tx(
            tx,
            study_id,
            project_id,
            link.brief_id,
            link.brief_revision,
            &link.node_id,
            &link.screen,
            &link.state,
            actor.account_id,
            now,
        )
        .await?;
    }
    let generation_job = crate::design::generation::create_generation_job_in_tx(
        tx,
        project_id,
        study_id,
        round_id,
        None,
        actor.account_id,
        actor.queue_actor(),
        now,
        None,
        write.state.config().agent_timeout_ms(),
        inspection,
    )
    .await?;
    let study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let generation_job_id = generation_job.as_ref().map(|job| job.id);
    let mut created_payload = json!({
        "study_id": study.id,
        "task_id": study.task_id,
        "status": legacy_status_label(study.state),
        "state": study.state.as_str(),
        "job_id": generation_job_id,
        "generation_job_id": generation_job_id,
    });
    let mut audit_metadata = json!({
        "study_id": study.id,
        "task_id": study.task_id,
        "status": legacy_status_label(study.state),
        "state": study.state.as_str(),
        "job_id": generation_job_id,
        "generation_job_id": generation_job_id,
        "generation_command_id": Value::Null,
        "brief_approved": true,
    });
    if let Some(link) = link
        && let (Some(payload), Some(metadata)) = (
            created_payload.as_object_mut(),
            audit_metadata.as_object_mut(),
        )
    {
        payload.insert("brief_id".to_owned(), json!(link.brief_id.to_string()));
        payload.insert("brief_revision".to_owned(), json!(link.brief_revision));
        payload.insert("node_id".to_owned(), json!(link.node_id));
        payload.insert("screen".to_owned(), json!(link.screen));
        metadata.insert("brief_id".to_owned(), json!(link.brief_id.to_string()));
        metadata.insert("brief_revision".to_owned(), json!(link.brief_revision));
        metadata.insert("node_id".to_owned(), json!(link.node_id));
        metadata.insert("screen".to_owned(), json!(link.screen));
    }
    append_study_event(
        tx,
        "design.study_created",
        &study,
        actor,
        created_payload,
        now,
    )
    .await?;
    audit(
        tx,
        context,
        actor,
        "design.study.created",
        project_id,
        "design_study",
        study.id,
        audit_metadata,
    )
    .await?;
    if let Some(job) = &generation_job {
        audit(
            tx,
            context,
            actor,
            "design.generate.requested",
            project_id,
            "design_generation_job",
            job.id,
            json!({
                "job_id": job.id,
                "study_id": study_id,
                "round_id": round_id,
                "variant_count": job.variant_count,
                "state": "queued",
            }),
        )
        .await?;
    }
    let view = study_view(&study)?;
    let revision = study.revision;
    if let Some(key) = key {
        key.complete(tx, study_id, revision).await?;
    }
    Ok((
        StudyOutcome {
            study: view,
            revision,
        },
        false,
    ))
}

/// Inserts the `design_studies` row and its initial `design_rounds` draft round for an existing
/// backing task. Shared by Design Studio creation and capture-created design studies.
pub(crate) async fn insert_study_for_task_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    title: &str,
    brief: Option<&str>,
    created_by: Uuid,
    now: OffsetDateTime,
) -> ApiResult<Uuid> {
    let study_id = Uuid::now_v7();
    let round_id = Uuid::now_v7();
    let insert_study = format!(
        "INSERT INTO design_studies \
         (id, project_id, task_id, title, brief, status, state, created_by, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'draft', 'draft', $6, 1, $7, $7) \
         RETURNING {STUDY_SELECT}"
    );
    let study_row = sqlx::query(sqlx::AssertSqlSafe(insert_study))
        .bind(study_id)
        .bind(project_id)
        .bind(task_id)
        .bind(title)
        .bind(brief)
        .bind(created_by)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await;
    match study_row {
        Ok(row) => {
            let _study = map_study_row(&row)?;
        }
        Err(error) if is_unique(&error) => {
            return Err(conflict_error(
                "A design study already exists for this task.",
            ));
        }
        Err(error) => return Err(database_error(&error)),
    }
    let insert_round = format!(
        "INSERT INTO design_rounds \
         (id, study_id, round_number, brief_snapshot, adapter, adapter_config, state, created_by, created_at, updated_at) \
         VALUES ($1, $2, 1, $3, 'static-html', '{{}}'::jsonb, 'draft', $4, $5, $5) \
         RETURNING {ROUND_SELECT}"
    );
    let round_row = sqlx::query(sqlx::AssertSqlSafe(insert_round))
        .bind(round_id)
        .bind(study_id)
        .bind(brief.unwrap_or_default())
        .bind(created_by)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let _round = map_round_row(&round_row)?;
    Ok(study_id)
}

/// Creates a Design Studio study with an already human-approved brief and requests automatic AI
/// generation. No task rows are created and the study is independent of tasks.
pub(crate) async fn create_study(
    write: &DesignWrite<'_>,
    request: &CreateDesignStudyRequest,
    idempotency_key: Option<&str>,
) -> ApiResult<(StudyOutcome, bool)> {
    request.validate().map_err(bounded_validation_issues)?;
    let title_raw = request.title.trim();
    let mut issues = validate_brief_input(title_raw, Some(&request.brief), true);
    if !issues.is_empty() {
        let issues = issues
            .drain(..)
            .map(|issue| ValidationIssue::body(issue.path, issue.code, issue.message))
            .collect();
        return Err(body_validation_failed(issues));
    }
    let title = sanitize_design_text(title_raw, 200);
    let brief = sanitize_design_text(&request.brief, 16_000);
    let (mut tx, mut inspection) = write.begin().await?;
    creation::authorize(&mut tx, write.actor, write.project_id).await?;
    let key = CreationKey::new(
        write.actor,
        write.project_id,
        None,
        request,
        idempotency_key,
    )?;
    let outcome = persist_created_study(
        &mut tx,
        write,
        &mut inspection,
        &title,
        &brief,
        StudyOrigin::Studio(request.source_capture),
        key.as_ref(),
        write.state.auth().now(),
    )
    .await?;
    write.commit(tx, inspection).await?;
    Ok(outcome)
}

/// Creates a Design Studio study from an exact Brief revision node/step and persists the origin
/// link (project, Brief document, revision, step, screen and original selection state).
#[allow(clippy::too_many_lines)]
pub(crate) async fn create_study_from_brief(
    write: &DesignWrite<'_>,
    brief_id: Uuid,
    request: &CreateBriefDesignStudyRequest,
    idempotency_key: Option<&str>,
) -> ApiResult<(CreateBriefDesignStudyResponse, u64, bool)> {
    request.validate().map_err(bounded_validation_issues)?;
    let (actor, project_id) = (write.actor, write.project_id);
    let (mut tx, mut inspection) = write.begin().await?;
    creation::authorize(&mut tx, actor, project_id).await?;
    crate::api::access::authorize_project_conn(
        tx.as_mut(),
        actor,
        project_id,
        crate::authz::Capability::TaskRead,
        crate::brief::READ_SCOPES,
    )
    .await?;
    let brief_record = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if brief_record.archived_at.is_some() {
        return Err(conflict_error(
            "Archived briefs cannot originate a design study.",
        ));
    }
    let snapshot = load_brief_revision_snapshot(
        &mut tx,
        project_id,
        brief_id,
        request.brief_revision,
        &request.screen,
    )
    .await?
    .ok_or_else(|| {
        body_validation_failed(vec![ValidationIssue::body(
            "/brief_revision",
            "not_found",
            "Brief revision does not exist.",
        )])
    })?;
    let node = snapshot
        .node(&request.screen, &request.node_id)
        .ok_or_else(|| {
            body_validation_failed(vec![ValidationIssue::body(
                "/node_id",
                "not_found",
                "Brief node does not exist in this revision.",
            )])
        })?;
    let state_issues =
        validate_brief_link_state_references(&snapshot, &request.screen, &request.state);
    if !state_issues.is_empty() {
        return Err(body_validation_failed(state_issues));
    }
    let title_raw = request
        .title
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(node.title.trim());
    let composed_brief = compose_brief_from_node(&snapshot, &node, request);
    let brief_raw = request
        .brief
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(composed_brief.as_str());
    let issues = validate_brief_input(title_raw, Some(brief_raw), true);
    if !issues.is_empty() {
        let issues = issues
            .into_iter()
            .map(|issue| ValidationIssue::body(issue.path, issue.code, issue.message))
            .collect();
        return Err(body_validation_failed(issues));
    }
    let title = sanitize_design_text(title_raw, 200);
    let brief = sanitize_design_text(brief_raw, 16_000);
    let link = NewStudyBriefLink {
        brief_id,
        brief_revision: request.brief_revision,
        node_id: request.node_id.clone(),
        screen: request.screen.clone(),
        state: request.state.clone(),
    };
    let key = CreationKey::new(actor, project_id, Some(brief_id), request, idempotency_key)?;
    let (outcome, replayed) = persist_created_study(
        &mut tx,
        write,
        &mut inspection,
        &title,
        &brief,
        StudyOrigin::Brief(&link),
        key.as_ref(),
        write.state.auth().now(),
    )
    .await?;
    let brief_link = resolve_study_brief_link(&mut tx, project_id, outcome.study.id.as_uuid())
        .await?
        .ok_or_else(ApiError::internal_error)?;
    write.commit(tx, inspection).await?;
    let revision = outcome.revision;
    Ok((
        CreateBriefDesignStudyResponse {
            study: outcome.study,
            brief_link,
        },
        revision,
        replayed,
    ))
}

fn validate_brief_link_state_references(
    snapshot: &crate::design::brief_link::BriefRevisionSnapshot,
    screen: &str,
    state: &Metadata,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if let Some(Value::Array(node_ids)) = state.get("selected_node_ids") {
        for (index, node_id) in node_ids.iter().enumerate() {
            let Some(node_id) = node_id.as_str() else {
                continue;
            };
            if snapshot.node(screen, node_id).is_none() {
                issues.push(ValidationIssue::body(
                    format!("/state/selected_node_ids/{index}"),
                    "not_found",
                    "Brief node does not exist in this revision.",
                ));
            }
        }
    }
    if let Some(Value::String(sketch_id)) = state.get("selected_sketch_id")
        && !snapshot
            .sketches
            .iter()
            .any(|sketch| sketch.id == *sketch_id)
    {
        issues.push(ValidationIssue::body(
            "/state/selected_sketch_id",
            "not_found",
            "Brief sketch does not exist in this revision.",
        ));
    }
    issues
}

/// Loads the resolved Brief origin link for a study in the same project.
pub(crate) async fn get_study_brief_link(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<Option<atrium_contracts::design_brief_link::DesignStudyBriefLinkView>> {
    load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    get_brief_link(state.pool(), project_id, study_id).await
}

fn is_unique(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}

/// Lists studies in a project with cursor pagination, optional status filter and `q` search.
pub(crate) async fn list_studies(
    state: &AppState,
    project_id: Uuid,
    limit: u32,
    status: Option<String>,
    q: Option<String>,
    cursor: Option<String>,
) -> ApiResult<DesignStudyPage> {
    if limit == 0 || limit > 200 {
        return Err(body_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let scope = format!(
        "design_studies:v1:project={project_id}:status={}:q={}",
        status.as_deref().unwrap_or(""),
        q.as_deref().map_or("", str::trim)
    );
    let position = cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(STUDY_SELECT);
    builder
        .push(" FROM design_studies WHERE project_id = ")
        .push_bind(project_id);
    if let Some(status) = status.as_deref() {
        if status == "generating" {
            builder.push(" AND state = ").push_bind("generating");
        } else {
            builder.push(" AND status = ").push_bind(status);
        }
    }
    if let Some(q) = q.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        builder
            .push(" AND title ILIKE ")
            .push_bind(format!("%{}%", crate::api::http::escape_like_pattern(q)))
            .push(" ESCAPE '\\'");
    }
    if let Some(position) = position {
        let ts = datetime_from_micros(position.key)?;
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(ts)
            .push(", ")
            .push_bind(position.id)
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
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    let mut records: Vec<StudyRecord> = rows
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(map_study_row)
        .collect::<ApiResult<_>>()?;
    let next_cursor = if has_more {
        records
            .last()
            .map(|record| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(record.created_at)?,
                        id: record.id,
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    let mut items = Vec::with_capacity(records.len());
    for record in &records {
        items.push(study_view(record)?);
    }
    records.clear();
    Ok(CursorPage::new(items, next_cursor))
}

/// Loads one study view.
pub(crate) async fn get_study(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<StudyOutcome> {
    let study = load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let revision = study.revision;
    let mut study = study_view(&study)?;
    study.render_availability = Some(super::manual_render(state.pool(), state, project_id).await?);
    Ok(StudyOutcome { study, revision })
}

/// Updates title/brief, resetting the workflow to draft (requires re-approval).
#[allow(clippy::too_many_lines)]
pub(crate) async fn update_brief(
    write: &DesignWrite<'_>,
    study_id: Uuid,
    request: &UpdateDesignBriefRequest,
    if_match: Option<u64>,
) -> ApiResult<StudyOutcome> {
    request.validate().map_err(bounded_validation_issues)?;
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    check_expected_revision(request.expected_revision, if_match, study.revision)?;
    if manual_render_active(&mut tx, study_id).await? {
        return Err(conflict_error(
            "A render or preview rebuild is in progress.",
        ));
    }
    if let Some(title) = request.title.as_deref()
        && title.trim().is_empty()
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/title",
            "required",
            "Must not be empty.",
        )]));
    }
    let new_state = if can_edit_brief(study.state) {
        atrium_core::design::apply_brief_edit(study.state).map_err(design_rule_error)?
    } else {
        return Err(conflict_error(
            "Study brief cannot be edited in its current state.",
        ));
    };
    let _ = crate::design::generation::cancel_active_generation_in_tx(
        &mut tx,
        study_id,
        actor.queue_actor(),
        now,
    )
    .await?;
    let title = request.title.as_deref().map_or_else(
        || study.title.clone(),
        |value| sanitize_design_text(value.trim(), 200),
    );
    let brief = match &request.brief {
        Some(Some(text)) => Some(sanitize_design_text(text, 16_000)),
        Some(None) => None,
        None => study.brief.clone(),
    };
    if study.state == DesignStudyState::Generating {
        let _ = cancel_active_auto_generation_in_tx(&mut tx, study_id, now).await?;
    }
    let clear_approval = study.brief_approved_by.is_some();
    let status = legacy_status_label(new_state);
    let update_sql = format!(
        "UPDATE design_studies SET title = $1, brief = $2, state = $3, status = $4, \
         brief_approved_by = CASE WHEN $5 THEN NULL ELSE brief_approved_by END, \
         brief_approved_at = CASE WHEN $5 THEN NULL ELSE brief_approved_at END, \
         generation_failure_class = NULL, generation_failure_code = NULL, \
         generation_failure_message = NULL, generation_retryable = false, \
         revision = revision + 1, updated_at = $6 \
         WHERE id = $7 AND project_id = $8 AND revision = $9 \
         RETURNING {STUDY_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(&title)
        .bind(brief.as_deref())
        .bind(new_state.as_str())
        .bind(status)
        .bind(clear_approval)
        .bind(now)
        .bind(study_id)
        .bind(project_id)
        .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| revision_conflict_error(study.revision))?;
    let updated = map_study_row(&row)?;
    if let Some(round) = latest_round_in_tx(&mut tx, study_id, false).await?
        && round.state != atrium_core::design::DesignRoundState::Superseded
        && matches!(
            round.state,
            atrium_core::design::DesignRoundState::Draft
                | atrium_core::design::DesignRoundState::BriefReady
        )
    {
        sqlx::query(
            "UPDATE design_rounds SET brief_snapshot = $1, state = 'draft', updated_at = $2 \
             WHERE id = $3 AND study_id = $4",
        )
        .bind(brief.as_deref().unwrap_or_default())
        .bind(now)
        .bind(round.id)
        .bind(study_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }
    append_study_event(
        &mut tx,
        "design.study_updated",
        &updated,
        actor,
        json!({
            "study_id": updated.id,
            "task_id": updated.task_id,
            "status": legacy_status_label(updated.state),
            "state": updated.state.as_str(),
            "revision": updated.revision,
        }),
        now,
    )
    .await?;
    audit(
        &mut tx,
        context,
        actor,
        "design.study.updated",
        project_id,
        "design_study",
        study_id,
        json!({
            "study_id": study_id,
            "state": updated.state.as_str(),
            "revision": updated.revision,
        }),
    )
    .await?;
    write.commit(tx, inspection).await?;
    let revision = updated.revision;
    Ok(StudyOutcome {
        study: study_view(&updated)?,
        revision,
    })
}

/// Lists rounds for a study.
pub(crate) async fn list_rounds(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<Vec<DesignRoundView>> {
    load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let sql = format!(
        "SELECT {ROUND_SELECT} FROM design_rounds WHERE study_id = $1 \
         ORDER BY round_number ASC, id ASC"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    rows.iter()
        .map(map_round_row)
        .map(|res| res.and_then(|round| round_view(&round)))
        .collect()
}

/// Lists variants for a study (cursor paginated, ordered by round/position/created).
pub(crate) async fn list_variants(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    limit: u32,
    cursor: Option<String>,
) -> ApiResult<DesignVariantPage> {
    if limit == 0 || limit > 200 {
        return Err(body_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let scope = format!("design_variants:v1:project={project_id}:study={study_id}");
    let position = cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(VARIANT_SELECT);
    builder
        .push(" FROM design_variants WHERE study_id = ")
        .push_bind(study_id);
    if let Some(position) = position {
        let ts = datetime_from_micros(position.key)?;
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(ts)
            .push(", ")
            .push_bind(position.id)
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
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    let records: Vec<VariantRecord> = rows
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(map_variant_row)
        .collect::<ApiResult<_>>()?;
    let next_cursor = if has_more {
        records
            .last()
            .map(|record| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(record.created_at)?,
                        id: record.id,
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    let mut items = Vec::with_capacity(records.len());
    for record in &records {
        items.push(variant_view(record)?);
    }
    Ok(CursorPage::new(items, next_cursor))
}

/// Lists immutable decisions for a study.
pub(crate) async fn list_decisions(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    limit: u32,
    cursor: Option<String>,
) -> ApiResult<DesignDecisionPage> {
    if limit == 0 || limit > 200 {
        return Err(body_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let scope = format!("design_decisions:v1:project={project_id}:study={study_id}");
    let position = cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(DECISION_SELECT);
    builder
        .push(" FROM design_decisions WHERE study_id = ")
        .push_bind(study_id);
    if let Some(position) = position {
        let ts = datetime_from_micros(position.key)?;
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(ts)
            .push(", ")
            .push_bind(position.id)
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
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    let records: Vec<crate::design::model::DecisionRecord> = rows
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(map_decision_row)
        .collect::<ApiResult<_>>()?;
    let next_cursor = if has_more {
        records
            .last()
            .map(|record| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(record.created_at)?,
                        id: record.id,
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    let mut items = Vec::with_capacity(records.len());
    for record in &records {
        items.push(decision_view(record)?);
    }
    Ok(CursorPage::new(items, next_cursor))
}

fn action_from_contract(kind: DesignDecisionKind) -> DesignDecisionAction {
    match kind {
        DesignDecisionKind::ApproveBrief => DesignDecisionAction::ApproveBrief,
        DesignDecisionKind::ApproveVariant => DesignDecisionAction::ApproveVariant,
        DesignDecisionKind::RejectVariant => DesignDecisionAction::RejectVariant,
        DesignDecisionKind::RequestRevision => DesignDecisionAction::RequestRevision,
    }
}

/// The study is locked. The round and its original brief must still match at
/// decision, rebuild admission, worker claim and publication.
pub(crate) async fn ready_round_matches(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    round: Uuid,
) -> Result<bool, QueueError> {
    if study.active_round_id != Some(round)
        || !matches!(
            study.state,
            DesignStudyState::VariantsReady | DesignStudyState::Approved
        )
    {
        return Ok(false);
    }
    let current: Option<bool> = sqlx::query_scalar(
        "SELECT id=$2 AND state='ready' AND brief_snapshot IS NOT DISTINCT FROM $3
         FROM design_rounds WHERE study_id=$1 ORDER BY round_number DESC,id DESC LIMIT 1 FOR SHARE",
    )
    .bind(study.id)
    .bind(round)
    .bind(study.brief.as_deref())
    .fetch_optional(tx.as_mut())
    .await?;
    Ok(current == Some(true))
}

async fn check_decision_round(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    variant: &VariantRecord,
) -> ApiResult<()> {
    if !ready_round_matches(tx, study, variant.round_id)
        .await
        .map_err(map_queue_error)?
    {
        return Err(conflict_error(
            "The preview does not belong to the current brief and round.",
        ));
    }
    Ok(())
}

/// Records one human-only design decision transactionally and applies study/variant state.
#[allow(clippy::too_many_lines)]
pub(crate) async fn record_decision(
    write: &DesignWrite<'_>,
    decision_actor: &DesignDecisionActor,
    study_id: Uuid,
    request: &CreateDesignDecisionRequest,
    if_match: Option<u64>,
    path_variant_id: Option<Uuid>,
) -> ApiResult<DecisionSubmitOutcome> {
    request.validate().map_err(bounded_validation_issues)?;
    authorize_design_decision(decision_actor).map_err(design_rule_error)?;
    let action = action_from_contract(request.decision);
    let variant_id = path_variant_id.or_else(|| request.variant_id.map(DesignVariantId::as_uuid));
    validate_decision_feedback(
        request.feedback.as_deref(),
        action == DesignDecisionAction::RequestRevision,
    )
    .map_err(design_rule_error)?;
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, mut inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    if matches!(
        action,
        DesignDecisionAction::ApproveBrief | DesignDecisionAction::ApproveVariant
    ) {
        super::generation::authorize_render_source(&mut tx, actor, &study, &mut inspection, now)
            .await?;
    }
    if manual_render_active(&mut tx, study_id).await? {
        return Err(conflict_error(
            "A render or preview rebuild is in progress.",
        ));
    }

    let variant = match variant_id {
        Some(id) => Some(
            load_variant_in_tx(&mut tx, study_id, id, true)
                .await?
                .ok_or_else(ApiError::not_found)?,
        ),
        None => None,
    };
    if matches!(
        action,
        DesignDecisionAction::ApproveVariant | DesignDecisionAction::RejectVariant
    ) && variant.is_none()
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/variant_id",
            "required",
            "Variant decisions require variant_id.",
        )]));
    }
    if action == DesignDecisionAction::ApproveBrief {
        if let Some(brief) = study.brief.as_deref() {
            if brief.trim().is_empty() {
                return Err(design_rule_error(
                    atrium_core::design::DesignRuleError::BriefRequired,
                ));
            }
        } else {
            return Err(design_rule_error(
                atrium_core::design::DesignRuleError::BriefRequired,
            ));
        }
        // A worker can already own the generation row and be waiting for
        // this study. Take the reverse lock with NOWAIT. Do not revive an
        // older generation by rewriting its study_revision on approval.
        if let Some(job) = super::generation::active_generation_job_in_tx(&mut tx, study_id).await?
            && !super::generation::generation_job_matches_study(&job, &study)
        {
            return Err(conflict_error(
                "The generation no longer matches the brief.",
            ));
        }
    }
    if let Some(variant) = &variant {
        check_decision_round(&mut tx, &study, variant).await?;
    }
    let feedback_clean = request
        .feedback
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| sanitize_design_text(text, MAX_FEEDBACK_CHARS));
    let preconditions = json!({
        "expected_revision": request.expected_revision,
        "if_match": if_match,
        "expected_variant_revision": request.expected_variant_revision,
    });
    // Duplicate human variant approval is idempotent: return the existing decision and the
    // already-created implementation handoff task without creating another task/command.
    if action == DesignDecisionAction::ApproveVariant
        && study.state == DesignStudyState::Approved
        && let Some(selected) = study.selected_variant_id
        && let Some(variant_record) = variant.as_ref()
        && selected == variant_record.id
        && variant_record.state == atrium_core::design::DesignVariantState::Approved
    {
        let sql = format!(
            "SELECT {DECISION_SELECT} FROM design_decisions \
             WHERE study_id = $1 AND variant_id = $2 AND decision = 'approve_variant' \
             ORDER BY created_at DESC, id DESC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(study_id)
            .bind(variant_record.id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let Some(row) = row else {
            return Err(conflict_error(
                "Approved variant decision not found for the selected variant.",
            ));
        };
        let existing_decision = map_decision_row(&row)?;
        if existing_decision.actor_account_id != actor.account_id
            || existing_decision.actor_token_id
                != actor
                    .principal
                    .token_id
                    .map(atrium_contracts::ids::PatId::as_uuid)
            || existing_decision.feedback != feedback_clean
            || existing_decision.round_id != Some(variant_record.round_id)
        {
            return Err(conflict_error("This variant was already approved."));
        }
        let snapshot = &existing_decision.policy_snapshot;
        if let Some(original) = snapshot.get("preconditions") {
            if original != &preconditions
                || snapshot.get("study_revision").and_then(Value::as_u64)
                    != study.revision.checked_sub(1)
                || snapshot.get("variant_revision").and_then(Value::as_u64)
                    != variant_record.revision.checked_sub(1)
            {
                return Err(revision_conflict_error(study.revision));
            }
        } else {
            if request.expected_revision.is_some()
                || if_match.is_some()
                || request.expected_variant_revision.is_some()
                || variant_record.revision != 2
            {
                return Err(revision_conflict_error(study.revision));
            }
            crate::api::access::authorize_project_conn(
                tx.as_mut(),
                actor,
                project_id,
                Capability::DesignRead,
                &["design:read"],
            )
            .await?;
        }
        // Use the same project-scoped, live task link as the decision history.
        // A handoff by study alone can point at a different decision or task.
        let response = DesignDecisionResponse {
            decision: decision_view(&existing_decision)?,
            study: study_view(&study)?,
            variant: Some(variant_view(variant_record)?),
            implementation_task_id: existing_decision
                .implementation_task_id
                .map(TaskId::from_uuid),
        };
        write.commit(tx, inspection).await?;
        return Ok(DecisionSubmitOutcome {
            response,
            study_revision: study.revision,
        });
    }
    check_expected_revision(request.expected_revision, if_match, study.revision)?;
    let other_ready: usize = if let Some(variant) = &variant {
        if request.expected_variant_revision.unwrap_or(1) != variant.revision {
            return Err(revision_conflict_error(variant.revision));
        }
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM design_variants \
             WHERE study_id = $1 AND round_id = $2 AND state = 'ready' AND id <> $3",
        )
        .bind(study_id)
        .bind(variant.round_id)
        .bind(variant.id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        usize::try_from(count).unwrap_or(0)
    } else {
        0
    };
    let outcome = evaluate_decision(
        study.state,
        variant.as_ref().map(|record| record.state),
        action,
        other_ready,
        feedback_clean.as_deref(),
    )
    .map_err(design_rule_error)?;

    let round_id = variant
        .as_ref()
        .map(|record| record.round_id)
        .or(study.active_round_id);
    let decision_id = Uuid::now_v7();
    let mut snapshot = Map::new();
    snapshot.insert("policy".to_owned(), json!("human_only_v1"));
    snapshot.insert("human_only".to_owned(), json!(true));
    snapshot.insert("credential".to_owned(), json!(decision_actor.kind.as_str()));
    snapshot.insert("decision".to_owned(), json!(action.as_str()));
    snapshot.insert("verdict".to_owned(), json!(action.verdict()));
    snapshot.insert("account_id".to_owned(), json!(actor.account_id.to_string()));
    snapshot.insert("study_revision".to_owned(), json!(study.revision));
    snapshot.insert("preconditions".to_owned(), preconditions);
    if let Some(variant) = &variant {
        snapshot.insert("variant_revision".to_owned(), json!(variant.revision));
    }
    if let Some(token_id) = actor.principal.token_id {
        snapshot.insert("token_id".to_owned(), json!(token_id.as_uuid().to_string()));
    }
    if decision_actor.kind == atrium_core::design::DesignActorKind::HumanPat {
        snapshot.insert("scope".to_owned(), json!("design:decide"));
    }

    let insert_decision = format!(
        "INSERT INTO design_decisions \
         (id, project_id, study_id, round_id, variant_id, decision, verdict, actor_kind, \
          actor_account_id, actor_token_id, feedback, policy_snapshot, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'user', $8, $9, $10, $11, $12) \
         RETURNING {DECISION_SELECT}"
    );
    let decision_row = sqlx::query(sqlx::AssertSqlSafe(insert_decision))
        .bind(decision_id)
        .bind(project_id)
        .bind(study_id)
        .bind(round_id)
        .bind(variant_id)
        .bind(action.as_str())
        .bind(action.verdict())
        .bind(actor.account_id)
        .bind(
            actor
                .principal
                .token_id
                .map(atrium_contracts::ids::PatId::as_uuid),
        )
        .bind(feedback_clean.as_deref())
        .bind(Json(Value::Object(snapshot)))
        .bind(now)
        .fetch_one(tx.as_mut())
        .await;
    let decision_row = match decision_row {
        Ok(row) => row,
        Err(error) if is_unique(&error) => {
            return Err(conflict_error(
                "Decision conflicts with an existing decision.",
            ));
        }
        Err(error) => return Err(database_error(&error)),
    };
    let mut decision_record = map_decision_row(&decision_row)?;

    let mut new_round_id: Option<Uuid> = None;
    let mut brief_rejected = false;
    match action {
        DesignDecisionAction::ApproveBrief => {
            let brief = study.brief.clone().unwrap_or_default();
            let sql = format!(
                "UPDATE design_studies SET state = 'brief_approved', status = 'brief_ready', \
                 brief_approved_by = $1, brief_approved_at = $2, revision = revision + 1, \
                 updated_at = $2 WHERE id = $3 AND project_id = $4 AND revision = $5 \
                 RETURNING {STUDY_SELECT}"
            );
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(actor.account_id)
                .bind(now)
                .bind(study_id)
                .bind(project_id)
                .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?
                .ok_or_else(|| revision_conflict_error(study.revision))?;
            sqlx::query(
                "UPDATE design_generation_jobs SET study_revision = \
                 (SELECT revision FROM design_studies WHERE id = $1), updated_at = $2 \
                 WHERE study_id = $1 AND state IN ('queued', 'running') AND id = $3",
            )
            .bind(study_id)
            .bind(now)
            .bind(study.generation_job_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            if let Some(round) = latest_round_in_tx(&mut tx, study_id, true).await? {
                let round_state = match round.state {
                    atrium_core::design::DesignRoundState::Draft
                    | atrium_core::design::DesignRoundState::BriefReady
                    | atrium_core::design::DesignRoundState::Failed => "brief_ready",
                    other => other.as_str(),
                };
                sqlx::query(
                    "UPDATE design_rounds SET brief_snapshot = $1, state = $2, updated_at = $3 \
                     WHERE id = $4 AND study_id = $5",
                )
                .bind(&brief)
                .bind(round_state)
                .bind(now)
                .bind(round.id)
                .bind(study_id)
                .execute(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
            }
        }
        DesignDecisionAction::ApproveVariant => {
            let variant = variant.as_ref().ok_or_else(ApiError::internal_error)?;
            let sql = format!(
                "UPDATE design_studies SET state = 'approved', status = 'approved', \
                 selected_variant_id = $1, revision = revision + 1, updated_at = $2 \
                 WHERE id = $3 AND project_id = $4 AND revision = $5 \
                 RETURNING {STUDY_SELECT}"
            );
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(variant.id)
                .bind(now)
                .bind(study_id)
                .bind(project_id)
                .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?
                .ok_or_else(|| revision_conflict_error(study.revision))?;
            sqlx::query(
                "UPDATE design_variants SET state = 'approved', status = 'approved', \
                 revision = revision + 1, updated_at = $1 \
                 WHERE id = $2 AND study_id = $3",
            )
            .bind(now)
            .bind(variant.id)
            .bind(study_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            sqlx::query(
                "UPDATE design_variants SET state = 'superseded', status = 'rejected', \
                 revision = revision + 1, updated_at = $1 \
                 WHERE study_id = $2 AND state = 'ready' AND id <> $3 AND round_id = $4",
            )
            .bind(now)
            .bind(study_id)
            .bind(variant.id)
            .bind(variant.round_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            set_brief_link_variant_in_tx(&mut tx, study_id, variant.id, now).await?;
        }
        DesignDecisionAction::RejectVariant => {
            let variant = variant.as_ref().ok_or_else(ApiError::internal_error)?;
            let next_state = outcome.study_state;
            let sql = format!(
                "UPDATE design_studies SET state = $1, status = $2, revision = revision + 1, \
                 updated_at = $3 WHERE id = $4 AND project_id = $5 AND revision = $6 \
                 RETURNING {STUDY_SELECT}"
            );
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(next_state.as_str())
                .bind(legacy_status_label(next_state))
                .bind(now)
                .bind(study_id)
                .bind(project_id)
                .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?
                .ok_or_else(|| revision_conflict_error(study.revision))?;
            sqlx::query(
                "UPDATE design_variants SET state = 'rejected', status = 'rejected', \
                 revision = revision + 1, updated_at = $1 WHERE id = $2 AND study_id = $3",
            )
            .bind(now)
            .bind(variant.id)
            .bind(study_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        }
        DesignDecisionAction::RequestRevision => {
            if outcome.creates_next_round {
                let _ = crate::design::generation::cancel_active_generation_in_tx(
                    &mut tx,
                    study_id,
                    actor.queue_actor(),
                    now,
                )
                .await?;
                if study.state == DesignStudyState::Generating {
                    let _ = cancel_active_auto_generation_in_tx(&mut tx, study_id, now).await?;
                }
                let previous_round = latest_round_in_tx(&mut tx, study_id, true).await?;
                let next_number = previous_round
                    .as_ref()
                    .map_or(1, |round| round.round_number.saturating_add(1));
                if let Some(previous) = &previous_round {
                    sqlx::query(
                        "UPDATE design_rounds SET state = 'superseded', updated_at = $1 \
                         WHERE id = $2 AND study_id = $3 AND state <> 'superseded'",
                    )
                    .bind(now)
                    .bind(previous.id)
                    .bind(study_id)
                    .execute(tx.as_mut())
                    .await
                    .map_err(|error| database_error(&error))?;
                }
                sqlx::query(
                    "UPDATE design_variants SET state = 'superseded', status = 'rejected', \
                     revision = revision + 1, updated_at = $1 \
                     WHERE study_id = $2 AND state IN ('pending', 'ready')",
                )
                .bind(now)
                .bind(study_id)
                .execute(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
                let brief = study.brief.clone().unwrap_or_default();
                let adapter = previous_round.as_ref().map_or_else(
                    || json!("static-html"),
                    |round| {
                        serde_json::to_value(round.adapter).unwrap_or_else(|_| json!("static-html"))
                    },
                );
                let adapter_name = match adapter.as_str() {
                    Some(value) => value.to_owned(),
                    None => "static-html".to_owned(),
                };
                let adapter_config = previous_round.as_ref().map_or_else(
                    || json!({}),
                    |round| Value::Object(round.adapter_config.clone()),
                );
                let source_ref = previous_round
                    .as_ref()
                    .and_then(|round| round.source_ref.clone());
                let source_commit = previous_round
                    .as_ref()
                    .and_then(|round| round.source_commit.clone());
                let round_state = if study.brief_approved_by.is_some() && !brief.trim().is_empty() {
                    "brief_ready"
                } else {
                    "draft"
                };
                new_round_id = Some(Uuid::now_v7());
                let insert_round = format!(
                    "INSERT INTO design_rounds \
                     (id, study_id, round_number, previous_round_id, brief_snapshot, adapter, \
                      adapter_config, source_ref, source_commit, state, created_by, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12) \
                     RETURNING {ROUND_SELECT}"
                );
                sqlx::query(sqlx::AssertSqlSafe(insert_round))
                    .bind(new_round_id)
                    .bind(study_id)
                    .bind(i32::try_from(next_number).unwrap_or(i32::MAX))
                    .bind(previous_round.as_ref().map(|round| round.id))
                    .bind(&brief)
                    .bind(adapter_name)
                    .bind(Json(adapter_config))
                    .bind(source_ref.as_deref())
                    .bind(source_commit.as_deref())
                    .bind(round_state)
                    .bind(actor.account_id)
                    .bind(now)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(|error| database_error(&error))?;
                let sql = format!(
                    "UPDATE design_studies SET state = 'revision_requested', \
                     status = 'brief_ready', selected_variant_id = NULL, \
                     revision = revision + 1, updated_at = $1 \
                     WHERE id = $2 AND project_id = $3 AND revision = $4 \
                     RETURNING {STUDY_SELECT}"
                );
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(now)
                    .bind(study_id)
                    .bind(project_id)
                    .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(|error| database_error(&error))?
                    .ok_or_else(|| revision_conflict_error(study.revision))?;
                clear_brief_link_variant_in_tx(&mut tx, study_id, now).await?;
            } else {
                brief_rejected = true;
                let sql = format!(
                    "UPDATE design_studies SET state = 'draft', status = 'draft', \
                     brief_approved_by = NULL, brief_approved_at = NULL, \
                     revision = revision + 1, updated_at = $1 \
                     WHERE id = $2 AND project_id = $3 AND revision = $4 \
                     RETURNING {STUDY_SELECT}"
                );
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(now)
                    .bind(study_id)
                    .bind(project_id)
                    .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(|error| database_error(&error))?
                    .ok_or_else(|| revision_conflict_error(study.revision))?;
            }
        }
    }
    let updated_study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let updated_variant = match variant_id {
        Some(id) => load_variant_in_tx(&mut tx, study_id, id, false).await?,
        None => None,
    };

    // A human decision creates one implementation task. Missing evidence and
    // submission approval are independent reasons to leave it in Backlog.
    let mut implementation_task_id: Option<Uuid> = None;
    if action == DesignDecisionAction::ApproveVariant {
        let variant_record = updated_variant
            .as_ref()
            .ok_or_else(ApiError::internal_error)?;
        let variant_uuid = variant_id.ok_or_else(ApiError::internal_error)?;
        let handoff_request = CreateDesignHandoffRequest::default();
        let handoff_response = ensure_handoff_in_tx(
            &mut tx,
            &mut inspection,
            write,
            &updated_study,
            variant_record,
            variant_uuid,
            &decision_record,
            &handoff_request,
            None,
            now,
        )
        .await?;
        implementation_task_id = Some(handoff_response.handoff.implementation_task_id.as_uuid());
        decision_record = load_decision_in_tx(&mut tx, study_id, decision_record.id)
            .await?
            .ok_or_else(ApiError::internal_error)?;
    }

    let decision_payload = serde_json::to_value(DesignDecisionEventPayload {
        decision_id: DesignDecisionId::from_uuid(decision_record.id),
        study_id: DesignStudyId::from_uuid(study_id),
        variant_id: variant_id.map(DesignVariantId::from_uuid),
        decision: request.decision,
        implementation_task_id: implementation_task_id.map(TaskId::from_uuid),
    })
    .map_err(|error| internal_error("decision event encoding failed", &error))?;
    let decision_event = NewEvent::new(
        "design.decision_recorded",
        Some(project_id),
        actor.queue_actor(),
        decision_payload,
        now,
    )
    .with_links(updated_study.task_id, None, None)
    .with_resource("design_decision", decision_record.id.to_string(), None);
    append_event_in_tx(&mut tx, &decision_event)
        .await
        .map_err(map_queue_error)?;

    let (event_type, audit_action, mut payload) = match action {
        DesignDecisionAction::ApproveBrief => (
            "design.brief_approved",
            "design.brief.approved",
            json!({
                "decision_id": decision_id,
                "study_id": study_id,
                "round_id": round_id,
                "state": updated_study.state.as_str(),
                "revision": updated_study.revision,
            }),
        ),
        DesignDecisionAction::ApproveVariant => (
            "design.variant_decided",
            "design.variant.approved",
            json!({
                "decision_id": decision_id,
                "study_id": study_id,
                "variant_id": variant_id,
                "decision": "approve_variant",
                "implementation_task_id": implementation_task_id,
                "state": updated_study.state.as_str(),
                "revision": updated_study.revision,
            }),
        ),
        DesignDecisionAction::RejectVariant => (
            "design.variant_decided",
            "design.variant.rejected",
            json!({
                "decision_id": decision_id,
                "study_id": study_id,
                "variant_id": variant_id,
                "decision": "reject_variant",
                "state": updated_study.state.as_str(),
                "revision": updated_study.revision,
            }),
        ),
        DesignDecisionAction::RequestRevision => {
            if brief_rejected {
                (
                    "design.brief_rejected",
                    "design.brief.rejected",
                    json!({
                        "decision_id": decision_id,
                        "study_id": study_id,
                        "state": updated_study.state.as_str(),
                        "revision": updated_study.revision,
                    }),
                )
            } else {
                (
                    "design.revision_requested",
                    "design.revision.requested",
                    json!({
                        "decision_id": decision_id,
                        "study_id": study_id,
                        "previous_round_id": round_id,
                        "round_id": new_round_id,
                        "state": updated_study.state.as_str(),
                        "revision": updated_study.revision,
                    }),
                )
            }
        }
    };
    if let Some(object) = payload.as_object_mut() {
        object.insert("decision".to_owned(), json!(action.as_str()));
    }
    let specific_event = NewEvent::new(
        event_type,
        Some(project_id),
        actor.queue_actor(),
        payload.clone(),
        now,
    )
    .with_links(updated_study.task_id, None, None)
    .with_resource(
        if variant_id.is_some() {
            "design_variant"
        } else {
            "design_study"
        },
        variant_id.unwrap_or(study_id).to_string(),
        Some(updated_study.revision),
    );
    append_event_in_tx(&mut tx, &specific_event)
        .await
        .map_err(map_queue_error)?;
    audit(
        &mut tx,
        context,
        actor,
        audit_action,
        project_id,
        "design_decision",
        decision_id,
        json!({
            "decision_id": decision_id,
            "study_id": study_id,
            "round_id": round_id,
            "variant_id": variant_id,
            "decision": action.as_str(),
            "state": updated_study.state.as_str(),
            "revision": updated_study.revision,
        }),
    )
    .await?;
    if matches!(
        action,
        DesignDecisionAction::ApproveBrief | DesignDecisionAction::ApproveVariant
    ) {
        let variant_label = updated_variant
            .as_ref()
            .map(|variant| format!("{} ({})", variant.name.trim(), variant.variant_key.trim()));
        crate::knowledge::learning::propose_design_learning_in_tx(
            &mut tx,
            project_id,
            updated_study.task_id,
            decision_id,
            action.as_str(),
            &updated_study.title,
            updated_study.brief.as_deref(),
            variant_label.as_deref(),
            feedback_clean.as_deref(),
            actor.account_id,
            now,
        )
        .await
        .map_err(map_queue_error)?;
    }
    let variant_view = updated_variant.as_ref().map(variant_view).transpose()?;
    let study_detail = study_view(&updated_study)?;
    let decision_detail = decision_view(&decision_record)?;
    write.commit(tx, inspection).await?;
    let revision = updated_study.revision;
    Ok(DecisionSubmitOutcome {
        response: DesignDecisionResponse {
            decision: decision_detail,
            study: study_detail,
            variant: variant_view,
            implementation_task_id: implementation_task_id.map(TaskId::from_uuid),
        },
        study_revision: revision,
    })
}

pub(crate) fn render_limits_within_caps(
    limits: &RenderLimits,
    wall_cap_ms: u64,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let checks = [
        (
            "/limits/wall_timeout_ms",
            limits.wall_timeout_ms,
            wall_cap_ms,
        ),
        (
            "/limits/cpu_seconds",
            limits.cpu_seconds,
            SERVER_RENDER_CAPS.cpu_seconds,
        ),
        (
            "/limits/memory_bytes",
            limits.memory_bytes,
            SERVER_RENDER_CAPS.memory_bytes,
        ),
        (
            "/limits/address_space_bytes",
            limits.address_space_bytes,
            SERVER_RENDER_CAPS.address_space_bytes,
        ),
        (
            "/limits/max_artifacts",
            limits.max_artifacts,
            SERVER_RENDER_CAPS.max_artifacts,
        ),
        (
            "/limits/max_artifact_bytes",
            limits.max_artifact_bytes,
            SERVER_RENDER_CAPS.max_artifact_bytes,
        ),
        (
            "/limits/max_total_artifact_bytes",
            limits.max_total_artifact_bytes,
            SERVER_RENDER_CAPS.max_total_artifact_bytes,
        ),
        (
            "/limits/max_output_bytes",
            limits.max_output_bytes,
            SERVER_RENDER_CAPS.max_output_bytes,
        ),
    ];
    for (path, value, cap) in checks {
        if value > cap {
            issues.push(ValidationIssue::body(
                path,
                "out_of_range",
                format!("Must not exceed server cap {cap}."),
            ));
        }
    }
    issues
}

/// Both design queues measure the bytes in PostgreSQL's JSONB representation.
/// Compact JSON can omit thousands of spaces that the storage constraint counts.
pub(crate) async fn fits_command_storage<T: serde::Serialize + Sync>(
    tx: &mut Transaction<'_, Postgres>,
    payload: &T,
) -> Result<bool, sqlx::Error> {
    let bytes: i32 = sqlx::query_scalar("SELECT octet_length($1::jsonb::text)")
        .bind(Json(payload))
        .fetch_one(tx.as_mut())
        .await?;
    Ok(usize::try_from(bytes).is_ok_and(|size| size <= crate::queue::model::MAX_PAYLOAD_BYTES))
}

#[allow(clippy::too_many_arguments)]
async fn build_render_payload(
    tx: &mut Transaction<'_, Postgres>,
    request_id: Uuid,
    adapter: RendererAdapter,
    adapter_config: &Metadata,
    source_commit: Option<&str>,
    source_ref: Option<&str>,
    variants: &[atrium_contracts::renderer::RenderVariantRequest],
    limits: &RenderLimits,
    output_prefix: &str,
) -> ApiResult<DesignRenderCommandPayload> {
    let payload = DesignRenderCommandPayload {
        request_id: Some(RenderRequestId::from_uuid(request_id)),
        adapter,
        source_commit: source_commit.map(str::to_owned),
        source_ref: source_ref.map(str::to_owned),
        adapter_config: adapter_config.clone(),
        variants: variants.to_vec(),
        limits: limits.clone(),
        output_prefix: output_prefix.to_owned(),
    };
    if let Err(issues) = payload.validate() {
        return Err(body_validation_failed(issues));
    }
    if !fits_command_storage(tx, &payload)
        .await
        .map_err(|error| database_error(&error))?
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "",
            "too_long",
            "Render command payload exceeds 64 KiB.",
        )]));
    }
    Ok(payload)
}

pub(crate) fn render_plan_hash(payload: &DesignRenderCommandPayload) -> ApiResult<String> {
    let mut plan_payload = payload.clone();
    plan_payload.request_id = None;
    let value = serde_json::to_value(&plan_payload)
        .map_err(|error| internal_error("render plan encoding failed", &error))?;
    let bytes = serde_json::to_vec(&value)
        .map_err(|error| internal_error("render plan encoding failed", &error))?;
    Ok(sha256_hex(&bytes))
}

/// Reconstruct only from the durable job. A queued command must independently
/// match it, including the request ID (excluded from the plan hash).
pub(crate) fn checked_render_plan(
    job: &super::model::RenderJobRecord,
) -> Option<&DesignRenderCommandPayload> {
    let plan = job.payload.as_ref()?;
    (plan.validate().is_ok()
        && render_limits_within_caps(&plan.limits, SERVER_RENDER_CAPS.wall_timeout_ms).is_empty()
        && render_plan_hash(plan).ok()? == job.plan_hash)
        .then_some(plan)
}

async fn enqueue_design_render_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
    idempotency_key: &str,
    payload: &DesignRenderCommandPayload,
    now: OffsetDateTime,
) -> ApiResult<Uuid> {
    let command_id = Uuid::now_v7();
    let payload_value = serde_json::to_value(payload)
        .map_err(|error| internal_error("render payload encoding failed", &error))?;
    let insert = "INSERT INTO worker_commands \
         (id, project_id, task_id, run_id, kind, status, idempotency_key, payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, NULL, 'design.render', 'queued', $4, $5, 0, $6, $6)";
    let result = sqlx::query(insert)
        .bind(command_id)
        .bind(project_id)
        .bind(task_id)
        .bind(idempotency_key)
        .bind(Json(payload_value))
        .bind(now)
        .execute(tx.as_mut())
        .await;
    match result {
        Ok(_) => Ok(command_id),
        Err(error) if is_unique(&error) => Err(conflict_error(
            "Render command already exists for this attempt.",
        )),
        Err(error) => Err(database_error(&error)),
    }
}

// The parent study is locked. A worker first locks the command and job, then
// the same study. Read the committed snapshot for a replay without waiting on
// that worker or locking an unrelated study's job on a key collision.
async fn load_job_by_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    idempotency_key: &str,
) -> ApiResult<Option<crate::design::model::RenderJobRecord>> {
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs \
         WHERE idempotency_key = $1 AND project_id = $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(idempotency_key)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_job_row).transpose()
}

async fn active_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
) -> ApiResult<Option<crate::design::model::RenderJobRecord>> {
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs \
         WHERE study_id = $1 AND state IN ('queued', 'running') \
         ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_job_row).transpose()
}

pub(super) async fn manual_render_active(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
) -> ApiResult<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM design_render_jobs
        WHERE study_id=$1 AND NOT auto_generated AND state IN ('queued','running'))",
    )
    .bind(study_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))
}

async fn validate_render_retry(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    job: &crate::design::model::RenderJobRecord,
) -> ApiResult<u32> {
    let failures = job
        .infrastructure_attempts
        .saturating_add(job.task_attempts);
    if job.auto_generated
        || job.task_id != study.task_id
        || study.state != DesignStudyState::BriefApproved
        || study.active_round_id != Some(job.round_id)
        || study.brief_approved_at.is_none()
        || study.brief_approved_by.is_none()
        || failures == 0
        || job.attempt > failures
        || job.revision_after_failures() != Some(study.revision)
    {
        return Err(conflict_error(
            "This render is no longer current. Request a new render.",
        ));
    }
    let current: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM design_rounds r WHERE r.id=$1 AND r.study_id=$2
          AND r.state='failed' AND r.brief_snapshot=$3)
          AND NOT EXISTS(SELECT FROM design_generation_jobs WHERE study_id=$2 AND state IN ('queued','running'))
          AND NOT EXISTS(SELECT FROM design_render_jobs WHERE study_id=$2 AND state IN ('queued','running'))
          AND NOT EXISTS(SELECT FROM preview_rebuild_jobs WHERE design_render_job_id=$4)"
    )
    .bind(job.round_id)
    .bind(study.id)
    .bind(study.brief.as_deref())
    .bind(job.id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if !current {
        return Err(conflict_error(
            "The original render round is no longer available for retry.",
        ));
    }
    Ok(failures.saturating_add(1))
}

async fn requeue_failed_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    job: &crate::design::model::RenderJobRecord,
    actor: &Actor<'_>,
    now: OffsetDateTime,
) -> ApiResult<(crate::design::model::RenderJobRecord, Uuid)> {
    can_retry_render_job(
        job.state,
        job.failure_class,
        job.retryable,
        job.infrastructure_attempts,
        MAX_RENDER_INFRA_ATTEMPTS,
        job.task_attempts,
        MAX_RENDER_TASK_ATTEMPTS,
    )
    .map_err(design_rule_error)?;
    let next_attempt = validate_render_retry(tx, study, job).await?;
    let payload = checked_render_plan(job)
        .ok_or_else(|| conflict_error("The saved render plan is invalid. Request a new render."))?;
    if !fits_command_storage(tx, payload)
        .await
        .map_err(|error| database_error(&error))?
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "",
            "too_long",
            "Render command payload exceeds 64 KiB.",
        )]));
    }
    let command_key = format!("design.render:{}:attempt:{next_attempt}", job.id);
    let command_id = enqueue_design_render_command_in_tx(
        tx,
        job.project_id,
        job.task_id,
        &command_key,
        payload,
        now,
    )
    .await?;
    let update_job_sql = format!(
        "UPDATE design_render_jobs SET state = 'queued', command_id = $1, attempt = $2, \
         failure_class = NULL, failure_code = NULL, failure_message = NULL, retryable = false, \
         started_at = NULL, finished_at = NULL, updated_at = $3 \
         WHERE id = $4 AND state = 'failed' \
         RETURNING {JOB_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update_job_sql))
        .bind(command_id)
        .bind(i32::try_from(next_attempt).unwrap_or(i32::MAX))
        .bind(now)
        .bind(job.id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| conflict_error("Render job state changed concurrently."))?;
    let updated_job = map_job_row(&row)?;
    sqlx::query(
        "UPDATE design_rounds SET state = 'render_requested', updated_at = $1 \
         WHERE id = $2 AND study_id = $3",
    )
    .bind(now)
    .bind(job.round_id)
    .bind(study.id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let study_row = sqlx::query(
        "UPDATE design_studies SET state = 'rendering', status = 'rendering', \
         revision = revision + 1, updated_at = $1 \
         WHERE id = $2 AND project_id = $3 RETURNING id",
    )
    .bind(now)
    .bind(study.id)
    .bind(study.project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::internal_error)?;
    let _ = study_row;
    let payload_event = serde_json::to_value(DesignRenderJobEventPayload {
        job_id: DesignRenderJobId::from_uuid(updated_job.id),
        study_id: DesignStudyId::from_uuid(study.id),
        round_id: DesignRoundId::from_uuid(job.round_id),
        command_id: Some(CommandId::from_uuid(command_id)),
        state: atrium_contracts::design::DesignRenderJobState::Queued,
        failure_code: None,
        failure_class: None,
    })
    .map_err(|error| internal_error("render event encoding failed", &error))?;
    let event = NewEvent::new(
        "design.round_render_requested",
        Some(study.project_id),
        actor.queue_actor(),
        payload_event,
        now,
    )
    .with_links(study.task_id, None, None)
    .with_resource("design_render_job", job.id.to_string(), None);
    append_event_in_tx(tx, &event)
        .await
        .map_err(map_queue_error)?;
    Ok((updated_job, command_id))
}

/// Requests a design render (idempotent per plan/idempotency key; one active job per study).
#[allow(clippy::too_many_lines)]
pub(crate) async fn request_render(
    write: &DesignWrite<'_>,
    study_id: Uuid,
    request: &RequestDesignRenderRequest,
    idempotency_key: Option<&str>,
    if_match: Option<u64>,
) -> ApiResult<RequestDesignRenderResponse> {
    request.validate().map_err(bounded_validation_issues)?;
    let limits = request
        .limits
        .clone()
        .unwrap_or_else(|| SERVER_RENDER_CAPS.clone());
    let limit_issues = render_limits_within_caps(&limits, SERVER_RENDER_CAPS.wall_timeout_ms);
    if !limit_issues.is_empty() {
        return Err(body_validation_failed(limit_issues));
    }
    if let Some(key) = idempotency_key
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "too_long",
            "Idempotency-Key must be 1..=300 characters.",
        )]));
    }
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, mut inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    super::generation::authorize_render_source(&mut tx, actor, &study, &mut inspection, now)
        .await?;
    let fingerprint = sha256_hex(
        &serde_json::to_vec(&(request, if_match))
            .map_err(|error| internal_error("render request encoding failed", &error))?,
    );
    // An explicit key can outlive its round. Recreate any derived output path
    // from that job, so a replay still identifies the original plan.
    let explicit_job = if let Some(key) = idempotency_key {
        load_job_by_key_in_tx(&mut tx, project_id, key.trim()).await?
    } else {
        None
    };
    let output_prefix = match request.output_prefix.as_deref() {
        Some(prefix) => prefix.trim().to_owned(),
        None => match explicit_job
            .as_ref()
            .map(|job| job.round_id)
            .or(study.active_round_id)
        {
            Some(round_id) => format!("design/{study_id}/{round_id}"),
            None => format!("design/{study_id}"),
        },
    };
    let request_id = Uuid::now_v7();
    let payload = build_render_payload(
        &mut tx,
        request_id,
        request.adapter,
        &request.adapter_config,
        request.source_commit.as_deref(),
        request.source_ref.as_deref(),
        &request.variants,
        &limits,
        &output_prefix,
    )
    .await?;
    let plan_hash = render_plan_hash(&payload)?;
    let key = idempotency_key.map(str::trim).map_or_else(
        || format!("design.render:{study_id}:{plan_hash}"),
        str::to_owned,
    );

    let existing = if idempotency_key.is_some() {
        explicit_job
    } else {
        load_job_by_key_in_tx(&mut tx, project_id, &key).await?
    };
    if let Some(existing) = existing {
        let matches_request = match &existing.request_hash {
            Some(hash) => hash == &fingerprint,
            None => request.expected_revision.is_none() && if_match.is_none(),
        };
        if existing.study_id != study_id
            || existing.plan_hash != plan_hash
            || existing.created_by != actor.account_id
            || !matches_request
            || existing.auto_generated
            || sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM preview_rebuild_jobs WHERE design_render_job_id=$1)",
            )
            .bind(existing.id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Idempotency key was reused with a different render plan.",
            ));
        }
        // Replaying a lost response must never submit a new attempt.
        // Only the explicit /retry endpoint may requeue a failed job.
        let acknowledged = existing
            .request_hash
            .as_ref()
            .and_then(|_| existing.study_revision.checked_add(1));
        super::retry::authorize_replay(
            &mut tx,
            actor,
            &study,
            super::retry::Job::Render(&existing),
            acknowledged,
        )
        .await?;
        let view = job_view(&existing)?;
        let study_view = study_view(&study)?;
        write.commit(tx, inspection).await?;
        return Ok(RequestDesignRenderResponse {
            job: view,
            study: study_view,
            replayed: true,
        });
    }

    check_expected_revision(request.expected_revision, if_match, study.revision)?;
    let latest_round = latest_round_in_tx(&mut tx, study_id, true).await?;
    let _ = crate::design::generation::cancel_active_generation_in_tx(
        &mut tx,
        study_id,
        actor.queue_actor(),
        now,
    )
    .await?;
    if let Some(active) = active_job_in_tx(&mut tx, study_id).await? {
        if active.auto_generated {
            let _ = cancel_active_auto_generation_in_tx(&mut tx, study_id, now).await?;
        } else {
            return Err(conflict_error(
                "A render or preview rebuild is still active.",
            ));
        }
    }
    can_request_render(
        study.state,
        study.brief.as_deref(),
        study.brief_approved_by.is_some() && study.brief_approved_at.is_some(),
        0,
        request.variants.len(),
    )
    .map_err(design_rule_error)?;
    let round = latest_round
        .as_ref()
        .ok_or_else(|| conflict_error("Study has no active round."))?;
    if matches!(
        round.state,
        atrium_core::design::DesignRoundState::Ready
            | atrium_core::design::DesignRoundState::Superseded
    ) {
        return Err(conflict_error(
            "Round cannot be rendered in its current state.",
        ));
    }
    let job_id = Uuid::now_v7();
    let variants_json = serde_json::to_value(&payload.variants)
        .map_err(|error| internal_error("render variants encoding failed", &error))?;
    let limits_json = serde_json::to_value(&payload.limits)
        .map_err(|error| internal_error("render limits encoding failed", &error))?;
    let insert_job = format!(
        "INSERT INTO design_render_jobs \
         (id, project_id, study_id, round_id, task_id, idempotency_key, plan_hash, request_id, \
          study_revision, adapter, adapter_config, source_commit, source_ref, variants, limits, \
          output_prefix, state, attempt, created_by, created_at, updated_at, request_hash) \
          VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                  'queued', 0, $17, $18, $18, $19) \
         RETURNING {JOB_SELECT}"
    );
    let job_row = sqlx::query(sqlx::AssertSqlSafe(insert_job))
        .bind(job_id)
        .bind(project_id)
        .bind(study_id)
        .bind(round.id)
        .bind(study.task_id)
        .bind(&key)
        .bind(&plan_hash)
        .bind(request_id)
        .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
        .bind(match request.adapter {
            RendererAdapter::StaticHtml => "static-html",
            RendererAdapter::PlaywrightWeb => "playwright-web",
            RendererAdapter::BlazorStatic => "blazor-static",
        })
        .bind(Json(Value::Object(payload.adapter_config.clone())))
        .bind(payload.source_commit.as_deref())
        .bind(payload.source_ref.as_deref())
        .bind(Json(variants_json))
        .bind(Json(limits_json))
        .bind(&output_prefix)
        .bind(actor.account_id)
        .bind(now)
        .bind(&fingerprint)
        .fetch_one(tx.as_mut())
        .await;
    let job_row = match job_row {
        Ok(row) => row,
        Err(error) if is_unique(&error) => {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Render job or command already exists.",
            ));
        }
        Err(error) => return Err(database_error(&error)),
    };
    let _job = map_job_row(&job_row)?;
    let command_key = format!("design.render:{job_id}:attempt:1");
    let command_id = enqueue_design_render_command_in_tx(
        &mut tx,
        project_id,
        study.task_id,
        &command_key,
        &payload,
        now,
    )
    .await?;
    sqlx::query("UPDATE design_render_jobs SET command_id = $1 WHERE id = $2")
        .bind(command_id)
        .bind(job_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE design_rounds SET adapter = $1, adapter_config = $2, source_commit = $3, \
         source_ref = $4, brief_snapshot = $5, state = 'render_requested', updated_at = $6 \
         WHERE id = $7 AND study_id = $8",
    )
    .bind(match request.adapter {
        RendererAdapter::StaticHtml => "static-html",
        RendererAdapter::PlaywrightWeb => "playwright-web",
        RendererAdapter::BlazorStatic => "blazor-static",
    })
    .bind(Json(Value::Object(payload.adapter_config.clone())))
    .bind(payload.source_commit.as_deref())
    .bind(payload.source_ref.as_deref())
    .bind(study.brief.as_deref().unwrap_or_default())
    .bind(now)
    .bind(round.id)
    .bind(study_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let study_row = sqlx::query(
        "UPDATE design_studies SET state = 'rendering', status = 'rendering', \
         revision = revision + 1, updated_at = $1 \
         WHERE id = $2 AND project_id = $3 AND revision = $4 \
         RETURNING id",
    )
    .bind(now)
    .bind(study_id)
    .bind(project_id)
    .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(|| revision_conflict_error(study.revision))?;
    let _ = study_row;
    let updated_job = load_job_in_tx(&mut tx, project_id, study_id, job_id, false)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let updated_study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let event_payload = serde_json::to_value(DesignRenderJobEventPayload {
        job_id: DesignRenderJobId::from_uuid(job_id),
        study_id: DesignStudyId::from_uuid(study_id),
        round_id: DesignRoundId::from_uuid(round.id),
        command_id: Some(CommandId::from_uuid(command_id)),
        state: atrium_contracts::design::DesignRenderJobState::Queued,
        failure_code: None,
        failure_class: None,
    })
    .map_err(|error| internal_error("render event encoding failed", &error))?;
    let event = NewEvent::new(
        "design.round_render_requested",
        Some(project_id),
        actor.queue_actor(),
        event_payload,
        now,
    )
    .with_links(study.task_id, None, None)
    .with_resource("design_render_job", job_id.to_string(), None);
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(map_queue_error)?;
    audit(
        &mut tx,
        context,
        actor,
        "design.render.requested",
        project_id,
        "design_render_job",
        job_id,
        json!({
            "job_id": job_id,
            "study_id": study_id,
            "round_id": round.id,
            "command_id": command_id,
            "adapter": match request.adapter {
                RendererAdapter::StaticHtml => "static-html",
                RendererAdapter::PlaywrightWeb => "playwright-web",
                RendererAdapter::BlazorStatic => "blazor-static",
            },
            "variant_count": payload.variants.len(),
            "state": "queued",
        }),
    )
    .await?;
    write.commit(tx, inspection).await?;
    Ok(RequestDesignRenderResponse {
        job: job_view(&updated_job)?,
        study: study_view(&updated_study)?,
        replayed: false,
    })
}

/// Retries a failed retryable render job by enqueueing a new `design.render` command attempt.
pub(super) async fn retry_render(
    write: &DesignWrite<'_>,
    study_id: Uuid,
    job_id: Uuid,
    request: &super::retry::RetryRequest,
) -> ApiResult<RequestDesignRenderResponse> {
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, mut inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    let job = load_job_in_tx(&mut tx, project_id, study_id, job_id, true)
        .await?
        .ok_or_else(ApiError::not_found)?;
    super::generation::authorize_render_source(&mut tx, actor, &study, &mut inspection, now)
        .await?;
    let super::retry::Action::Submit(receipt) = request
        .begin(&mut tx, actor, &study, super::retry::Job::Render(&job), now)
        .await?
    else {
        write.commit(tx, inspection).await?;
        return Ok(RequestDesignRenderResponse {
            job: job_view(&job)?,
            study: study_view(&study)?,
            replayed: true,
        });
    };
    let (requeued, _command_id) =
        requeue_failed_job_in_tx(&mut tx, &study, &job, actor, now).await?;
    let updated_study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    audit(
        &mut tx,
        context,
        actor,
        "design.render.retried",
        project_id,
        "design_render_job",
        job_id,
        json!({
            "job_id": job_id,
            "study_id": study_id,
            "round_id": job.round_id,
            "state": requeued.state.as_str(),
            "attempt": requeued.attempt,
            "command_id": requeued.command_id,
        }),
    )
    .await?;
    super::retry::complete(&mut tx, receipt, Some(updated_study.revision)).await?;
    write.commit(tx, inspection).await?;
    Ok(RequestDesignRenderResponse {
        job: job_view(&requeued)?,
        study: study_view(&updated_study)?,
        replayed: false,
    })
}

/// Lists render jobs for a study (cursor paginated).
pub(crate) async fn list_render_jobs(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    limit: u32,
    cursor: Option<String>,
) -> ApiResult<DesignRenderJobPage> {
    if limit == 0 || limit > 200 {
        return Err(body_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let scope = format!("design_render_jobs:v1:project={project_id}:study={study_id}");
    let position = cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(JOB_SELECT);
    builder
        .push(" FROM design_render_jobs WHERE project_id = ")
        .push_bind(project_id)
        .push(" AND study_id = ")
        .push_bind(study_id);
    if let Some(position) = position {
        let ts = datetime_from_micros(position.key)?;
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(ts)
            .push(", ")
            .push_bind(position.id)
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
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    let records: Vec<crate::design::model::RenderJobRecord> = rows
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(map_job_row)
        .collect::<ApiResult<_>>()?;
    let next_cursor = if has_more {
        records
            .last()
            .map(|record| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(record.created_at)?,
                        id: record.id,
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    let mut items = Vec::with_capacity(records.len());
    for record in &records {
        if record.payload.is_some() {
            items.push(job_view(record)?);
        }
    }
    Ok(CursorPage::new(items, next_cursor))
}

/// Loads one render job in a study.
pub(crate) async fn get_render_job(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    job_id: Uuid,
) -> ApiResult<DesignRenderJobView> {
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs \
         WHERE id = $1 AND study_id = $2 AND project_id = $3"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .bind(study_id)
        .bind(project_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let record = map_job_row(&row)?;
    job_view(&record)
}

/// Creates a redacted/bounded design comment.
pub(crate) async fn create_comment(
    write: &DesignWrite<'_>,
    study_id: Uuid,
    request: &CreateDesignCommentRequest,
) -> ApiResult<DesignCommentView> {
    request.validate().map_err(bounded_validation_issues)?;
    validate_comment_body(&request.body).map_err(design_rule_error)?;
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    if let Some(round_id) = request.round_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM design_rounds WHERE id = $1 AND study_id = $2)",
        )
        .bind(round_id.as_uuid())
        .bind(study_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if !exists {
            return Err(ApiError::not_found());
        }
    }
    if let Some(variant_id) = request.variant_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM design_variants WHERE id = $1 AND study_id = $2)",
        )
        .bind(variant_id.as_uuid())
        .bind(study_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if !exists {
            return Err(ApiError::not_found());
        }
    }
    let body = sanitize_design_text(request.body.trim(), 4000);
    let comment_id = Uuid::now_v7();
    let insert = format!(
        "INSERT INTO design_comments \
         (id, study_id, round_id, variant_id, author_account_id, body, resolved, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, false, $7, $7) \
         RETURNING {COMMENT_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert))
        .bind(comment_id)
        .bind(study_id)
        .bind(request.round_id.map(DesignRoundId::as_uuid))
        .bind(request.variant_id.map(DesignVariantId::as_uuid))
        .bind(actor.account_id)
        .bind(&body)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let record = map_comment_row(&row)?;
    let event = NewEvent::new(
        "design.comment_created",
        Some(project_id),
        actor.queue_actor(),
        json!({
            "comment_id": comment_id,
            "study_id": study_id,
            "round_id": request.round_id.map(|id| id.to_string()),
            "variant_id": request.variant_id.map(|id| id.to_string()),
            "resolved": false,
        }),
        now,
    )
    .with_links(study.task_id, None, None)
    .with_resource("design_comment", comment_id.to_string(), None);
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(map_queue_error)?;
    audit(
        &mut tx,
        context,
        actor,
        "design.comment.created",
        project_id,
        "design_comment",
        comment_id,
        json!({
            "comment_id": comment_id,
            "study_id": study_id,
            "round_id": request.round_id.map(|id| id.to_string()),
            "variant_id": request.variant_id.map(|id| id.to_string()),
        }),
    )
    .await?;
    write.commit(tx, inspection).await?;
    comment_view(&record)
}

/// Lists comments for a study.
pub(crate) async fn list_comments(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    limit: u32,
    cursor: Option<String>,
) -> ApiResult<CursorPage<DesignCommentView>> {
    if limit == 0 || limit > 200 {
        return Err(body_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let scope = format!("design_comments:v1:project={project_id}:study={study_id}");
    let position = cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(COMMENT_SELECT);
    builder
        .push(" FROM design_comments WHERE study_id = ")
        .push_bind(study_id);
    if let Some(position) = position {
        let ts = datetime_from_micros(position.key)?;
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(ts)
            .push(", ")
            .push_bind(position.id)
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
    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    let records: Vec<crate::design::model::CommentRecord> = rows
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(map_comment_row)
        .collect::<ApiResult<_>>()?;
    let next_cursor = if has_more {
        records
            .last()
            .map(|record| {
                encode_cursor(
                    &scope,
                    CursorPosition {
                        key: datetime_micros(record.created_at)?,
                        id: record.id,
                    },
                )
            })
            .transpose()?
    } else {
        None
    };
    let mut items = Vec::with_capacity(records.len());
    for record in &records {
        items.push(comment_view(record)?);
    }
    Ok(CursorPage::new(items, next_cursor))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn request_hash(value: &Value) -> ApiResult<String> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| internal_error("handoff request encoding failed", &error))?;
    Ok(sha256_hex(&bytes))
}

async fn load_handoff_by_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    idempotency_key: &str,
    for_update: bool,
) -> ApiResult<Option<HandoffRecord>> {
    let suffix = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT id, project_id, study_id, variant_id, decision_id, implementation_task_id, \
         idempotency_key, request_hash, pending_rebuild, created_by, created_at \
         FROM design_handoffs WHERE idempotency_key = $1 AND project_id = $2{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(idempotency_key)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let mut record = HandoffRecord {
        id,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?,
        decision_id: row
            .try_get("decision_id")
            .map_err(|_| ApiError::internal_error())?,
        implementation_task_id: row
            .try_get("implementation_task_id")
            .map_err(|_| ApiError::internal_error())?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| ApiError::internal_error())?,
        request_hash: row
            .try_get("request_hash")
            .map_err(|_| ApiError::internal_error())?,
        pending_rebuild: row
            .try_get("pending_rebuild")
            .map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        references: Vec::new(),
    };
    record.references = load_handoff_references_in_tx(tx, id).await?;
    Ok(Some(record))
}

async fn load_handoff_by_id_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    handoff_id: Uuid,
    for_update: bool,
) -> ApiResult<Option<HandoffRecord>> {
    let suffix = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT id, project_id, study_id, variant_id, decision_id, implementation_task_id, \
         idempotency_key, request_hash, pending_rebuild, created_by, created_at \
         FROM design_handoffs WHERE id = $1 AND project_id = $2{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(handoff_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let mut record = HandoffRecord {
        id,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?,
        decision_id: row
            .try_get("decision_id")
            .map_err(|_| ApiError::internal_error())?,
        implementation_task_id: row
            .try_get("implementation_task_id")
            .map_err(|_| ApiError::internal_error())?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| ApiError::internal_error())?,
        request_hash: row
            .try_get("request_hash")
            .map_err(|_| ApiError::internal_error())?,
        pending_rebuild: row
            .try_get("pending_rebuild")
            .map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        references: Vec::new(),
    };
    record.references = load_handoff_references_in_tx(tx, id).await?;
    Ok(Some(record))
}

async fn load_handoff_idempotency_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    idempotency_key: &str,
) -> ApiResult<Option<(Uuid, String)>> {
    let row = sqlx::query(
        "SELECT handoff_id, request_hash FROM design_handoff_idempotency_keys \
         WHERE project_id = $1 AND idempotency_key = $2 FOR UPDATE",
    )
    .bind(project_id)
    .bind(idempotency_key)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some((
        row.try_get("handoff_id")
            .map_err(|_| ApiError::internal_error())?,
        row.try_get("request_hash")
            .map_err(|_| ApiError::internal_error())?,
    )))
}

async fn record_handoff_idempotency_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    idempotency_key: &str,
    handoff_id: Uuid,
    request_hash: &str,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO design_handoff_idempotency_keys \
         (project_id, idempotency_key, handoff_id, request_hash, created_at) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (project_id, idempotency_key) DO NOTHING",
    )
    .bind(project_id)
    .bind(idempotency_key)
    .bind(handoff_id)
    .bind(request_hash)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some((stored_handoff_id, stored_hash)) =
        load_handoff_idempotency_key_in_tx(tx, project_id, idempotency_key).await?
        && (stored_handoff_id != handoff_id || stored_hash != request_hash)
    {
        return Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different handoff request.",
        ));
    }
    Ok(())
}

async fn load_handoff_references_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    handoff_id: Uuid,
) -> ApiResult<Vec<DesignHandoffReferenceView>> {
    let rows = sqlx::query(
        "SELECT r.role, r.artifact_id, a.sha256, a.mime, a.size_bytes, a.kind \
         FROM design_handoff_references r \
         JOIN design_handoffs h ON h.id=r.handoff_id \
         JOIN artifacts a ON a.id = r.artifact_id AND a.project_id=h.project_id AND a.deleted_at IS NULL \
         WHERE r.handoff_id = $1 ORDER BY r.ordinal ASC, r.role ASC, r.artifact_id ASC",
    )
    .bind(handoff_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut references = Vec::with_capacity(rows.len());
    for row in &rows {
        let size_raw: i64 = row
            .try_get("size_bytes")
            .map_err(|_| ApiError::internal_error())?;
        references.push(DesignHandoffReferenceView {
            role: row
                .try_get("role")
                .map_err(|_| ApiError::internal_error())?,
            artifact_id: ArtifactId::from_uuid(
                row.try_get("artifact_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            sha256: row
                .try_get("sha256")
                .map_err(|_| ApiError::internal_error())?,
            mime: row
                .try_get("mime")
                .map_err(|_| ApiError::internal_error())?,
            size_bytes: u64::try_from(size_raw).map_err(|_| ApiError::internal_error())?,
            kind: row
                .try_get("kind")
                .map_err(|_| ApiError::internal_error())?,
        });
    }
    Ok(references)
}

async fn load_handoff_by_study_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<Option<HandoffRecord>> {
    let row = sqlx::query(
        "SELECT id, project_id, study_id, variant_id, decision_id, implementation_task_id, \
         idempotency_key, request_hash, pending_rebuild, created_by, created_at \
         FROM design_handoffs WHERE project_id = $1 AND study_id = $2 \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(project_id)
    .bind(study_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let mut record = HandoffRecord {
        id,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?,
        decision_id: row
            .try_get("decision_id")
            .map_err(|_| ApiError::internal_error())?,
        implementation_task_id: row
            .try_get("implementation_task_id")
            .map_err(|_| ApiError::internal_error())?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| ApiError::internal_error())?,
        request_hash: row
            .try_get("request_hash")
            .map_err(|_| ApiError::internal_error())?,
        pending_rebuild: row
            .try_get("pending_rebuild")
            .map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        references: Vec::new(),
    };
    record.references = load_handoff_references_in_tx(tx, id).await?;
    Ok(Some(record))
}

fn handoff_task_view(
    task: &crate::queue::TaskRecord,
) -> ApiResult<atrium_contracts::tasks::TaskView> {
    use crate::api::http::timestamp_from_datetime;
    Ok(atrium_contracts::tasks::TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
        team_id: task.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
        required_capabilities: task.required_capabilities.clone(),
        depends_on_task_ids: task
            .depends_on_task_ids
            .iter()
            .copied()
            .map(TaskId::from_uuid)
            .collect(),
        title: task.title.clone(),
        description: (!task.description.is_empty()).then(|| task.description.clone()),
        kind: atrium_contracts::domain::TaskKind::from(task.kind),
        status: atrium_contracts::domain::TaskStatus::from(task.status),
        priority: task.priority,
        role_key: task.role_key.clone(),
        acceptance_criteria: task.acceptance_criteria.clone(),
        retry_guidance: task.retry_guidance.clone(),
        attempts_used: task.attempts_used,
        max_attempts: task.max_attempts,
        infrastructure_attempts: task.infra_attempts,
        last_feedback_signature: task.last_feedback_signature.clone(),
        same_signature_streak: task.same_signature_streak,
        needs_attention_reason: task.needs_attention_reason.clone(),
        branch_name: task.branch_name.clone(),
        autonomy_session_id: task
            .autonomy_session_id
            .map(atrium_contracts::ids::AutonomySessionId::from_uuid),
        autonomy_proposal_id: task
            .autonomy_proposal_id
            .map(atrium_contracts::ids::AutonomyProposalId::from_uuid),
        autonomy_scope: task.autonomy_scope.clone(),
        created_by: task.created_by.map(AccountId::from_uuid),
        created_by_name: None,
        pending_approver_id: task.pending_approver_id.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp_from_datetime(task.created_at)?,
        updated_at: timestamp_from_datetime(task.updated_at)?,
    })
}

async fn handoff_response_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    record: &HandoffRecord,
    replayed: bool,
    inspect: Option<(&mut Inspection<'_>, OffsetDateTime)>,
) -> ApiResult<CreateDesignHandoffResponse> {
    let task = load_task_in_tx(tx, record.implementation_task_id)
        .await
        .map_err(map_queue_error)?
        .filter(|task| task.project_id == record.project_id)
        .ok_or_else(ApiError::not_found)?;
    let mut handoff = handoff_view(record)?;
    // Replays, including those with a different explicit key, report the
    // same current state as GET. A fresh creation already verified the files.
    if !handoff.pending_rebuild
        && let Some((inspection, now)) = inspect
    {
        handoff.pending_rebuild = handoff::task_waiting(tx, inspection, &task, now)
            .await
            .map_err(map_queue_error)?;
    }
    Ok(CreateDesignHandoffResponse {
        handoff,
        implementation_task: handoff_task_view(&task)?,
        replayed,
    })
}

/// Ensures an idempotent Implementation task handoff exists for an approved variant inside an
/// existing transaction. Shared by explicit handoff API calls and human variant approval.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
async fn ensure_handoff_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    inspection: &mut Inspection<'_>,
    write: &DesignWrite<'_>,
    study: &StudyRecord,
    variant: &VariantRecord,
    variant_id: Uuid,
    decision: &crate::design::model::DecisionRecord,
    request: &CreateDesignHandoffRequest,
    idempotency_key: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<CreateDesignHandoffResponse> {
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let study_id = study.id;
    let request_fingerprint = request_hash(&json!({
        "project_id": project_id,
        "study_id": study_id,
        "variant_id": variant_id,
        "decision_id": decision.id,
        "title": request.title,
        "description": request.description,
        "acceptance_criteria": request.acceptance_criteria,
    }))?;
    let key = idempotency_key.map(str::trim).map_or_else(
        || format!("design.handoff:{}:{}", study_id, decision.id),
        str::to_owned,
    );
    let explicit_key = idempotency_key.map(str::trim);

    // Review and recovery can already own the task and need the study.
    // Stabilize both sides of any existing link before reading or recording
    // a receipt. A diagnostic GET uses its own read-only snapshot instead.
    sqlx::query(
        "SELECT t.id FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id
         WHERE h.project_id=$1 AND h.study_id=$2 FOR SHARE OF t,h NOWAIT",
    )
    .bind(project_id)
    .bind(study_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(super::cancel::design_lock_error)?;

    // Reused explicit keys are checked against the ledger first so keys that replayed an
    // auto-created handoff are also remembered for conflict detection.
    if let Some(explicit_key) = explicit_key
        && let Some((handoff_id, stored_hash)) =
            load_handoff_idempotency_key_in_tx(tx, project_id, explicit_key).await?
    {
        if stored_hash != request_fingerprint {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Idempotency key was reused with a different handoff request.",
            ));
        }
        let existing = load_handoff_by_id_in_tx(tx, project_id, handoff_id, true)
            .await?
            .ok_or_else(ApiError::internal_error)?;
        return handoff_response_in_tx(tx, &existing, true, Some((inspection, now))).await;
    }

    if let Some(existing) = load_handoff_by_key_in_tx(tx, project_id, &key, true).await? {
        if existing.request_hash != request_fingerprint {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Idempotency key was reused with a different handoff request.",
            ));
        }
        if let Some(explicit_key) = explicit_key {
            record_handoff_idempotency_key_in_tx(
                tx,
                project_id,
                explicit_key,
                existing.id,
                &existing.request_hash,
                now,
            )
            .await?;
        }
        return handoff_response_in_tx(tx, &existing, true, Some((inspection, now))).await;
    }
    if let Some(existing) = load_handoff_by_study_in_tx(tx, project_id, study_id).await? {
        if existing.decision_id != decision.id || existing.variant_id != variant_id {
            return Err(conflict_error(
                "Study already has an implementation handoff.",
            ));
        }
        if existing.request_hash != request_fingerprint {
            return Err(conflict_error(
                "Study already has an implementation handoff.",
            ));
        }
        if let Some(explicit_key) = explicit_key {
            record_handoff_idempotency_key_in_tx(
                tx,
                project_id,
                explicit_key,
                existing.id,
                &existing.request_hash,
                now,
            )
            .await?;
        }
        return handoff_response_in_tx(tx, &existing, true, Some((inspection, now))).await;
    }

    if active_job_in_tx(tx, study_id).await?.is_some() {
        return Err(conflict_error(
            "A render or preview rebuild is in progress.",
        ));
    }
    let references_input = handoff::references(tx, inspection, project_id, variant, now)
        .await
        .map_err(map_queue_error)?;
    let viewport_summary = format!(
        "{}x{}@{}",
        variant.viewport.width, variant.viewport.height, variant.viewport.device_scale_factor
    );
    let plan = plan_implementation_handoff(&ImplementationHandoffInput {
        study_id: study_id.to_string(),
        study_title: study.title.clone(),
        study_brief: study.brief.clone(),
        study_state: study.state,
        study_brief_approved: study.brief_approved_by.is_some()
            && study.brief_approved_at.is_some(),
        selected_variant_id: study.selected_variant_id.map(|id| id.to_string()),
        variant_id: variant_id.to_string(),
        variant_state: variant.state,
        variant_name: variant.name.clone(),
        viewport_summary: Some(viewport_summary),
        route: variant.route.clone(),
        theme: variant.theme.clone(),
        references: references_input.clone(),
    })
    .map_err(design_rule_error)?;

    let title = request
        .title
        .as_deref()
        .map(|value| sanitize_design_text(value.trim(), 200))
        .unwrap_or(plan.title);
    let description = request
        .description
        .as_deref()
        .map(|value| sanitize_design_text(value, 16_000))
        .unwrap_or(plan.description);
    let acceptance = request
        .acceptance_criteria
        .as_deref()
        .map(|value| sanitize_design_text(value, 16_000))
        .unwrap_or(plan.acceptance_criteria);
    let task = create_task_in_tx(
        tx,
        &CreateTaskInput {
            project_id,
            team_id: None,
            required_capabilities: Vec::new(),
            parent_id: None,
            title,
            description: Some(description),
            kind: plan.task_kind,
            priority: 0,
            role_key: Some(atrium_core::roles::DESIGNER_ROLE_KEY.to_owned()),
            acceptance_criteria: Some(acceptance),
            retry_guidance: None,
            actor: QueueActor::User(actor.account_id),
            now,
        },
    )
    .await
    .map_err(map_queue_error)?;
    let handoff_id = Uuid::now_v7();
    let reference_summary = handoff::summary(&references_input);
    let selected_snapshot = json!({
        "study_title": study.title,
        "study_brief": study.brief,
        "variant_id": variant_id,
        "variant_name": variant.name,
        "viewport": {
            "width": variant.viewport.width,
            "height": variant.viewport.height,
            "device_scale_factor": variant.viewport.device_scale_factor,
        },
        "route": variant.route,
        "theme": variant.theme,
        "renderer_adapter": variant.renderer_adapter,
        "renderer_version": variant.renderer_version,
        "decision_id": decision.id,
        "references": reference_summary,
        "pending_rebuild": plan.pending_rebuild,
        "never_automerge_design": true,
    });
    let insert_handoff = "INSERT INTO design_handoffs \
         (id, project_id, study_id, variant_id, decision_id, implementation_task_id, \
          idempotency_key, request_hash, pending_rebuild, selected_snapshot, created_by, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)";
    let insert_result = sqlx::query(insert_handoff)
        .bind(handoff_id)
        .bind(project_id)
        .bind(study_id)
        .bind(variant_id)
        .bind(decision.id)
        .bind(task.id)
        .bind(&key)
        .bind(&request_fingerprint)
        .bind(plan.pending_rebuild)
        .bind(Json(selected_snapshot))
        .bind(actor.account_id)
        .bind(now)
        .execute(tx.as_mut())
        .await;
    if let Err(error) = insert_result {
        if is_unique(&error) {
            return Err(conflict_error(
                "An implementation handoff already exists for this approved variant.",
            ));
        }
        return Err(database_error(&error));
    }
    if let Some(explicit_key) = explicit_key {
        record_handoff_idempotency_key_in_tx(
            tx,
            project_id,
            explicit_key,
            handoff_id,
            &request_fingerprint,
            now,
        )
        .await?;
    }
    handoff::write_references(tx, handoff_id, &references_input)
        .await
        .map_err(map_queue_error)?;
    // Link the implementation task to the approved study/variant/decision/handoff review refs.
    let mut review_refs = json!({
        "design_study_id": study_id,
        "design_variant_id": variant_id,
        "design_decision_id": decision.id,
        "design_handoff_id": handoff_id,
        "artifact_refs": reference_summary,
        "pending_rebuild": plan.pending_rebuild,
        "never_automerge_design": true,
    });
    if request.description.is_none() {
        review_refs["generated_description_sha256"] =
            json!(crate::artifacts::sha256_hex(task.description.as_bytes()));
    }
    sqlx::query(
        "UPDATE tasks SET design_study_id = $1, design_variant_id = $2, \
         design_decision_id = $3, design_handoff_id = $4, design_review_refs = $5, updated_at = $6 \
         WHERE id = $7",
    )
    .bind(study_id)
    .bind(variant_id)
    .bind(decision.id)
    .bind(handoff_id)
    .bind(Json(review_refs))
    .bind(now)
    .bind(task.id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let task_queued = !plan.pending_rebuild
        && handoff::queue_if_approved(tx, &task, handoff_id, actor.queue_actor(), now)
            .await
            .map_err(map_queue_error)?;
    let event_payload = serde_json::to_value(DesignHandoffEventPayload {
        handoff_id: atrium_contracts::design::DesignHandoffId::from_uuid(handoff_id),
        study_id: DesignStudyId::from_uuid(study_id),
        variant_id: DesignVariantId::from_uuid(variant_id),
        decision_id: DesignDecisionId::from_uuid(decision.id),
        implementation_task_id: TaskId::from_uuid(task.id),
        pending_rebuild: plan.pending_rebuild,
    })
    .map_err(|error| internal_error("handoff event encoding failed", &error))?;
    let event = NewEvent::new(
        "design.handoff_created",
        Some(project_id),
        actor.queue_actor(),
        event_payload,
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("design_handoff", handoff_id.to_string(), None);
    append_event_in_tx(tx, &event)
        .await
        .map_err(map_queue_error)?;
    audit(
        tx,
        context,
        actor,
        "design.handoff.created",
        project_id,
        "design_handoff",
        handoff_id,
        json!({
            "handoff_id": handoff_id,
            "study_id": study_id,
            "variant_id": variant_id,
            "decision_id": decision.id,
            "implementation_task_id": task.id,
            "pending_rebuild": plan.pending_rebuild,
            "task_kind": plan.task_kind.as_str(),
            "enqueue_merge": false,
            "task_queued": task_queued,
            "pending_task_approval": task.pending_approver_id.is_some(),
        }),
    )
    .await?;
    let record = load_handoff_by_key_in_tx(tx, project_id, &key, false)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    handoff_response_in_tx(tx, &record, false, None).await
}

/// Creates an Implementation task handoff from an approved variant (idempotent).
#[allow(clippy::too_many_lines)]
pub(crate) async fn create_handoff(
    write: &DesignWrite<'_>,
    decision_actor: &DesignDecisionActor,
    study_id: Uuid,
    request: &CreateDesignHandoffRequest,
    idempotency_key: Option<&str>,
    if_match: Option<u64>,
) -> ApiResult<CreateDesignHandoffResponse> {
    request.validate().map_err(bounded_validation_issues)?;
    authorize_design_decision(decision_actor).map_err(design_rule_error)?;
    if let Some(key) = idempotency_key
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "too_long",
            "Idempotency-Key must be 1..=300 characters.",
        )]));
    }
    let (actor, project_id) = (write.actor, write.project_id);
    let (mut tx, mut inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    // This explicit endpoint returns the entire implementation task, including
    // edits made after the decision. A decision alone only returns its ID.
    for (capability, scope) in [
        (Capability::DesignRead, "design:read"),
        (Capability::TaskRead, "task:read"),
    ] {
        crate::api::access::authorize_project_conn(
            tx.as_mut(),
            actor,
            project_id,
            capability,
            &[scope],
        )
        .await?;
    }
    check_expected_revision(request.expected_revision, if_match, study.revision)?;
    let variant_id = request
        .variant_id
        .map(DesignVariantId::as_uuid)
        .or(study.selected_variant_id)
        .ok_or_else(|| conflict_error("No approved variant is selected."))?;
    let variant = load_variant_in_tx(&mut tx, study_id, variant_id, true)
        .await?
        .ok_or_else(ApiError::not_found)?;
    super::generation::authorize_render_source(&mut tx, actor, &study, &mut inspection, now)
        .await?;
    check_decision_round(&mut tx, &study, &variant).await?;
    if study.state != DesignStudyState::Approved
        || study.selected_variant_id != Some(variant.id)
        || variant.state != atrium_core::design::DesignVariantState::Approved
        || study.brief_approved_by.is_none()
        || study.brief_approved_at.is_none()
    {
        return Err(conflict_error(
            "The variant is no longer the approved selection.",
        ));
    }
    let decision = if let Some(id) = request.decision_id {
        let record = load_decision_in_tx(&mut tx, study_id, id.as_uuid())
            .await?
            .ok_or_else(ApiError::not_found)?;
        if record.decision != "approve_variant" || record.variant_id != Some(variant_id) {
            return Err(conflict_error(
                "Decision is not an approval of this variant.",
            ));
        }
        record
    } else {
        let sql = format!(
            "SELECT {DECISION_SELECT} FROM design_decisions \
             WHERE study_id = $1 AND variant_id = $2 AND decision = 'approve_variant' \
             ORDER BY created_at DESC, id DESC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(study_id)
            .bind(variant_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .ok_or_else(|| conflict_error("Approved variant decision not found."))?;
        map_decision_row(&row)?
    };
    if decision.round_id != Some(variant.round_id) {
        return Err(conflict_error(
            "The decision does not belong to the current round.",
        ));
    }
    let response = ensure_handoff_in_tx(
        &mut tx,
        &mut inspection,
        write,
        &study,
        &variant,
        variant_id,
        &decision,
        request,
        idempotency_key,
        now,
    )
    .await?;
    write.commit(tx, inspection).await?;
    Ok(response)
}

/// Loads the Design Studio activity rail projection for a project (per-study state and counts).
#[allow(clippy::too_many_lines)]
pub(crate) async fn load_activity(
    state: &AppState,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<DesignStudioActivityView> {
    let sql = "SELECT s.id, s.title, s.state, s.revision, s.updated_at, \
        (SELECT r.id FROM design_rounds r WHERE r.study_id = s.id \
         ORDER BY r.round_number DESC LIMIT 1) AS active_round_id, \
        j.id AS latest_job_id, j.state AS latest_job_state, \
        s.state = 'generation_failed' AND s.generation_state = 'failed' \
          AND s.generation_job_id IS NULL AS recovery_failed, \
        COALESCE(j.failure_code,s.generation_failure_code) AS failure_code, \
        COALESCE(j.failure_class,s.generation_failure_class) AS failure_class, \
        COALESCE(j.retryable, false) AS retryable, \
        COALESCE(j.auto_generated, false) AS auto_generated, \
        COALESCE(v.variant_count, 0) AS variant_count, \
        COALESCE(v.ready_count, 0) AS ready_count, \
        COALESCE(v.pending_count, 0) AS pending_count, \
        COALESCE(v.approved_count, 0) AS approved_count, \
        COALESCE(v.rejected_count, 0) AS rejected_count \
        FROM design_studies s \
        LEFT JOIN LATERAL ( \
            SELECT id, state, failure_code, failure_class, retryable, auto_generated \
            FROM ( \
                SELECT id, state, failure_code, failure_class, retryable, auto_generated, created_at \
                FROM design_render_jobs WHERE study_id = s.id \
                UNION ALL \
                SELECT id, state, failure_code, failure_class, retryable, true AS auto_generated, created_at \
                FROM design_generation_jobs WHERE study_id = s.id \
            ) jobs \
            ORDER BY created_at DESC, id DESC LIMIT 1 \
        ) j ON NOT (s.state='generation_failed' AND s.generation_state IS NOT DISTINCT FROM 'failed' \
             AND s.generation_job_id IS NULL) \
        LEFT JOIN LATERAL ( \
            SELECT count(*)::bigint AS variant_count, \
                count(*) FILTER (WHERE state = 'ready')::bigint AS ready_count, \
                count(*) FILTER (WHERE state = 'pending')::bigint AS pending_count, \
                count(*) FILTER (WHERE state = 'approved')::bigint AS approved_count, \
                count(*) FILTER (WHERE state IN ('rejected', 'superseded'))::bigint AS rejected_count \
            FROM design_variants WHERE study_id = s.id \
        ) v ON true \
        WHERE s.project_id = $1 \
        ORDER BY s.updated_at DESC, s.id DESC LIMIT 200";
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let mut studies = Vec::with_capacity(rows.len());
    let mut counts = DesignStudioActivityCounts::default();
    for row in &rows {
        let state_raw: String = row
            .try_get("state")
            .map_err(|_| ApiError::internal_error())?;
        let core_state =
            DesignStudyState::parse(&state_raw).ok_or_else(ApiError::internal_error)?;
        let status = crate::design::model::contract_legacy_study_status(core_state);
        let wire_state = crate::design::model::contract_study_state(core_state);
        let latest_job_id: Option<Uuid> = row
            .try_get("latest_job_id")
            .map_err(|_| ApiError::internal_error())?;
        let latest_job_state_raw: Option<String> = row
            .try_get("latest_job_state")
            .map_err(|_| ApiError::internal_error())?;
        let latest_job_state = latest_job_state_raw
            .as_deref()
            .map(|raw| DesignRenderJobState::parse(raw).ok_or_else(ApiError::internal_error))
            .transpose()?;
        let auto_generated: bool = row
            .try_get("auto_generated")
            .map_err(|_| ApiError::internal_error())?;
        let active_job = matches!(
            latest_job_state,
            Some(DesignRenderJobState::Queued | DesignRenderJobState::Running)
        );
        let generating =
            core_state == DesignStudyState::Generating || (auto_generated && active_job);
        let rendering = core_state == DesignStudyState::Rendering || active_job;
        let awaiting_decision = core_state == DesignStudyState::VariantsReady
            || status == DesignStudyStatus::AwaitingDecision;
        let raw_failure_code: Option<String> = row
            .try_get("failure_code")
            .map_err(|_| ApiError::internal_error())?;
        let raw_failure_class: Option<String> = row
            .try_get("failure_class")
            .map_err(|_| ApiError::internal_error())?;
        let raw_retryable: bool = row
            .try_get("retryable")
            .map_err(|_| ApiError::internal_error())?;
        // Recovery can fail before creating a job. Its diagnostic belongs to the
        // current study; never borrow a superseded command or offer its retry.
        let recovery_failed = row
            .try_get::<Option<bool>, _>("recovery_failed")
            .map_err(|_| ApiError::internal_error())?
            .unwrap_or_default();
        let job_failed = recovery_failed || latest_job_state == Some(DesignRenderJobState::Failed);
        let failed = job_failed || matches!(core_state, DesignStudyState::Rejected);
        let (failure_code, failure_class, retryable) = if job_failed {
            (raw_failure_code, raw_failure_class, raw_retryable)
        } else {
            (None, None, false)
        };
        let variant_count = u32::try_from(
            row.try_get::<i64, _>("variant_count")
                .map_err(|_| ApiError::internal_error())?,
        )
        .unwrap_or(0);
        let new_variants_ready = u32::try_from(
            row.try_get::<i64, _>("ready_count")
                .map_err(|_| ApiError::internal_error())?,
        )
        .unwrap_or(0);
        let pending_variants = u32::try_from(
            row.try_get::<i64, _>("pending_count")
                .map_err(|_| ApiError::internal_error())?,
        )
        .unwrap_or(0);
        let approved_variants = u32::try_from(
            row.try_get::<i64, _>("approved_count")
                .map_err(|_| ApiError::internal_error())?,
        )
        .unwrap_or(0);
        let rejected_variants = u32::try_from(
            row.try_get::<i64, _>("rejected_count")
                .map_err(|_| ApiError::internal_error())?,
        )
        .unwrap_or(0);
        counts.total = counts.total.saturating_add(1);
        if generating {
            counts.generating = counts.generating.saturating_add(1);
        }
        if rendering {
            counts.rendering = counts.rendering.saturating_add(1);
        }
        if awaiting_decision {
            counts.awaiting_decision = counts.awaiting_decision.saturating_add(1);
        }
        if status == DesignStudyStatus::BriefReady {
            counts.brief_ready = counts.brief_ready.saturating_add(1);
        }
        if core_state == DesignStudyState::Approved {
            counts.approved = counts.approved.saturating_add(1);
        }
        if core_state == DesignStudyState::Rejected {
            counts.rejected = counts.rejected.saturating_add(1);
        }
        if failed {
            counts.failed = counts.failed.saturating_add(1);
        }
        counts.new_variants_ready = counts.new_variants_ready.saturating_add(new_variants_ready);
        let revision_raw: i64 = row
            .try_get("revision")
            .map_err(|_| ApiError::internal_error())?;
        let revision = u64::try_from(revision_raw).map_err(|_| ApiError::internal_error())?;
        let updated_at: OffsetDateTime = row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?;
        studies.push(DesignStudyActivityView {
            study_id: DesignStudyId::from_uuid(
                row.try_get("id").map_err(|_| ApiError::internal_error())?,
            ),
            title: row
                .try_get("title")
                .map_err(|_| ApiError::internal_error())?,
            status,
            state: wire_state,
            revision,
            updated_at: crate::api::http::timestamp_from_datetime(updated_at)?,
            active_round_id: row
                .try_get::<Option<Uuid>, _>("active_round_id")
                .map_err(|_| ApiError::internal_error())?
                .map(DesignRoundId::from_uuid),
            latest_job_id: latest_job_id.map(DesignRenderJobId::from_uuid),
            latest_job_state: latest_job_state.map(|job_state| match job_state {
                DesignRenderJobState::Queued => {
                    atrium_contracts::design::DesignRenderJobState::Queued
                }
                DesignRenderJobState::Running => {
                    atrium_contracts::design::DesignRenderJobState::Running
                }
                DesignRenderJobState::Succeeded => {
                    atrium_contracts::design::DesignRenderJobState::Succeeded
                }
                DesignRenderJobState::Failed => {
                    atrium_contracts::design::DesignRenderJobState::Failed
                }
                DesignRenderJobState::Cancelled => {
                    atrium_contracts::design::DesignRenderJobState::Cancelled
                }
            }),
            failure_code,
            failure_class,
            retryable,
            generating,
            rendering,
            awaiting_decision,
            failed,
            variant_count,
            new_variants_ready,
            pending_variants,
            approved_variants,
            rejected_variants,
        });
    }
    Ok(DesignStudioActivityView {
        project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
        generated_at: crate::api::http::timestamp_from_datetime(now)?,
        counts,
        studies,
    })
}

/// Loads the latest handoff for a study.
pub(crate) async fn get_handoff(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<CreateDesignHandoffResponse> {
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let record = load_handoff_by_study_in_tx(&mut tx, project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let response = handoff_response_in_tx(
        &mut tx,
        &record,
        false,
        Some((
            &mut Inspection::snapshot(state.artifact_store()),
            state.auth().now(),
        )),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(response)
}

/// Builds the pure human decision actor facts for a handler principal.
pub(crate) fn decision_actor_for(
    principal: &Principal,
    account_id: Uuid,
    project_role_allows_decide: bool,
) -> DesignDecisionActor {
    match principal.kind {
        atrium_contracts::auth::PrincipalKind::Session => {
            DesignDecisionActor::session(account_id, project_role_allows_decide)
        }
        atrium_contracts::auth::PrincipalKind::Pat => DesignDecisionActor::pat(
            account_id,
            principal.read_only,
            principal_has_scope(principal, "design:decide"),
            project_role_allows_decide,
        ),
        atrium_contracts::auth::PrincipalKind::AgentToken => {
            DesignDecisionActor::non_human(atrium_core::design::DesignActorKind::Agent)
        }
    }
}
