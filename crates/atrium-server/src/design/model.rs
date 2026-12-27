//! Row records, SQL column lists and wire-view mapping for Design Studio.

use atrium_contracts::common::Metadata;
use atrium_contracts::design::{
    DesignCommentId, DesignCommentView, DesignDecisionDetailView, DesignDecisionKind,
    DesignGenerationJobId, DesignGenerationJobState as WireGenerationJobState, DesignHandoffId,
    DesignHandoffReferenceView, DesignHandoffView, DesignRenderJobId,
    DesignRenderJobState as WireJobState, DesignRenderJobView, DesignRoundId, DesignRoundState,
    DesignRoundView, DesignStudyDetailView, DesignStudyState, DesignStudyStatus,
    DesignVariantDetailView, DesignVariantState, DesignVariantStatus,
};
use atrium_contracts::domain::FailureClass;
use atrium_contracts::ids::{
    AccountId, ArtifactId, CommandId, DesignDecisionId, DesignStudyId, DesignVariantId, ProjectId,
    RenderRequestId, TaskId,
};
use atrium_contracts::renderer::{RenderManifest, RendererAdapter, Viewport};
use atrium_contracts::time::Timestamp;
use atrium_contracts::worker::DesignRenderCommandPayload;
use serde_json::Value;
use sqlx::Row;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::timestamp_from_datetime;
use crate::error::{ApiError, ApiResult};

pub(crate) const STUDY_SELECT: &str = concat!(
    "source_capture_id, source_round_id, ",
    "id, project_id, task_id, title, brief, status, state, selected_variant_id, ",
    "brief_approved_by, brief_approved_at, generation_job_id, generation_state, ",
    "generation_failure_class, generation_failure_code, generation_failure_message, ",
    "generation_retryable, created_by, revision, created_at, updated_at, ",
    "(SELECT r.id FROM design_rounds r WHERE r.study_id = design_studies.id ",
    " ORDER BY r.round_number DESC LIMIT 1) AS active_round_id"
);

pub(crate) const ROUND_SELECT: &str = concat!(
    "id, study_id, round_number, previous_round_id, brief_snapshot, adapter, adapter_config, ",
    "source_ref, source_commit, state, created_at, updated_at"
);

pub(crate) const VARIANT_SELECT: &str = concat!(
    "id, revision, study_id, round_id, render_job_id, variant_key, name, viewport, route, theme, position, ",
    "status, state, manifest, renderer_adapter, renderer_version, manifest_artifact_id, ",
    "preview_artifact_id, screenshot_artifact_id, warnings, metadata, created_at, updated_at"
);

// All render reads, including replay, verify the independent copy of the
// request on the command. The request ID is deliberately outside plan_hash.
// Leave the original row addressable even when that proof is missing.
pub(crate) const JOB_SELECT: &str = concat!(
    "id, project_id, study_id, round_id, task_id, auto_generated, command_id, idempotency_key, plan_hash, request_hash, request_id, study_revision, ",
    "adapter, source_commit, source_ref, ",
    "jsonb_build_object('request_id',request_id,'adapter',adapter,'adapter_config',adapter_config,",
    "'source_commit',source_commit,'source_ref',source_ref,'variants',variants,'limits',limits,",
    "'output_prefix',output_prefix)::text AS render_payload, ",
    "state, attempt, infrastructure_attempts, task_attempts, failure_class, failure_code, ",
    "failure_message, retryable, result_manifest::text AS result_manifest, warnings, adapter_versions, artifact_refs, ",
    "created_by, created_at, started_at, finished_at, updated_at, ",
    "(SELECT c.payload::text FROM worker_commands c WHERE c.id=design_render_jobs.command_id ",
    "AND c.kind='design.render' AND c.project_id=design_render_jobs.project_id AND c.run_id IS NULL ",
    "AND c.task_id IS NOT DISTINCT FROM design_render_jobs.task_id ",
    "AND ((c.attempt=0 AND design_render_jobs.state<>'running') OR ",
    "(c.attempt=design_render_jobs.attempt AND c.attempt>0 AND design_render_jobs.state<>'queued')) ",
    "AND (c.idempotency_key='design.render:'||design_render_jobs.id::text||':attempt:'||",
    "greatest(design_render_jobs.attempt,1)::text OR ",
    "(c.idempotency_key=design_render_jobs.idempotency_key AND c.idempotency_key LIKE 'preview.rebuild:%'))) ",
    "AS render_command"
);

pub(crate) const DECISION_SELECT: &str = concat!(
    "id, project_id, study_id, round_id, variant_id, decision, verdict, actor_kind, ",
    "actor_account_id, actor_token_id, feedback, policy_snapshot, created_at, ",
    "(SELECT t.id FROM design_handoffs h JOIN tasks t ON t.id=h.implementation_task_id ",
    "AND t.project_id=h.project_id AND t.deleted_at IS NULL ",
    "WHERE h.decision_id=design_decisions.id AND h.project_id=design_decisions.project_id ",
    "AND h.study_id=design_decisions.study_id AND h.variant_id=design_decisions.variant_id) ",
    "AS implementation_task_id"
);

pub(crate) const COMMENT_SELECT: &str =
    "id, study_id, round_id, variant_id, author_account_id, body, resolved, created_at, updated_at";

#[derive(Debug, Clone)]
pub(crate) struct StudyRecord {
    pub source_capture_id: Option<Uuid>,
    pub source_round_id: Option<Uuid>,
    pub id: Uuid,
    pub project_id: Uuid,
    pub task_id: Option<Uuid>,
    pub title: String,
    pub brief: Option<String>,
    pub state: atrium_core::design::DesignStudyState,
    pub selected_variant_id: Option<Uuid>,
    pub brief_approved_by: Option<Uuid>,
    pub brief_approved_at: Option<OffsetDateTime>,
    pub generation_job_id: Option<Uuid>,
    pub generation_state: Option<String>,
    pub generation_failure_class: Option<String>,
    pub generation_failure_code: Option<String>,
    pub generation_failure_message: Option<String>,
    pub generation_retryable: bool,
    pub created_by: Uuid,
    pub revision: u64,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub active_round_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub(crate) struct RoundRecord {
    pub id: Uuid,
    pub study_id: Uuid,
    pub round_number: u32,
    pub previous_round_id: Option<Uuid>,
    pub brief_snapshot: String,
    pub adapter: RendererAdapter,
    pub adapter_config: Metadata,
    pub source_ref: Option<String>,
    pub source_commit: Option<String>,
    pub state: atrium_core::design::DesignRoundState,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub(crate) struct VariantRecord {
    pub id: Uuid,
    pub revision: u64,
    pub study_id: Uuid,
    pub round_id: Uuid,
    pub variant_key: String,
    pub name: String,
    pub viewport: Viewport,
    pub route: Option<String>,
    pub theme: Option<String>,
    pub position: u32,
    pub state: atrium_core::design::DesignVariantState,
    pub manifest: Option<RenderManifest>,
    pub renderer_adapter: Option<RendererAdapter>,
    pub renderer_version: Option<String>,
    pub manifest_artifact_id: Option<Uuid>,
    pub preview_artifact_id: Option<Uuid>,
    pub screenshot_artifact_id: Option<Uuid>,
    pub warnings: Vec<String>,
    pub metadata: Metadata,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone)]
pub(crate) struct RenderJobRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub study_id: Uuid,
    pub round_id: Uuid,
    pub task_id: Option<Uuid>,
    pub auto_generated: bool,
    pub command_id: Option<Uuid>,
    pub(super) command_bound: bool,
    pub idempotency_key: String,
    pub plan_hash: String,
    pub request_hash: Option<String>,
    pub request_id: Uuid,
    pub study_revision: u64,
    pub adapter: RendererAdapter,
    pub source_commit: Option<String>,
    pub source_ref: Option<String>,
    /// Keep even a damaged job addressable for cancellation and diagnostics.
    pub payload: Option<DesignRenderCommandPayload>,
    pub state: atrium_core::design::DesignRenderJobState,
    pub attempt: u32,
    pub infrastructure_attempts: u32,
    pub task_attempts: u32,
    pub failure_class: Option<atrium_core::FailureClass>,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
    pub retryable: bool,
    pub result_manifest: Option<RenderManifest>,
    pub warnings: Vec<String>,
    pub adapter_versions: Vec<Metadata>,
    pub artifact_refs: Vec<Metadata>,
    pub created_by: Uuid,
    pub created_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    pub updated_at: OffsetDateTime,
}

impl RenderJobRecord {
    /// The original input revision stays fixed. Each completed failed attempt
    /// advances it once on submission and once on failure. Older workers reset
    /// `attempt` on retry, so only the persisted failure counters are reliable.
    pub(super) fn revision_after_failures(&self) -> Option<u64> {
        let failures = u64::from(self.infrastructure_attempts) + u64::from(self.task_attempts);
        self.study_revision.checked_add(2 * failures)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DecisionRecord {
    pub id: Uuid,
    pub study_id: Uuid,
    pub round_id: Option<Uuid>,
    pub variant_id: Option<Uuid>,
    pub decision: String,
    pub verdict: String,
    pub actor_account_id: Uuid,
    pub actor_token_id: Option<Uuid>,
    pub feedback: Option<String>,
    pub policy_snapshot: Metadata,
    pub created_at: OffsetDateTime,
    pub implementation_task_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub(crate) struct CommentRecord {
    pub id: Uuid,
    pub study_id: Uuid,
    pub round_id: Option<Uuid>,
    pub variant_id: Option<Uuid>,
    pub author_account_id: Uuid,
    pub body: String,
    pub resolved: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

fn decode_json_object(row: &PgRow, column: &str) -> ApiResult<Metadata> {
    let value: Json<Value> = row
        .try_get(column)
        .map_err(|_| ApiError::internal_error())?;
    match value.0 {
        Value::Object(map) => Ok(map),
        _ => Err(ApiError::internal_error()),
    }
}

fn decode_json_array<T: serde::de::DeserializeOwned>(
    row: &PgRow,
    column: &str,
) -> ApiResult<Vec<T>> {
    let value: Json<Value> = row
        .try_get(column)
        .map_err(|_| ApiError::internal_error())?;
    serde_json::from_value(value.0).map_err(|_| ApiError::internal_error())
}

fn parse_revision(raw: i64) -> ApiResult<u64> {
    u64::try_from(raw).map_err(|_| ApiError::internal_error())
}

fn parse_u32(raw: i32) -> ApiResult<u32> {
    u32::try_from(raw).map_err(|_| ApiError::internal_error())
}

fn parse_adapter(raw: &str) -> ApiResult<RendererAdapter> {
    serde_json::from_value(Value::String(raw.to_owned())).map_err(|_| ApiError::internal_error())
}

fn parse_failure_class(raw: Option<&str>) -> ApiResult<Option<atrium_core::FailureClass>> {
    match raw {
        None => Ok(None),
        Some("infrastructure") => Ok(Some(atrium_core::FailureClass::Infrastructure)),
        Some("task_attributable") => Ok(Some(atrium_core::FailureClass::TaskAttributable)),
        Some("review_rejection") => Ok(Some(atrium_core::FailureClass::ReviewRejection)),
        Some("configuration") => Ok(Some(atrium_core::FailureClass::Configuration)),
        Some(_) => Err(ApiError::internal_error()),
    }
}

pub(crate) fn map_study_row(row: &PgRow) -> ApiResult<StudyRecord> {
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let state = atrium_core::design::DesignStudyState::parse(&state_raw)
        .ok_or_else(ApiError::internal_error)?;
    Ok(StudyRecord {
        source_capture_id: row
            .try_get("source_capture_id")
            .map_err(|_| ApiError::internal_error())?,
        source_round_id: row
            .try_get("source_round_id")
            .map_err(|_| ApiError::internal_error())?,
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?,
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        brief: row
            .try_get("brief")
            .map_err(|_| ApiError::internal_error())?,
        state,
        selected_variant_id: row
            .try_get("selected_variant_id")
            .map_err(|_| ApiError::internal_error())?,
        brief_approved_by: row
            .try_get("brief_approved_by")
            .map_err(|_| ApiError::internal_error())?,
        brief_approved_at: row
            .try_get("brief_approved_at")
            .map_err(|_| ApiError::internal_error())?,
        generation_job_id: row
            .try_get("generation_job_id")
            .map_err(|_| ApiError::internal_error())?,
        generation_state: row
            .try_get("generation_state")
            .map_err(|_| ApiError::internal_error())?,
        generation_failure_class: row
            .try_get("generation_failure_class")
            .map_err(|_| ApiError::internal_error())?,
        generation_failure_code: row
            .try_get("generation_failure_code")
            .map_err(|_| ApiError::internal_error())?,
        generation_failure_message: row
            .try_get("generation_failure_message")
            .map_err(|_| ApiError::internal_error())?,
        generation_retryable: row
            .try_get("generation_retryable")
            .map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        revision: parse_revision(
            row.try_get("revision")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
        active_round_id: row
            .try_get("active_round_id")
            .map_err(|_| ApiError::internal_error())?,
    })
}

pub(crate) fn map_round_row(row: &PgRow) -> ApiResult<RoundRecord> {
    let adapter_raw: String = row
        .try_get("adapter")
        .map_err(|_| ApiError::internal_error())?;
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let state = atrium_core::design::DesignRoundState::parse(&state_raw)
        .ok_or_else(ApiError::internal_error)?;
    Ok(RoundRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        round_number: parse_u32(
            row.try_get("round_number")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        previous_round_id: row
            .try_get("previous_round_id")
            .map_err(|_| ApiError::internal_error())?,
        brief_snapshot: row
            .try_get("brief_snapshot")
            .map_err(|_| ApiError::internal_error())?,
        adapter: parse_adapter(&adapter_raw)?,
        adapter_config: decode_json_object(row, "adapter_config")?,
        source_ref: row
            .try_get("source_ref")
            .map_err(|_| ApiError::internal_error())?,
        source_commit: row
            .try_get("source_commit")
            .map_err(|_| ApiError::internal_error())?,
        state,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

pub(crate) fn map_variant_row(row: &PgRow) -> ApiResult<VariantRecord> {
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let state = atrium_core::design::DesignVariantState::parse(&state_raw)
        .ok_or_else(ApiError::internal_error)?;
    let viewport_json: Json<Value> = row
        .try_get("viewport")
        .map_err(|_| ApiError::internal_error())?;
    let viewport: Viewport =
        serde_json::from_value(viewport_json.0).map_err(|_| ApiError::internal_error())?;
    let manifest: Option<Json<Value>> = row
        .try_get("manifest")
        .map_err(|_| ApiError::internal_error())?;
    let manifest = manifest
        .map(|value| serde_json::from_value::<RenderManifest>(value.0))
        .transpose()
        .map_err(|_| ApiError::internal_error())?;
    let adapter_raw: Option<String> = row
        .try_get("renderer_adapter")
        .map_err(|_| ApiError::internal_error())?;
    let renderer_adapter = adapter_raw.as_deref().map(parse_adapter).transpose()?;
    Ok(VariantRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        revision: parse_revision(
            row.try_get("revision")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        round_id: row
            .try_get("round_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_key: row
            .try_get("variant_key")
            .map_err(|_| ApiError::internal_error())?,
        name: row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?,
        viewport,
        route: row
            .try_get("route")
            .map_err(|_| ApiError::internal_error())?,
        theme: row
            .try_get("theme")
            .map_err(|_| ApiError::internal_error())?,
        position: parse_u32(
            row.try_get("position")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        state,
        manifest,
        renderer_adapter,
        renderer_version: row
            .try_get("renderer_version")
            .map_err(|_| ApiError::internal_error())?,
        manifest_artifact_id: row
            .try_get("manifest_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        preview_artifact_id: row
            .try_get("preview_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        screenshot_artifact_id: row
            .try_get("screenshot_artifact_id")
            .map_err(|_| ApiError::internal_error())?,
        warnings: decode_json_array(row, "warnings")?,
        metadata: decode_json_object(row, "metadata")?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

#[allow(clippy::too_many_lines)]
pub(crate) fn map_job_row(row: &PgRow) -> ApiResult<RenderJobRecord> {
    let adapter_raw: String = row
        .try_get("adapter")
        .map_err(|_| ApiError::internal_error())?;
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let state = atrium_core::design::DesignRenderJobState::parse(&state_raw)
        .ok_or_else(ApiError::internal_error)?;
    let payload: &str = row
        .try_get("render_payload")
        .map_err(|_| ApiError::internal_error())?;
    let (payload, result_manifest) = decode_job_evidence(row, serde_json::from_str(payload).ok())?;
    let command = row
        .try_get::<Option<&str>, _>("render_command")
        .map_err(|_| ApiError::internal_error())?
        .and_then(|text| serde_json::from_str::<DesignRenderCommandPayload>(text).ok());
    Ok(RenderJobRecord {
        command_bound: command.is_some() && command == payload,
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        round_id: row
            .try_get("round_id")
            .map_err(|_| ApiError::internal_error())?,
        task_id: row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?,
        auto_generated: row
            .try_get("auto_generated")
            .map_err(|_| ApiError::internal_error())?,
        command_id: row
            .try_get("command_id")
            .map_err(|_| ApiError::internal_error())?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| ApiError::internal_error())?,
        plan_hash: row
            .try_get("plan_hash")
            .map_err(|_| ApiError::internal_error())?,
        request_hash: row
            .try_get("request_hash")
            .map_err(|_| ApiError::internal_error())?,
        request_id: row
            .try_get("request_id")
            .map_err(|_| ApiError::internal_error())?,
        study_revision: parse_revision(
            row.try_get("study_revision")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        adapter: parse_adapter(&adapter_raw)?,
        payload,
        source_commit: row
            .try_get("source_commit")
            .map_err(|_| ApiError::internal_error())?,
        source_ref: row
            .try_get("source_ref")
            .map_err(|_| ApiError::internal_error())?,
        state,
        attempt: parse_u32(
            row.try_get("attempt")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        infrastructure_attempts: parse_u32(
            row.try_get("infrastructure_attempts")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        task_attempts: parse_u32(
            row.try_get("task_attempts")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        failure_class: {
            let raw: Option<String> = row
                .try_get("failure_class")
                .map_err(|_| ApiError::internal_error())?;
            parse_failure_class(raw.as_deref())?
        },
        failure_code: row
            .try_get("failure_code")
            .map_err(|_| ApiError::internal_error())?,
        failure_message: row
            .try_get("failure_message")
            .map_err(|_| ApiError::internal_error())?,
        retryable: row
            .try_get("retryable")
            .map_err(|_| ApiError::internal_error())?,
        result_manifest,
        warnings: decode_json_array(row, "warnings")?,
        adapter_versions: decode_json_array(row, "adapter_versions")?,
        artifact_refs: decode_json_array(row, "artifact_refs")?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        started_at: row
            .try_get("started_at")
            .map_err(|_| ApiError::internal_error())?,
        finished_at: row
            .try_get("finished_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

pub(crate) fn map_decision_row(row: &PgRow) -> ApiResult<DecisionRecord> {
    Ok(DecisionRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        round_id: row
            .try_get("round_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?,
        decision: row
            .try_get("decision")
            .map_err(|_| ApiError::internal_error())?,
        verdict: row
            .try_get("verdict")
            .map_err(|_| ApiError::internal_error())?,
        actor_account_id: row
            .try_get("actor_account_id")
            .map_err(|_| ApiError::internal_error())?,
        actor_token_id: row
            .try_get("actor_token_id")
            .map_err(|_| ApiError::internal_error())?,
        feedback: row
            .try_get("feedback")
            .map_err(|_| ApiError::internal_error())?,
        policy_snapshot: decode_json_object(row, "policy_snapshot")?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        implementation_task_id: row
            .try_get("implementation_task_id")
            .map_err(|_| ApiError::internal_error())?,
    })
}

pub(crate) fn map_comment_row(row: &PgRow) -> ApiResult<CommentRecord> {
    Ok(CommentRecord {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        round_id: row
            .try_get("round_id")
            .map_err(|_| ApiError::internal_error())?,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?,
        author_account_id: row
            .try_get("author_account_id")
            .map_err(|_| ApiError::internal_error())?,
        body: row
            .try_get("body")
            .map_err(|_| ApiError::internal_error())?,
        resolved: row
            .try_get("resolved")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn timestamp_from_option(value: Option<OffsetDateTime>) -> ApiResult<Option<Timestamp>> {
    value.map(timestamp_from_datetime).transpose()
}

pub(crate) fn contract_legacy_study_status(
    state: atrium_core::design::DesignStudyState,
) -> DesignStudyStatus {
    match state.legacy_status() {
        "draft" => DesignStudyStatus::Draft,
        "brief_ready" => DesignStudyStatus::BriefReady,
        "rendering" => DesignStudyStatus::Rendering,
        "awaiting_decision" => DesignStudyStatus::AwaitingDecision,
        "approved" => DesignStudyStatus::Approved,
        "failed" => DesignStudyStatus::Failed,
        _ => DesignStudyStatus::Rejected,
    }
}

pub(crate) fn contract_study_state(
    state: atrium_core::design::DesignStudyState,
) -> DesignStudyState {
    match state {
        atrium_core::design::DesignStudyState::Draft => DesignStudyState::Draft,
        atrium_core::design::DesignStudyState::BriefApproved => DesignStudyState::BriefApproved,
        atrium_core::design::DesignStudyState::Generating => DesignStudyState::Generating,
        atrium_core::design::DesignStudyState::Rendering => DesignStudyState::Rendering,
        atrium_core::design::DesignStudyState::VariantsReady => DesignStudyState::VariantsReady,
        atrium_core::design::DesignStudyState::RevisionRequested => {
            DesignStudyState::RevisionRequested
        }
        atrium_core::design::DesignStudyState::Approved => DesignStudyState::Approved,
        atrium_core::design::DesignStudyState::Rejected => DesignStudyState::Rejected,
        atrium_core::design::DesignStudyState::GenerationFailed => {
            DesignStudyState::GenerationFailed
        }
        atrium_core::design::DesignStudyState::Archived => DesignStudyState::Archived,
    }
}

fn contract_generation_state(
    raw: Option<&str>,
) -> ApiResult<Option<atrium_core::design::DesignGenerationJobState>> {
    raw.map(|value| {
        atrium_core::design::DesignGenerationJobState::parse(value)
            .ok_or_else(ApiError::internal_error)
    })
    .transpose()
}

fn contract_generation_job_state(
    state: atrium_core::design::DesignGenerationJobState,
) -> WireGenerationJobState {
    match state {
        atrium_core::design::DesignGenerationJobState::Queued => WireGenerationJobState::Queued,
        atrium_core::design::DesignGenerationJobState::Running => WireGenerationJobState::Running,
        atrium_core::design::DesignGenerationJobState::Succeeded => {
            WireGenerationJobState::Succeeded
        }
        atrium_core::design::DesignGenerationJobState::Failed => WireGenerationJobState::Failed,
        atrium_core::design::DesignGenerationJobState::Cancelled => {
            WireGenerationJobState::Cancelled
        }
    }
}

fn contract_round_state(state: atrium_core::design::DesignRoundState) -> DesignRoundState {
    match state {
        atrium_core::design::DesignRoundState::Draft => DesignRoundState::Draft,
        atrium_core::design::DesignRoundState::BriefReady => DesignRoundState::BriefReady,
        atrium_core::design::DesignRoundState::RenderRequested => DesignRoundState::RenderRequested,
        atrium_core::design::DesignRoundState::Rendering => DesignRoundState::Rendering,
        atrium_core::design::DesignRoundState::Ready => DesignRoundState::Ready,
        atrium_core::design::DesignRoundState::Failed => DesignRoundState::Failed,
        atrium_core::design::DesignRoundState::Superseded => DesignRoundState::Superseded,
    }
}

fn contract_variant_state(state: atrium_core::design::DesignVariantState) -> DesignVariantState {
    match state {
        atrium_core::design::DesignVariantState::Pending => DesignVariantState::Pending,
        atrium_core::design::DesignVariantState::Ready => DesignVariantState::Ready,
        atrium_core::design::DesignVariantState::Approved => DesignVariantState::Approved,
        atrium_core::design::DesignVariantState::Rejected => DesignVariantState::Rejected,
        atrium_core::design::DesignVariantState::Superseded => DesignVariantState::Superseded,
    }
}

fn contract_variant_legacy_status(
    state: atrium_core::design::DesignVariantState,
) -> DesignVariantStatus {
    match state.legacy_status() {
        "pending" => DesignVariantStatus::Pending,
        "ready" => DesignVariantStatus::Ready,
        "approved" => DesignVariantStatus::Approved,
        _ => DesignVariantStatus::Rejected,
    }
}

fn contract_job_state(state: atrium_core::design::DesignRenderJobState) -> WireJobState {
    match state {
        atrium_core::design::DesignRenderJobState::Queued => WireJobState::Queued,
        atrium_core::design::DesignRenderJobState::Running => WireJobState::Running,
        atrium_core::design::DesignRenderJobState::Succeeded => WireJobState::Succeeded,
        atrium_core::design::DesignRenderJobState::Failed => WireJobState::Failed,
        atrium_core::design::DesignRenderJobState::Cancelled => WireJobState::Cancelled,
    }
}

fn contract_decision_kind(raw: &str) -> ApiResult<DesignDecisionKind> {
    match raw {
        "approve_brief" => Ok(DesignDecisionKind::ApproveBrief),
        "approve_variant" => Ok(DesignDecisionKind::ApproveVariant),
        "reject_variant" => Ok(DesignDecisionKind::RejectVariant),
        "request_revision" => Ok(DesignDecisionKind::RequestRevision),
        _ => Err(ApiError::internal_error()),
    }
}

fn contract_failure_class(class: atrium_core::FailureClass) -> FailureClass {
    match class {
        atrium_core::FailureClass::Infrastructure => FailureClass::Infrastructure,
        atrium_core::FailureClass::TaskAttributable => FailureClass::TaskAttributable,
        atrium_core::FailureClass::ReviewRejection => FailureClass::ReviewRejection,
        atrium_core::FailureClass::Configuration => FailureClass::Configuration,
    }
}

pub(crate) fn study_view(record: &StudyRecord) -> ApiResult<DesignStudyDetailView> {
    Ok(DesignStudyDetailView {
        id: DesignStudyId::from_uuid(record.id),
        project_id: ProjectId::from_uuid(record.project_id),
        task_id: record.task_id.map(TaskId::from_uuid),
        title: record.title.clone(),
        brief: record.brief.clone(),
        status: contract_legacy_study_status(record.state),
        state: contract_study_state(record.state),
        selected_variant_id: record.selected_variant_id.map(DesignVariantId::from_uuid),
        brief_approved_by: record.brief_approved_by.map(AccountId::from_uuid),
        brief_approved_at: timestamp_from_option(record.brief_approved_at)?,
        active_round_id: record.active_round_id.map(DesignRoundId::from_uuid),
        render_availability: None,
        generation_job_id: record
            .generation_job_id
            .map(DesignGenerationJobId::from_uuid),
        generation_state: contract_generation_state(record.generation_state.as_deref())?
            .map(contract_generation_job_state),
        generation_failure_class: parse_failure_class(record.generation_failure_class.as_deref())?
            .map(contract_failure_class),
        generation_failure_code: record.generation_failure_code.clone(),
        generation_failure_message: record.generation_failure_message.clone(),
        generation_retryable: record.generation_retryable,
        created_by: AccountId::from_uuid(record.created_by),
        revision: record.revision,
        created_at: timestamp_from_datetime(record.created_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
    })
}

pub(crate) fn round_view(record: &RoundRecord) -> ApiResult<DesignRoundView> {
    Ok(DesignRoundView {
        id: DesignRoundId::from_uuid(record.id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        round_number: record.round_number,
        previous_round_id: record.previous_round_id.map(DesignRoundId::from_uuid),
        brief_snapshot: record.brief_snapshot.clone(),
        adapter: record.adapter,
        adapter_config: record.adapter_config.clone(),
        source_ref: record.source_ref.clone(),
        source_commit: record.source_commit.clone(),
        state: contract_round_state(record.state),
        created_at: timestamp_from_datetime(record.created_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
    })
}

pub(crate) fn variant_view(record: &VariantRecord) -> ApiResult<DesignVariantDetailView> {
    Ok(DesignVariantDetailView {
        id: DesignVariantId::from_uuid(record.id),
        revision: record.revision,
        study_id: DesignStudyId::from_uuid(record.study_id),
        round_id: DesignRoundId::from_uuid(record.round_id),
        variant_key: record.variant_key.clone(),
        name: record.name.clone(),
        viewport: record.viewport.clone(),
        route: record.route.clone(),
        theme: record.theme.clone(),
        position: record.position,
        status: contract_variant_legacy_status(record.state),
        state: contract_variant_state(record.state),
        manifest: record.manifest.clone(),
        renderer_adapter: record.renderer_adapter,
        renderer_version: record.renderer_version.clone(),
        manifest_artifact_id: record.manifest_artifact_id.map(ArtifactId::from_uuid),
        preview_artifact_id: record.preview_artifact_id.map(ArtifactId::from_uuid),
        screenshot_artifact_id: record.screenshot_artifact_id.map(ArtifactId::from_uuid),
        warnings: record.warnings.clone(),
        metadata: record.metadata.clone(),
        created_at: timestamp_from_datetime(record.created_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
    })
}

/// A malformed manifest cannot be presented as a successful render or used
/// to reconstruct one. Keep the row and its identifiers for isolation/audit.
pub(super) fn decode_job_evidence<T>(
    row: &PgRow,
    payload: Option<T>,
) -> ApiResult<(Option<T>, Option<RenderManifest>)> {
    let manifest: Option<&str> = row
        .try_get("result_manifest")
        .map_err(|_| ApiError::internal_error())?;
    match manifest.map(serde_json::from_str).transpose() {
        Ok(decoded) => Ok((payload, decoded)),
        Err(_) => Ok((None, None)),
    }
}

pub(crate) fn job_view(record: &RenderJobRecord) -> ApiResult<DesignRenderJobView> {
    let payload = super::service::checked_render_plan(record).ok_or_else(|| {
        crate::api::http::conflict_error(
            "This render plan could not be verified. Request a new render.",
        )
    })?;
    Ok(DesignRenderJobView {
        id: DesignRenderJobId::from_uuid(record.id),
        project_id: ProjectId::from_uuid(record.project_id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        round_id: DesignRoundId::from_uuid(record.round_id),
        task_id: record.task_id.map(TaskId::from_uuid),
        command_id: record.command_id.map(CommandId::from_uuid),
        idempotency_key: record.idempotency_key.clone(),
        request_id: RenderRequestId::from_uuid(record.request_id),
        adapter: record.adapter,
        adapter_config: payload.adapter_config.clone(),
        source_commit: record.source_commit.clone(),
        source_ref: record.source_ref.clone(),
        variants: payload.variants.clone(),
        limits: payload.limits.clone(),
        output_prefix: payload.output_prefix.clone(),
        state: contract_job_state(record.state),
        attempt: record.attempt,
        infrastructure_attempts: record.infrastructure_attempts,
        task_attempts: record.task_attempts,
        failure_class: record.failure_class.map(contract_failure_class),
        failure_code: record.failure_code.clone(),
        failure_message: record.failure_message.clone(),
        retryable: record.retryable,
        result_manifest: record.result_manifest.clone(),
        warnings: record.warnings.clone(),
        adapter_versions: record.adapter_versions.clone(),
        artifact_refs: record.artifact_refs.clone(),
        created_by: AccountId::from_uuid(record.created_by),
        created_at: timestamp_from_datetime(record.created_at)?,
        started_at: timestamp_from_option(record.started_at)?,
        finished_at: timestamp_from_option(record.finished_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
    })
}

pub(crate) fn decision_view(record: &DecisionRecord) -> ApiResult<DesignDecisionDetailView> {
    let decided_via = if record.actor_token_id.is_some() {
        "pat".to_owned()
    } else {
        "session".to_owned()
    };
    Ok(DesignDecisionDetailView {
        id: DesignDecisionId::from_uuid(record.id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        round_id: record.round_id.map(DesignRoundId::from_uuid),
        variant_id: record.variant_id.map(DesignVariantId::from_uuid),
        decision: contract_decision_kind(&record.decision)?,
        verdict: record.verdict.clone(),
        decided_by: AccountId::from_uuid(record.actor_account_id),
        decided_via,
        feedback: record.feedback.clone(),
        implementation_task_id: record.implementation_task_id.map(TaskId::from_uuid),
        policy_snapshot: record.policy_snapshot.clone(),
        created_at: timestamp_from_datetime(record.created_at)?,
    })
}

pub(crate) fn comment_view(record: &CommentRecord) -> ApiResult<DesignCommentView> {
    Ok(DesignCommentView {
        id: DesignCommentId::from_uuid(record.id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        round_id: record.round_id.map(DesignRoundId::from_uuid),
        variant_id: record.variant_id.map(DesignVariantId::from_uuid),
        author_account_id: AccountId::from_uuid(record.author_account_id),
        body: record.body.clone(),
        resolved: record.resolved,
        created_at: timestamp_from_datetime(record.created_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
    })
}

/// Handoff row joined with implementation task/reference data.
#[derive(Debug, Clone)]
pub(crate) struct HandoffRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub study_id: Uuid,
    pub variant_id: Uuid,
    pub decision_id: Uuid,
    pub implementation_task_id: Uuid,
    pub idempotency_key: String,
    pub request_hash: String,
    pub pending_rebuild: bool,
    pub created_by: Uuid,
    pub created_at: OffsetDateTime,
    pub references: Vec<DesignHandoffReferenceView>,
}

pub(crate) fn handoff_view(record: &HandoffRecord) -> ApiResult<DesignHandoffView> {
    Ok(DesignHandoffView {
        id: DesignHandoffId::from_uuid(record.id),
        project_id: ProjectId::from_uuid(record.project_id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        variant_id: DesignVariantId::from_uuid(record.variant_id),
        decision_id: DesignDecisionId::from_uuid(record.decision_id),
        implementation_task_id: TaskId::from_uuid(record.implementation_task_id),
        idempotency_key: record.idempotency_key.clone(),
        pending_rebuild: record.pending_rebuild,
        references: record.references.clone(),
        created_by: AccountId::from_uuid(record.created_by),
        created_at: timestamp_from_datetime(record.created_at)?,
    })
}
