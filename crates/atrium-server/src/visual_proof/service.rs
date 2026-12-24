//! Visual proof services: prompt evidence loading, proof compare read models, project proof
//! overview and transactional worker proof round creation (P5-06).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use atrium_contracts::capture::{
    Annotation, AnnotationShape, CaptureKind, RoundArtifact, RoundKind,
};
use atrium_contracts::common::{ActorKind, ActorRef, TokenUsage};
use atrium_contracts::domain::{
    FailureClass as WireFailureClass, FailureReason as WireFailureReason, ReviewFinding,
    ReviewVerdict as WireReviewVerdict, RunStatus as WireRunStatus, TaskKind,
};
use atrium_contracts::ids::{
    AgentInstanceId, ArtifactId, CaptureId, ProjectId, RoundId, RunId, TaskId, TemporaryAgentId,
    WorkerId,
};
use atrium_contracts::proof::{
    MAX_PROOF_COMPARE_ROUNDS, ProofAnnotationDiffView, ProofArtifactView, ProofRoundCreatedPayload,
    ProofRoundRunEvidencePayload, ProofRoundUploadResponse, VisualProofCompareView,
    VisualProofProjectView, VisualProofRoundView, VisualProofTaskSummaryView, VisualProofTaskView,
};
use atrium_contracts::reviews::{ReviewDecisionView, ReviewSummaryView};
use atrium_contracts::runs::{RunView, VerifyResultView};
use atrium_contracts::validation::Validate;
use atrium_contracts::visual::{CaptureView, NeedsAttentionReason, RoundView};
use atrium_core::prompt::{PromptCaps, VisualContext};
use atrium_core::redaction::RedactionConfig;
use atrium_core::visual as core_visual;
use atrium_core::visual_evidence as core_evidence;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{map_queue_error, record_audit_in_tx};
use crate::api::http::{body_validation_failed, database_error, timestamp_from_datetime};
use crate::artifacts::ArtifactService;
use crate::audit::{AuditActor, AuditRecord};
use crate::auth::RequestContext;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::{NewEvent, QueueActor, QueueService, RunRecord, append_event_in_tx};
use crate::visual::repo;
use crate::visual::{ProofRoundArtifactInput, ProofRoundInput, create_proof_round_in_tx};

const MAX_PROJECT_PROOF_TASKS: usize = 100;
const PROOF_ROUND_METADATA_CHARS: usize = 4000;

/// Loaded prompt evidence for a task's visual intake captures.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualPromptEvidence {
    /// Pure capture/annotation model built from persisted intake/revision rounds.
    pub captures: Vec<core_evidence::VisualEvidenceCapture>,
    /// Prompt renderer compatible visual contexts (delimited/capped by the P2-05 renderer).
    pub prompt_context: Vec<VisualContext>,
    /// Standalone bounded, delimited JSON evidence block with `[V#]` citations.
    pub block: core_evidence::VisualEvidenceBlock,
}

/// Validated worker proof upload scope derived from the active command/lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerProofContext {
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task.
    pub task_id: Uuid,
    /// Run that produced the proof.
    pub run_id: Uuid,
    /// Worker bound to the agent token and lease.
    pub worker_id: Uuid,
    /// Active worker command id.
    pub command_id: Uuid,
    /// Active lease id.
    pub lease_id: Uuid,
    /// Capture linked to the proof round chain.
    pub capture_id: Uuid,
    /// Linked capture media kind (annotation timecode validation).
    pub capture_kind: CaptureKind,
    /// Linked capture video duration when applicable.
    pub capture_duration_ms: Option<u64>,
}

/// Input for transactional worker proof round creation.
pub struct NewWorkerProofRoundInput<'a> {
    /// Owning project (from the validated lease).
    pub project_id: Uuid,
    /// Owning task (from the validated lease).
    pub task_id: Uuid,
    /// Owning run (from route/lease).
    pub run_id: Uuid,
    /// Linked capture id (validated same project/task chain).
    pub capture_id: Uuid,
    /// Bound worker id.
    pub worker_id: Uuid,
    /// Active worker command id.
    pub command_id: Uuid,
    /// Active lease id.
    pub lease_id: Uuid,
    /// Active lease credential (never logged/audited).
    pub lease_token: &'a str,
    /// Agent token id when known.
    pub agent_token_id: Option<Uuid>,
    /// Optional plain-text summary.
    pub summary: Option<String>,
    /// Optional source client label.
    pub source_client: Option<String>,
    /// Sanitized proof annotations.
    pub annotations: Vec<Annotation>,
    /// Stored artifact references (already persisted via P4-01).
    pub artifacts: Vec<ProofRoundArtifactInput>,
    /// Request correlation context for audit.
    pub context: &'a RequestContext,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

/// Deterministic SHA-256 hex helper shared with worker upload request hashing.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

/// Loads the task's project id or returns `404 not_found`.
///
/// # Errors
///
/// Returns database/not-found errors.
pub async fn task_project_id(state: &AppState, task_id: Uuid) -> ApiResult<Uuid> {
    let row = sqlx::query("SELECT project_id FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    row.try_get("project_id")
        .map_err(|_| ApiError::internal_error())
}

fn capture_kind_label(kind: CaptureKind) -> &'static str {
    match kind {
        CaptureKind::Screenshot => "screenshot",
        CaptureKind::Video => "video",
        CaptureKind::Trace => "trace",
    }
}

fn annotation_shape_label(shape: &AnnotationShape) -> &'static str {
    match shape {
        AnnotationShape::Rectangle { .. } => "rectangle",
        AnnotationShape::Ellipse { .. } => "ellipse",
        AnnotationShape::Arrow { .. } => "arrow",
        AnnotationShape::Freehand { .. } => "freehand",
        AnnotationShape::Pin { .. } => "pin",
    }
}

fn annotation_to_evidence(
    annotation: &Annotation,
) -> ApiResult<core_evidence::VisualEvidenceAnnotation> {
    Ok(core_evidence::VisualEvidenceAnnotation {
        id: annotation.id.to_string(),
        annotation_type: annotation_shape_label(&annotation.shape).to_owned(),
        geometry: serde_json::to_value(&annotation.shape)
            .map_err(|_| ApiError::internal_error())?,
        style: serde_json::to_value(&annotation.style).map_err(|_| ApiError::internal_error())?,
        time: annotation
            .time
            .as_ref()
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| ApiError::internal_error())?,
        note: annotation.note.clone(),
    })
}

fn annotations_to_evidence(
    annotations: &[Annotation],
) -> ApiResult<Vec<core_evidence::VisualEvidenceAnnotation>> {
    annotations
        .iter()
        .map(annotation_to_evidence)
        .collect::<ApiResult<Vec<_>>>()
}

/// Loads the active (intake/revision) capture evidence for a task in its project only.
///
/// Proof rounds are excluded from the first-prompt context; captures from other projects are
/// ignored defensively even if a corrupted link exists. Trace excerpts are read from stored
/// scrubbed JSON artifacts through the shared content-addressed store best-effort; read failures
/// never fail prompt assembly or leak content.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_task_visual_evidence(
    state: &AppState,
    task_id: Uuid,
    limits: &core_evidence::VisualEvidenceLimits,
) -> ApiResult<Vec<core_evidence::VisualEvidenceCapture>> {
    let project_id = task_project_id(state, task_id).await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let rounds = repo::load_rounds_for_task(&mut connection, task_id).await?;
    let redaction = RedactionConfig::default();
    let mut captures = Vec::new();
    let mut seen_captures = BTreeSet::new();
    for round in rounds {
        if round.kind == RoundKind::Proof {
            continue;
        }
        if !seen_captures.insert(round.capture_id) {
            continue;
        }
        if captures.len() >= limits.max_captures {
            break;
        }
        let Some(row) = repo::load_capture_row(&mut connection, round.capture_id).await? else {
            continue;
        };
        if row.project_id != project_id {
            continue;
        }
        let capture_view = repo::capture_view_from_row(&mut connection, &row).await?;
        let mut annotations = Vec::with_capacity(capture_view.capture.annotations.len());
        for annotation in &capture_view.capture.annotations {
            annotations.push(annotation_to_evidence(annotation)?);
        }
        let trace_artifact_id = row.trace_artifact_id.or_else(|| {
            (row.kind == CaptureKind::Trace && row.media_mime == "application/json")
                .then_some(row.media_artifact_id)
        });
        let trace_entries = load_trace_excerpts(state, trace_artifact_id, limits, &redaction)
            .await
            .unwrap_or_default();
        captures.push(core_evidence::VisualEvidenceCapture {
            capture_id: row.id.to_string(),
            round_id: Some(round.id.to_string()),
            kind: capture_kind_label(row.kind).to_owned(),
            url: capture_view.capture.url.clone(),
            page_title: capture_view.capture.page_title.clone(),
            summary: capture_view.capture.summary.clone(),
            viewport: None,
            media_width: Some(row.media_width),
            media_height: Some(row.media_height),
            media_duration_ms: row.duration_ms,
            annotations,
            trace_entries,
        });
    }
    Ok(captures)
}

async fn load_trace_excerpts(
    state: &AppState,
    artifact_id: Option<Uuid>,
    limits: &core_evidence::VisualEvidenceLimits,
    redaction: &RedactionConfig,
) -> Option<Vec<core_evidence::VisualEvidenceTraceEntry>> {
    let artifact_id = artifact_id?;
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let record = service.get_artifact(artifact_id).await.ok().flatten()?;
    if record.is_deleted() || record.mime != "application/json" {
        return None;
    }
    let bytes = state
        .artifact_store()
        .read_blob_verified(&record.storage_key, &record.sha256, Some(record.size_bytes))
        .ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    Some(core_evidence::select_trace_excerpts(&value, limits, redaction).entries)
}

/// Builds the prompt evidence model, prompt renderer contexts and standalone delimited block.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_visual_prompt_evidence(
    state: &AppState,
    task_id: Uuid,
    limits: &core_evidence::VisualEvidenceLimits,
) -> ApiResult<VisualPromptEvidence> {
    let captures = load_task_visual_evidence(state, task_id, limits).await?;
    let redaction = RedactionConfig::default();
    let prompt_context = core_evidence::to_prompt_visual_context(&captures, limits, &redaction);
    let block = core_evidence::render_visual_evidence_block(&captures, limits, &redaction);
    Ok(VisualPromptEvidence {
        captures,
        prompt_context,
        block,
    })
}

/// Loads prompt renderer visual contexts for a task using the P2-05 prompt caps.
///
/// # Errors
///
/// Returns database/internal errors.
pub async fn load_prompt_visual_context(
    state: &AppState,
    task_id: Uuid,
    caps: &PromptCaps,
) -> ApiResult<Vec<VisualContext>> {
    let limits = core_evidence::VisualEvidenceLimits::from_prompt_caps(caps);
    let captures = load_task_visual_evidence(state, task_id, &limits).await?;
    Ok(core_evidence::to_prompt_visual_context(
        &captures,
        &limits,
        &RedactionConfig::default(),
    ))
}

async fn cached_capture_view(
    connection: &mut PgConnection,
    cache: &mut HashMap<Uuid, Option<CaptureView>>,
    capture_id: Uuid,
) -> ApiResult<Option<CaptureView>> {
    if let Some(cached) = cache.get(&capture_id) {
        return Ok(cached.clone());
    }
    let view = repo::load_capture_view(&mut *connection, capture_id).await?;
    cache.insert(capture_id, view.clone());
    Ok(view)
}

async fn load_proof_annotations(
    connection: &mut PgConnection,
    round_id: Uuid,
) -> ApiResult<Vec<Annotation>> {
    let value: Option<Value> = sqlx::query_scalar(
        "SELECT annotations FROM visual_proof_round_metadata WHERE round_id = $1",
    )
    .bind(round_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    serde_json::from_value::<Vec<Annotation>>(value).map_err(|_| ApiError::internal_error())
}

async fn resolve_artifact_views(
    connection: &mut PgConnection,
    artifacts: &[RoundArtifact],
) -> ApiResult<Vec<ProofArtifactView>> {
    let mut views = Vec::with_capacity(artifacts.len().min(64));
    for artifact in artifacts.iter().take(64) {
        let artifact_id = artifact.artifact_id.as_uuid();
        let row = sqlx::query(
            "SELECT filename, mime, size_bytes, deleted_at, purged_at, metadata \
             FROM artifacts WHERE id = $1",
        )
        .bind(artifact_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
        if let Some(row) = row {
            let filename: String = row
                .try_get("filename")
                .map_err(|_| ApiError::internal_error())?;
            let mime: String = row
                .try_get("mime")
                .map_err(|_| ApiError::internal_error())?;
            let size_raw: i64 = row
                .try_get("size_bytes")
                .map_err(|_| ApiError::internal_error())?;
            let deleted_at: Option<OffsetDateTime> = row
                .try_get("deleted_at")
                .map_err(|_| ApiError::internal_error())?;
            let purged_at: Option<OffsetDateTime> = row
                .try_get("purged_at")
                .map_err(|_| ApiError::internal_error())?;
            let metadata: Value = row
                .try_get("metadata")
                .map_err(|_| ApiError::internal_error())?;
            let media = metadata.get("media");
            views.push(ProofArtifactView {
                kind: artifact.kind,
                artifact_id: artifact.artifact_id,
                sha256: artifact.sha256.clone(),
                filename,
                mime,
                size_bytes: u64::try_from(size_raw).unwrap_or(0),
                width: media
                    .and_then(|media| media.get("width"))
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok()),
                height: media
                    .and_then(|media| media.get("height"))
                    .and_then(Value::as_u64)
                    .and_then(|value| u32::try_from(value).ok()),
                available: deleted_at.is_none() && purged_at.is_none(),
            });
        } else {
            views.push(ProofArtifactView {
                kind: artifact.kind,
                artifact_id: artifact.artifact_id,
                sha256: artifact.sha256.clone(),
                filename: String::new(),
                mime: "application/octet-stream".to_owned(),
                size_bytes: 0,
                width: None,
                height: None,
                available: false,
            });
        }
    }
    Ok(views)
}

fn round_row_to_chain_item(row: &repo::RoundRow) -> core_visual::RoundChainItem {
    let kind = match row.kind {
        RoundKind::Intake => core_visual::VisualRoundKind::Intake,
        RoundKind::Proof => core_visual::VisualRoundKind::Proof,
        RoundKind::Revision => core_visual::VisualRoundKind::Revision,
    };
    core_visual::RoundChainItem {
        id: row.id.to_string(),
        task_id: row.task_id.map(|id| id.to_string()),
        kind,
        round_number: row.round_number,
        previous_round_id: row.previous_round_id.map(|id| id.to_string()),
        created_at_ms: i64::try_from(row.created_at.unix_timestamp_nanos() / 1_000_000)
            .unwrap_or(0),
    }
}

fn task_row_to_view(row: &sqlx::postgres::PgRow) -> ApiResult<VisualProofTaskView> {
    let kind_raw: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    let kind = crate::queue::parse_task_kind(&kind_raw).ok_or_else(ApiError::internal_error)?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let status =
        crate::queue::parse_task_status(&status_raw).ok_or_else(ApiError::internal_error)?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(VisualProofTaskView {
        id: TaskId::from_uuid(row.try_get("id").map_err(|_| ApiError::internal_error())?),
        project_id: ProjectId::from_uuid(
            row.try_get("project_id")
                .map_err(|_| ApiError::internal_error())?,
        ),
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        kind: TaskKind::from(kind),
        status: atrium_contracts::domain::TaskStatus::from(status),
        priority: row
            .try_get("priority")
            .map_err(|_| ApiError::internal_error())?,
        role_key: row
            .try_get("role_key")
            .map_err(|_| ApiError::internal_error())?,
        revision: u64::try_from(revision_raw).unwrap_or(0),
        needs_attention_reason: row
            .try_get("needs_attention_reason")
            .map_err(|_| ApiError::internal_error())?,
    })
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn usage_view(
    tokens_in: Option<i64>,
    tokens_out: Option<i64>,
    cost_usd: Option<f64>,
) -> Option<TokenUsage> {
    if tokens_in.is_none() && tokens_out.is_none() && cost_usd.is_none() {
        return None;
    }
    Some(TokenUsage {
        input_tokens: u64::try_from(tokens_in.unwrap_or(0).max(0)).unwrap_or(0),
        output_tokens: u64::try_from(tokens_out.unwrap_or(0).max(0)).unwrap_or(0),
        cost_micros: cost_usd
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map_or(0, |value| (value * 1_000_000.0).round() as u64),
    })
}

fn run_view_from_record(run: &RunRecord, project_id: Uuid) -> ApiResult<RunView> {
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

fn review_decision_view_local(
    record: &crate::queue::ReviewDecisionRecord,
) -> ApiResult<ReviewDecisionView> {
    crate::review::review_decision_view(record).map_err(map_queue_error)
}

/// Loads the full proof comparison read model for a task.
///
/// # Errors
///
/// Returns database/internal/not-found errors.
#[allow(clippy::too_many_lines)]
pub async fn load_task_proof_compare(
    state: &AppState,
    task_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<VisualProofCompareView> {
    let task_row = sqlx::query(
        "SELECT id, project_id, title, kind, status, priority, role_key, revision, \
                needs_attention_reason FROM tasks WHERE id = $1",
    )
    .bind(task_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(task_row) = task_row else {
        return Err(ApiError::not_found());
    };
    let task = task_row_to_view(&task_row)?;
    let project_id = task.project_id.as_uuid();
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let round_rows = repo::load_rounds_for_task(&mut connection, task_id).await?;
    let chain: Vec<core_visual::RoundChainItem> =
        round_rows.iter().map(round_row_to_chain_item).collect();
    let chain_valid = core_visual::validate_round_chain(&chain).is_empty();
    let selection = core_visual::select_proof_compare(&chain);
    let original_round_id = selection
        .original_round_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let latest_proof_round_id = selection
        .latest_proof_round_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok());

    let mut round_views: BTreeMap<Uuid, RoundView> = BTreeMap::new();
    for row in &round_rows {
        round_views.insert(
            row.id,
            repo::round_view_from_row(&mut connection, row).await?,
        );
    }
    let original_round = original_round_id.and_then(|id| round_views.get(&id).cloned());
    let latest_proof_round = latest_proof_round_id.and_then(|id| round_views.get(&id).cloned());

    let mut capture_cache: HashMap<Uuid, Option<CaptureView>> = HashMap::new();
    let original_capture = if let Some(round) = &original_round {
        cached_capture_view(
            &mut connection,
            &mut capture_cache,
            round.round.capture_id.as_uuid(),
        )
        .await?
    } else {
        None
    };
    let original_annotations = original_capture
        .as_ref()
        .map_or_default(|capture| capture.capture.annotations.clone());
    let proof_annotations = if let Some(round) = &latest_proof_round {
        load_proof_annotations(&mut connection, round.round.id.as_uuid()).await?
    } else {
        Vec::new()
    };

    // Build bounded round history (oldest-first), always retaining original/latest proof when
    // the chain exceeds the history cap.
    let mut included_ids: BTreeSet<Uuid> = BTreeSet::new();
    for row in round_rows.iter().rev().take(MAX_PROOF_COMPARE_ROUNDS) {
        included_ids.insert(row.id);
    }
    if let Some(id) = original_round_id {
        included_ids.insert(id);
    }
    if let Some(id) = latest_proof_round_id {
        included_ids.insert(id);
    }
    let mut rounds = Vec::with_capacity(included_ids.len());
    for row in &round_rows {
        if !included_ids.contains(&row.id) {
            continue;
        }
        let Some(round_view) = round_views.get(&row.id) else {
            continue;
        };
        let annotations = if row.kind == RoundKind::Proof {
            load_proof_annotations(&mut connection, row.id).await?
        } else {
            cached_capture_view(&mut connection, &mut capture_cache, row.capture_id)
                .await?
                .map_or_default(|capture| capture.capture.annotations.clone())
        };
        let artifact_details =
            resolve_artifact_views(&mut connection, &round_view.round.artifacts).await?;
        rounds.push(VisualProofRoundView {
            round: round_view.clone(),
            annotations,
            artifact_details,
            is_original: Some(row.id) == original_round_id,
            is_latest_proof: Some(row.id) == latest_proof_round_id,
        });
    }

    let original_artifacts = if let Some(round) = &original_round {
        resolve_artifact_views(&mut connection, &round.round.artifacts).await?
    } else {
        Vec::new()
    };
    let proof_artifacts = if let Some(round) = &latest_proof_round {
        resolve_artifact_views(&mut connection, &round.round.artifacts).await?
    } else {
        Vec::new()
    };
    let confirmations = if let Some(round) = &latest_proof_round {
        repo::load_confirmations_for_round(&mut connection, round.round.id.as_uuid()).await?
    } else {
        Vec::new()
    };

    let original_evidence = annotations_to_evidence(&original_annotations)?;
    let proof_evidence = annotations_to_evidence(&proof_annotations)?;
    let limits = core_evidence::VisualEvidenceLimits::default();
    let redaction = RedactionConfig::default();
    let model = core_evidence::build_proof_compare_model(
        &core_evidence::ProofCompareInput {
            original_round_id: selection.original_round_id.clone(),
            latest_proof_round_id: selection.latest_proof_round_id.clone(),
            latest_round_id: selection.latest_round_id.clone(),
            chain_valid,
            original_annotations: original_evidence,
            proof_annotations: proof_evidence,
            confirmation_count: u32::try_from(confirmations.len()).unwrap_or(u32::MAX),
        },
        &limits,
        &redaction,
    );
    let annotation_diff = ProofAnnotationDiffView {
        original_count: model.annotation_diff.original_count,
        proof_count: model.annotation_diff.proof_count,
        added_notes: model.annotation_diff.added_notes.clone(),
        removed_notes: model.annotation_diff.removed_notes.clone(),
        persisting_notes: model.annotation_diff.persisting_notes.clone(),
        truncated: model.annotation_diff.truncated,
    };

    // Latest run verify/review context.
    let run_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM runs WHERE task_id = $1 \
         ORDER BY attempt_number DESC, created_at DESC, id DESC LIMIT 1",
    )
    .bind(task_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let mut latest_run_view = None;
    let mut verify = None;
    let mut review = None;
    let mut latest_review_decision = None;
    if let Some(run_id) = run_id {
        let service = QueueService::new(state.pool().clone());
        if let Some(run) = service.get_run(run_id).await.map_err(map_queue_error)? {
            latest_run_view = Some(run_view_from_record(&run, project_id)?);
            if run.verify_command.is_some()
                || run.verify_exit_code.is_some()
                || run.verify_output.is_some()
            {
                verify = Some(VerifyResultView {
                    command: run.verify_command.clone(),
                    exit_code: run.verify_exit_code,
                    output: run.verify_output.clone(),
                    passed: run.verify_exit_code == Some(0),
                    timed_out: false,
                    duration_ms: None,
                });
            }
            let decisions = service
                .list_review_decisions_for_run(run_id)
                .await
                .map_err(map_queue_error)?;
            let latest_decision = decisions
                .last()
                .map(review_decision_view_local)
                .transpose()?;
            let reviewer_decision = decisions.iter().rev().find(|decision| {
                decision.source == crate::queue::ReviewDecisionSource::ReviewerAgent
            });
            let reviewer_verdict = reviewer_decision.map(|decision| match decision.verdict {
                crate::queue::ReviewDecisionVerdict::Approve => WireReviewVerdict::Approve,
                crate::queue::ReviewDecisionVerdict::Reject
                | crate::queue::ReviewDecisionVerdict::RequestChanges => WireReviewVerdict::Reject,
            });
            let reviewer_findings = reviewer_decision
                .and_then(|decision| {
                    serde_json::from_value::<Vec<ReviewFinding>>(decision.findings.clone()).ok()
                })
                .unwrap_or_default();
            let reviewer_feedback =
                reviewer_decision.and_then(|decision| decision.feedback.clone());
            let feedback_signature = decisions
                .iter()
                .rev()
                .find_map(|decision| decision.feedback_signature.clone());
            let awaiting_human = matches!(run.status, atrium_core::RunStatus::WaitingForApproval)
                && decisions
                    .iter()
                    .all(|decision| decision.source != crate::queue::ReviewDecisionSource::Human);
            if latest_decision.is_some() || reviewer_verdict.is_some() || awaiting_human {
                review = Some(ReviewSummaryView {
                    awaiting_human,
                    latest_decision: latest_decision.clone(),
                    reviewer_verdict,
                    reviewer_findings,
                    reviewer_feedback,
                    feedback_signature,
                });
            }
            latest_review_decision = latest_decision;
        }
    }

    let attention = crate::visual::load_needs_attention(state, project_id, now).await?;
    let needs_attention = attention
        .items
        .iter()
        .find(|item| item.task_id.as_uuid() == task_id)
        .map_or_default(|item| item.reasons.clone());

    let revision = task.revision;
    let latest_confirmation = confirmations.last().cloned();
    Ok(VisualProofCompareView {
        project_id: task.project_id,
        task_id: task.id,
        task,
        original_round,
        latest_proof_round,
        rounds,
        original_capture,
        original_annotations,
        proof_annotations,
        annotation_diff,
        original_artifacts,
        proof_artifacts,
        confirmations,
        latest_confirmation,
        latest_run: latest_run_view,
        verify,
        review,
        latest_review_decision,
        needs_attention,
        chain_valid: model.chain_valid,
        latest_proof_is_latest_round: model.latest_proof_is_latest_round,
        latest_proof_confirmed: model.latest_proof_confirmed,
        needs_confirmation: model.needs_confirmation,
        has_original: model.has_original,
        has_proof: model.has_proof,
        proof_is_evidence_only: model.proof_is_evidence_only,
        requires_explicit_review_decision: model.requires_explicit_review_decision,
        automerge_permitted: model.automerge_permitted,
        revision,
        generated_at: timestamp_from_datetime(now)?,
    })
}

/// Loads the project visual-proof overview (bounded task summaries with the shared
/// needs-attention projection).
///
/// # Errors
///
/// Returns database/internal errors.
#[allow(clippy::too_many_lines)]
pub async fn load_project_visual_proof(
    state: &AppState,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<VisualProofProjectView> {
    let total: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM tasks t WHERE t.project_id = $1 AND t.kind <> 'design_study' \
         AND EXISTS (SELECT 1 FROM visual_rounds r WHERE r.task_id = t.id)",
    )
    .bind(project_id)
    .fetch_one(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let task_rows = sqlx::query(
        "SELECT t.id, t.project_id, t.title, t.kind, t.status, t.priority, t.revision \
         FROM tasks t WHERE t.project_id = $1 AND t.kind <> 'design_study' \
         AND EXISTS (SELECT 1 FROM visual_rounds r WHERE r.task_id = t.id) \
         ORDER BY t.updated_at DESC, t.id DESC LIMIT $2",
    )
    .bind(project_id)
    .bind(i64::try_from(MAX_PROJECT_PROOF_TASKS + 1).unwrap_or(101))
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let truncated = task_rows.len() > MAX_PROJECT_PROOF_TASKS;
    let attention = crate::visual::load_needs_attention(state, project_id, now).await?;
    let mut reasons_by_task: HashMap<Uuid, Vec<NeedsAttentionReason>> = HashMap::new();
    for item in &attention.items {
        reasons_by_task.insert(item.task_id.as_uuid(), item.reasons.clone());
    }
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let mut items = Vec::new();
    for row in task_rows.iter().take(MAX_PROJECT_PROOF_TASKS) {
        let task_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let title: String = row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?;
        let kind_raw: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let kind = crate::queue::parse_task_kind(&kind_raw).ok_or_else(ApiError::internal_error)?;
        let status_raw: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let status =
            crate::queue::parse_task_status(&status_raw).ok_or_else(ApiError::internal_error)?;
        let rounds = repo::load_rounds_for_task(&mut connection, task_id).await?;
        let chain: Vec<core_visual::RoundChainItem> =
            rounds.iter().map(round_row_to_chain_item).collect();
        let chain_valid = core_visual::validate_round_chain(&chain).is_empty();
        let selection = core_visual::select_proof_compare(&chain);
        let latest_round = rounds.last();
        let original_round = selection
            .original_round_id
            .as_deref()
            .and_then(|id| Uuid::parse_str(id).ok())
            .and_then(|id| rounds.iter().find(|row| row.id == id));
        let proof_round = selection
            .latest_proof_round_id
            .as_deref()
            .and_then(|id| Uuid::parse_str(id).ok())
            .and_then(|id| rounds.iter().find(|row| row.id == id));
        let confirmations = if let Some(proof) = proof_round {
            repo::load_confirmations_for_round(&mut connection, proof.id).await?
        } else {
            Vec::new()
        };
        let proof_annotation_count: i64 = if let Some(proof) = proof_round {
            sqlx::query_scalar(
                "SELECT COALESCE(jsonb_array_length(annotations), 0)::bigint \
                 FROM visual_proof_round_metadata WHERE round_id = $1",
            )
            .bind(proof.id)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| database_error(&error))?
            .unwrap_or(0)
        } else {
            0
        };
        let original_annotation_count: i64 = if let Some(round) = original_round {
            let annotations =
                repo::load_annotations_for_capture(&mut connection, round.capture_id).await?;
            i64::try_from(annotations.len()).unwrap_or(0)
        } else {
            0
        };
        let proof_artifact_count: i64 = if let Some(proof) = proof_round {
            sqlx::query_scalar("SELECT count(*) FROM visual_round_artifacts WHERE round_id = $1")
                .bind(proof.id)
                .fetch_one(&mut *connection)
                .await
                .map_err(|error| database_error(&error))?
        } else {
            0
        };
        let has_proof = proof_round.is_some();
        let latest_proof_is_latest_round = has_proof
            && selection.latest_proof_round_id.is_some()
            && selection.latest_proof_round_id == selection.latest_round_id;
        let latest_proof_confirmed = has_proof && !confirmations.is_empty();
        let needs_confirmation = latest_proof_is_latest_round && !latest_proof_confirmed;
        items.push(VisualProofTaskSummaryView {
            task_id: TaskId::from_uuid(task_id),
            title,
            kind: TaskKind::from(kind),
            status: atrium_contracts::domain::TaskStatus::from(status),
            latest_round_id: latest_round.map(|row| RoundId::from_uuid(row.id)),
            latest_round_kind: latest_round.map(|row| row.kind),
            latest_round_number: latest_round.map(|row| row.round_number),
            original_round_id: original_round.map(|row| RoundId::from_uuid(row.id)),
            latest_proof_round_id: proof_round.map(|row| RoundId::from_uuid(row.id)),
            latest_proof_is_latest_round,
            latest_proof_confirmed,
            needs_confirmation,
            original_annotation_count: u32::try_from(original_annotation_count).unwrap_or(0),
            proof_annotation_count: u32::try_from(proof_annotation_count).unwrap_or(0),
            proof_artifact_count: u32::try_from(proof_artifact_count).unwrap_or(0),
            needs_attention: reasons_by_task.remove(&task_id).unwrap_or_default(),
            chain_valid,
            proof_is_evidence_only: true,
            requires_explicit_review_decision: true,
            automerge_permitted: false,
        });
    }
    Ok(VisualProofProjectView {
        project_id: ProjectId::from_uuid(project_id),
        generated_at: timestamp_from_datetime(now)?,
        total: u32::try_from(total).unwrap_or(0),
        truncated,
        items,
    })
}

#[allow(clippy::struct_field_names)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct LeaseScope {
    pub(crate) project_id: Uuid,
    pub(crate) task_id: Uuid,
    run_id: Uuid,
    worker_id: Uuid,
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn load_and_validate_lease(
    connection: &mut PgConnection,
    worker_id: Uuid,
    command_id: Uuid,
    lease_id: Uuid,
    lease_token: &str,
    run_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<LeaseScope> {
    let row = sqlx::query(
        "SELECT project_id, task_id, run_id, worker_id, lease_id, lease_token_hash, \
                command_lease_deadline(lease_expires_at, lease_renewed_at, $2) AS lease_expires_at, status, kind \
         FROM worker_commands WHERE id = $1 FOR UPDATE",
    )
    .bind(command_id)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Lease is no longer active.",
        ));
    };
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let task_id: Uuid = row
        .try_get("task_id")
        .map_err(|_| ApiError::internal_error())?;
    let command_run: Option<Uuid> = row
        .try_get("run_id")
        .map_err(|_| ApiError::internal_error())?;
    let command_worker: Option<Uuid> = row
        .try_get("worker_id")
        .map_err(|_| ApiError::internal_error())?;
    let command_lease: Option<Uuid> = row
        .try_get("lease_id")
        .map_err(|_| ApiError::internal_error())?;
    let lease_hash: Option<String> = row
        .try_get("lease_token_hash")
        .map_err(|_| ApiError::internal_error())?;
    let lease_expires: Option<OffsetDateTime> = row
        .try_get("lease_expires_at")
        .map_err(|_| ApiError::internal_error())?;
    let status: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let kind: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    let lease_valid = command_worker == Some(worker_id)
        && command_lease == Some(lease_id)
        && command_run == Some(run_id)
        && matches!(status.as_str(), "claimed" | "running")
        && lease_expires.is_some_and(|expires| expires > now)
        && lease_hash
            .as_deref()
            .is_some_and(|hash| crate::auth::verify_hashed_secret(lease_token, hash));
    if !lease_valid {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Lease is no longer active.",
        ));
    }
    if kind != "run_task" {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "An active run_task command is required.",
        ));
    }
    let worker_row = sqlx::query("SELECT revoked_at FROM workers WHERE id = $1")
        .bind(worker_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let Some(worker_row) = worker_row else {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Lease is no longer active.",
        ));
    };
    let revoked_at: Option<OffsetDateTime> = worker_row
        .try_get("revoked_at")
        .map_err(|_| ApiError::internal_error())?;
    if revoked_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Worker registration is revoked.",
        ));
    }
    let run_row = sqlx::query(
        "SELECT r.task_id, t.project_id FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE r.id = $1",
    )
    .bind(run_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(run_row) = run_row else {
        return Err(ApiError::not_found());
    };
    let run_task: Uuid = run_row
        .try_get("task_id")
        .map_err(|_| ApiError::internal_error())?;
    let run_project: Uuid = run_row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    if run_task != task_id || run_project != project_id {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Lease is no longer active.",
        ));
    }
    Ok(LeaseScope {
        project_id,
        task_id,
        run_id,
        worker_id,
    })
}

async fn capture_linked_to_task(
    connection: &mut PgConnection,
    capture_id: Uuid,
    task_id: Uuid,
) -> ApiResult<bool> {
    let linked: bool = sqlx::query_scalar(
        "SELECT EXISTS( \
            SELECT 1 FROM visual_captures c WHERE c.id = $1 AND c.task_id = $2 \
            UNION ALL \
            SELECT 1 FROM visual_rounds r WHERE r.capture_id = $1 AND r.task_id = $2 \
              AND r.kind IN ('intake', 'revision') \
         )",
    )
    .bind(capture_id)
    .bind(task_id)
    .fetch_one(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(linked)
}

/// Validates the worker proof upload command/lease/run/task/project/capture context.
///
/// # Errors
///
/// Returns `409 lease_lost` for stale/expired/mismatched leases, `404 not_found` for hidden
/// projects/captures, `403 forbidden` for revoked workers and `422 validation_failed` for
/// invalid capture links.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn validate_worker_proof_upload_context(
    pool: &sqlx::PgPool,
    worker_id: Uuid,
    allowed_project_ids: &[ProjectId],
    run_id: Uuid,
    command_id: Uuid,
    lease_id: Uuid,
    lease_token: &str,
    capture_id: Option<CaptureId>,
    now: OffsetDateTime,
) -> ApiResult<WorkerProofContext> {
    let mut connection = pool
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let command_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM worker_commands WHERE id = $1")
            .bind(command_id)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| database_error(&error))?;
    let Some(command_project) = command_project else {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Lease is no longer active.",
        ));
    };
    if !allowed_project_ids
        .iter()
        .any(|project| project.as_uuid() == command_project)
    {
        return Err(ApiError::not_found());
    }
    let scope = load_and_validate_lease(
        &mut connection,
        worker_id,
        command_id,
        lease_id,
        lease_token,
        run_id,
        now,
    )
    .await?;
    let (capture_id, capture_kind, capture_duration_ms) = if let Some(capture_id) = capture_id {
        let capture_uuid = capture_id.as_uuid();
        let row =
            sqlx::query("SELECT project_id, kind, duration_ms FROM visual_captures WHERE id = $1")
                .bind(capture_uuid)
                .fetch_optional(&mut *connection)
                .await
                .map_err(|error| database_error(&error))?;
        let Some(row) = row else {
            return Err(ApiError::not_found());
        };
        let capture_project: Uuid = row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?;
        if capture_project != scope.project_id {
            return Err(ApiError::not_found());
        }
        if !capture_linked_to_task(&mut connection, capture_uuid, scope.task_id).await? {
            return Err(body_validation_failed(vec![
                atrium_contracts::validation::ValidationIssue::body(
                    "/capture_id",
                    "invalid_value",
                    "Capture is not linked to the run's task.",
                ),
            ]));
        }
        let kind_raw: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let kind = match kind_raw.as_str() {
            "screenshot" => CaptureKind::Screenshot,
            "video" => CaptureKind::Video,
            "trace" => CaptureKind::Trace,
            _ => return Err(ApiError::internal_error()),
        };
        let duration: Option<i64> = row
            .try_get("duration_ms")
            .map_err(|_| ApiError::internal_error())?;
        (
            capture_uuid,
            kind,
            duration.and_then(|value| u64::try_from(value).ok()),
        )
    } else {
        let row = sqlx::query(
            "SELECT r.capture_id, c.kind AS capture_kind, c.duration_ms AS capture_duration \
             FROM visual_rounds r JOIN visual_captures c ON c.id = r.capture_id \
             WHERE r.task_id = $1 AND r.project_id = $2 AND c.project_id = $2 \
               AND r.kind IN ('intake', 'revision') \
             ORDER BY r.round_number ASC, r.created_at ASC LIMIT 1",
        )
        .bind(scope.task_id)
        .bind(scope.project_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
        let Some(row) = row else {
            return Err(body_validation_failed(vec![
                atrium_contracts::validation::ValidationIssue::body(
                    "/capture_id",
                    "required",
                    "Task has no visual capture to link the proof round to.",
                ),
            ]));
        };
        let capture_uuid: Uuid = row
            .try_get("capture_id")
            .map_err(|_| ApiError::internal_error())?;
        let kind_raw: String = row
            .try_get("capture_kind")
            .map_err(|_| ApiError::internal_error())?;
        let kind = match kind_raw.as_str() {
            "screenshot" => CaptureKind::Screenshot,
            "video" => CaptureKind::Video,
            "trace" => CaptureKind::Trace,
            _ => return Err(ApiError::internal_error()),
        };
        let duration: Option<i64> = row
            .try_get("capture_duration")
            .map_err(|_| ApiError::internal_error())?;
        (
            capture_uuid,
            kind,
            duration.and_then(|value| u64::try_from(value).ok()),
        )
    };
    Ok(WorkerProofContext {
        project_id: scope.project_id,
        task_id: scope.task_id,
        run_id: scope.run_id,
        worker_id: scope.worker_id,
        command_id,
        lease_id,
        capture_id,
        capture_kind,
        capture_duration_ms,
    })
}

/// Creates an immutable proof round, metadata sidecar, events, run evidence and audit inside the
/// caller's transaction. Re-validates the worker lease under row lock so a stale lease can never
/// create proof state, and never touches verify/review/merge policy.
///
/// # Errors
///
/// Returns lease-lost/conflict/validation/not-found/database/audit errors; any error rolls back
/// the caller's transaction.
#[allow(clippy::too_many_lines)]
pub async fn create_worker_proof_round_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: NewWorkerProofRoundInput<'_>,
) -> ApiResult<ProofRoundUploadResponse> {
    let scope = load_and_validate_lease(
        tx.as_mut(),
        input.worker_id,
        input.command_id,
        input.lease_id,
        input.lease_token,
        input.run_id,
        input.now,
    )
    .await?;
    if scope.project_id != input.project_id
        || scope.task_id != input.task_id
        || scope.run_id != input.run_id
    {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Lease is no longer active.",
        ));
    }
    let capture_project: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM visual_captures WHERE id = $1")
            .bind(input.capture_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    if capture_project != Some(input.project_id) {
        return Err(ApiError::not_found());
    }
    if !capture_linked_to_task(tx.as_mut(), input.capture_id, input.task_id).await? {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::body(
                "/capture_id",
                "invalid_value",
                "Capture is not linked to the run's task.",
            ),
        ]));
    }
    let sanitized_summary = input
        .summary
        .as_deref()
        .map(|text| crate::visual::service::sanitize_text(text, PROOF_ROUND_METADATA_CHARS));
    let source_client = input
        .source_client
        .as_deref()
        .map(|text| crate::visual::service::sanitize_text(text, 64))
        .or_else(|| Some("worker".to_owned()));
    let proof_input = ProofRoundInput {
        project_id: input.project_id,
        task_id: input.task_id,
        run_id: input.run_id,
        capture_id: input.capture_id,
        actor_kind: "worker".to_owned(),
        actor_id: input.worker_id.to_string(),
        created_by_account_id: None,
        summary: sanitized_summary,
        source_client,
        artifacts: input.artifacts.clone(),
    };
    let round = create_proof_round_in_tx(tx, &proof_input, input.now).await?;
    let round_id = round.round.id.as_uuid();
    let annotations_value =
        serde_json::to_value(&input.annotations).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO visual_proof_round_metadata \
         (round_id, project_id, task_id, run_id, annotations, source_worker_id, \
          worker_command_id, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(round_id)
    .bind(input.project_id)
    .bind(input.task_id)
    .bind(input.run_id)
    .bind(Json(annotations_value))
    .bind(input.worker_id)
    .bind(input.command_id)
    .bind(input.now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    let round_rows = repo::load_rounds_for_task(tx.as_mut(), input.task_id).await?;
    let chain: Vec<core_visual::RoundChainItem> =
        round_rows.iter().map(round_row_to_chain_item).collect();
    let chain_valid = core_visual::validate_round_chain(&chain).is_empty();
    let artifact_count = u32::try_from(input.artifacts.len()).unwrap_or(u32::MAX);
    let annotation_count = u32::try_from(input.annotations.len()).unwrap_or(u32::MAX);
    let created_payload = ProofRoundCreatedPayload {
        task_id: TaskId::from_uuid(input.task_id),
        run_id: RunId::from_uuid(input.run_id),
        round_id: round.round.id,
        capture_id: CaptureId::from_uuid(input.capture_id),
        round_number: round.round.round_number,
        artifact_count,
        annotation_count,
        chain_valid,
    };
    if let Err(issues) = created_payload.validate() {
        return Err(body_validation_failed(issues));
    }
    let payload_value =
        serde_json::to_value(&created_payload).map_err(|_| ApiError::internal_error())?;
    let actor = QueueActor::Worker(input.worker_id);
    let event = NewEvent::new(
        "proof.round_created",
        Some(input.project_id),
        actor,
        payload_value,
        input.now,
    )
    .with_links(
        Some(input.task_id),
        Some(input.run_id),
        Some(input.worker_id),
    )
    .with_resource("round", round_id.to_string(), Some(1));
    append_event_in_tx(tx, &event)
        .await
        .map_err(map_queue_error)?;

    let artifact_ids: Vec<ArtifactId> = input
        .artifacts
        .iter()
        .map(|artifact| ArtifactId::from_uuid(artifact.artifact_id))
        .collect();
    let evidence_payload = ProofRoundRunEvidencePayload {
        round_id: round.round.id,
        round_number: round.round.round_number,
        capture_id: CaptureId::from_uuid(input.capture_id),
        artifact_ids,
        annotation_count,
        summary: round.round.summary.clone(),
    };
    if let Err(issues) = evidence_payload.validate() {
        return Err(body_validation_failed(issues));
    }
    let evidence_value =
        serde_json::to_value(&evidence_payload).map_err(|_| ApiError::internal_error())?;
    crate::runs::evidence::append_run_event_in_tx(
        tx,
        input.project_id,
        input.task_id,
        input.run_id,
        Some(input.worker_id),
        "proof_round_uploaded",
        evidence_value,
        actor,
        input.now,
        None,
    )
    .await
    .map_err(map_queue_error)?;

    let mut audit_actor = AuditActor::worker(input.worker_id);
    if let Some(token_id) = input.agent_token_id {
        audit_actor = audit_actor.with_token_id(token_id);
    }
    let audit = AuditRecord::custom(audit_actor, "proof.round_created")
        .with_project_id(input.project_id)
        .with_target_ref("round", round_id)
        .with_metadata(json!({
            "round_id": round_id.to_string(),
            "task_id": input.task_id.to_string(),
            "run_id": input.run_id.to_string(),
            "capture_id": input.capture_id.to_string(),
            "round_number": round.round.round_number,
            "artifact_count": artifact_count,
            "annotation_count": annotation_count,
            "chain_valid": chain_valid,
            "summary_present": round.round.summary.is_some(),
        }));
    record_audit_in_tx(tx, input.context, audit).await?;

    let artifacts = resolve_artifact_views(tx.as_mut(), &round.round.artifacts).await?;
    Ok(ProofRoundUploadResponse {
        round,
        artifacts,
        annotations: input.annotations,
        proof_is_evidence_only: true,
        requires_explicit_review_decision: true,
        automerge_permitted: false,
    })
}

/// Builds a sanitized, worker-authored annotation copy with author/timestamp metadata.
///
/// # Errors
///
/// Returns an internal error when the server timestamp cannot be converted.
pub fn sanitize_proof_annotation(
    annotation: &Annotation,
    worker_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<Annotation> {
    let mut sanitized = annotation.clone();
    sanitized.note = annotation
        .note
        .as_deref()
        .map(|note| crate::visual::service::sanitize_text(note, PROOF_ROUND_METADATA_CHARS));
    sanitized.author = Some(ActorRef::new(ActorKind::Worker, worker_id.to_string()));
    sanitized.created_at = Some(timestamp_from_datetime(now)?);
    Ok(sanitized)
}
