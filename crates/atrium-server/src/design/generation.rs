//! Deterministic AI design generation: job orchestration, supervisor dispatch, worker protocol
//! seams and result ingestion.
//!
//! Generation jobs are durable rows in `design_generation_jobs`. New studies queue one
//! deterministic job; the supervisor tick enqueues a `design.generate` worker command; a worker
//! claims the lease, runs `OpenCode` against the study brief/annotations/screenshot context on an
//! isolated worker-owned branch, uploads sanitized preview artifacts and returns a normalized
//! manifest. Completion stores variants in the existing `design_variants`/shared artifact tables
//! and transitions the study to `variants_ready`/`awaiting_decision`; failures transition to a
//! visible redacted `generation_failed` state with shared infrastructure/task classification
//! (infrastructure failures never consume task attempts).

use std::collections::BTreeMap;

use atrium_contracts::common::{CursorPage, Metadata};
use atrium_contracts::design::{
    DesignGenerationJobEventPayload, DesignGenerationJobPage, DesignGenerationJobState,
    DesignGenerationJobView, DesignGenerationResponse, DesignGenerationVisualEvidence,
    DesignRoundId, DesignStudyDetailView, RequestDesignGenerationRequest,
};
use atrium_contracts::ids::{DesignStudyId, DesignVariantId};
use atrium_contracts::renderer::{
    RenderAction, RenderLimits, RenderManifest, RenderProject, RenderRequest, RenderVariantRequest,
    RendererAdapter, Viewport,
};
use atrium_contracts::updates::is_full_commit_oid;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    CommandError, DesignGenerateCommandPayload, DesignGenerateResult, is_protected_branch,
};
use atrium_core::FailureClass;
use atrium_core::design::{
    DesignGenerationJobState as CoreJobState, DesignStudyState, MAX_GENERATION_INFRA_ATTEMPTS,
    MAX_GENERATION_TASK_ATTEMPTS, classify_generation_failure, sanitize_design_text,
};
use atrium_core::redaction::{RedactionConfig, bound_text};
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, map_queue_error, record_audit_in_tx};
use crate::api::http::{
    CursorPosition, body_validation_failed, check_expected_revision, conflict_error,
    database_error, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
    internal_error,
};
use crate::audit::AuditRecord;
use crate::auth::{RequestContext, generate_session_token, hash_secret, verify_hashed_secret};
use crate::budgets::BudgetActor;
use crate::budgets::ai::{
    design_generation_reservation_key, design_generation_reservation_valid_for_claim_in_tx,
    extend_design_generation_reservation_for_lease_in_tx,
    release_design_generation_reservations_in_tx, reserve_design_generation_in_tx,
};
use crate::budgets::hook::parse_reported_usage_with_flags;
use crate::budgets::ledger::record_design_generation_usage_in_tx;
use crate::design::artifacts::{ArtifactRecord, find_project_artifact_for_manifest};
use crate::design::model::StudyRecord;
use crate::design::service::{
    SERVER_RENDER_CAPS, StudyMutation, fits_command_storage, load_study, lock_study_for_mutation,
};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::error::QueueError;
use crate::queue::model::{
    MAX_PAYLOAD_BYTES, MAX_RESULT_BYTES, normalize_json_value, normalize_object_payload,
    unix_millis, validate_event_type,
};
use crate::queue::rows::{EVENT_COLUMNS, map_event_row};
use crate::queue::{
    AppendWorkerEventsRequest, CommandCompletionStatus, CommandStatus, CompleteCommandRequest,
    CompletionOutcome, DEFAULT_LEASE_TTL, EventBatchAck, LeaseRenewal, MAX_EVENT_BATCH_SIZE,
    NewEvent, QueueActor, QueueConfig, append_event_in_tx,
    record_audit_in_tx as record_queue_audit_in_tx,
};

mod plan;
pub(super) use plan::reject_recovery;

/// Column list for `design_generation_jobs` selects.
pub(crate) const GENERATION_JOB_SELECT: &str = concat!(
    "id, project_id, study_id, round_id, task_id, command_id, idempotency_key, plan_hash, ",
    "request_id, study_revision, payload::text AS payload, variant_count, source_ref, source_commit, isolated_ref, ",
    "isolated_commit, state, attempt, infrastructure_attempts, task_attempts, failure_class, ",
    "failure_code, failure_message, retryable, result_manifest::text AS result_manifest, warnings, adapter_versions, ",
    "artifact_refs, metadata, created_by, created_at, started_at, finished_at, updated_at"
);

#[derive(Debug, Clone)]
pub(crate) struct GenerationJobRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub study_id: Uuid,
    pub round_id: Uuid,
    pub task_id: Option<Uuid>,
    pub command_id: Option<Uuid>,
    pub idempotency_key: String,
    pub plan_hash: String,
    pub request_id: Uuid,
    pub study_revision: u64,
    // Keep an unreadable plan in storage so we can fail its job and settle any
    // outstanding accounting without manufacturing a replacement payload.
    payload: Option<DesignGenerateCommandPayload>,
    payload_hash_matches: bool,
    pub variant_count: u32,
    pub source_ref: Option<String>,
    pub source_commit: Option<String>,
    pub isolated_ref: Option<String>,
    pub isolated_commit: Option<String>,
    pub state: CoreJobState,
    pub attempt: u32,
    pub infrastructure_attempts: u32,
    pub task_attempts: u32,
    pub failure_class: Option<FailureClass>,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
    pub retryable: bool,
    pub result_manifest: Option<RenderManifest>,
    pub warnings: Vec<String>,
    pub adapter_versions: Vec<Value>,
    pub artifact_refs: Vec<Value>,
    pub metadata: Metadata,
    pub created_by: Uuid,
    pub created_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    pub updated_at: OffsetDateTime,
}

fn parse_u32(raw: i32) -> ApiResult<u32> {
    u32::try_from(raw).map_err(|_| ApiError::internal_error())
}

fn parse_optional_u32(raw: Option<i32>) -> ApiResult<u32> {
    raw.map(parse_u32)
        .transpose()
        .map(Option::unwrap_or_default)
}

fn parse_core_failure_class(raw: Option<&str>) -> ApiResult<Option<FailureClass>> {
    match raw {
        None => Ok(None),
        Some("infrastructure") => Ok(Some(FailureClass::Infrastructure)),
        Some("task_attributable") => Ok(Some(FailureClass::TaskAttributable)),
        Some("review_rejection") => Ok(Some(FailureClass::ReviewRejection)),
        Some("configuration") => Ok(Some(FailureClass::Configuration)),
        Some(_) => Err(ApiError::internal_error()),
    }
}

fn contract_failure_class(class: FailureClass) -> atrium_contracts::domain::FailureClass {
    match class {
        FailureClass::Infrastructure => atrium_contracts::domain::FailureClass::Infrastructure,
        FailureClass::TaskAttributable => atrium_contracts::domain::FailureClass::TaskAttributable,
        FailureClass::ReviewRejection => atrium_contracts::domain::FailureClass::ReviewRejection,
        FailureClass::Configuration => atrium_contracts::domain::FailureClass::Configuration,
    }
}

fn contract_job_state(state: CoreJobState) -> DesignGenerationJobState {
    match state {
        CoreJobState::Queued => DesignGenerationJobState::Queued,
        CoreJobState::Running => DesignGenerationJobState::Running,
        CoreJobState::Succeeded => DesignGenerationJobState::Succeeded,
        CoreJobState::Failed => DesignGenerationJobState::Failed,
        CoreJobState::Cancelled => DesignGenerationJobState::Cancelled,
    }
}

fn decode_json_object(row: &sqlx::postgres::PgRow, column: &str) -> ApiResult<Metadata> {
    let value: Json<Value> = row
        .try_get(column)
        .map_err(|_| ApiError::internal_error())?;
    match value.0 {
        Value::Object(map) => Ok(map),
        _ => Err(ApiError::internal_error()),
    }
}

fn decode_json_array<T: serde::de::DeserializeOwned>(
    row: &sqlx::postgres::PgRow,
    column: &str,
) -> ApiResult<Vec<T>> {
    let value: Json<Value> = row
        .try_get(column)
        .map_err(|_| ApiError::internal_error())?;
    serde_json::from_value(value.0).map_err(|_| ApiError::internal_error())
}

fn decode_json_vec(row: &sqlx::postgres::PgRow, column: &str) -> ApiResult<Vec<Value>> {
    let value: Json<Value> = row
        .try_get(column)
        .map_err(|_| ApiError::internal_error())?;
    match value.0 {
        Value::Array(items) => Ok(items),
        _ => Err(ApiError::internal_error()),
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) fn map_generation_job_row(
    row: &sqlx::postgres::PgRow,
) -> ApiResult<GenerationJobRecord> {
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| ApiError::internal_error())?;
    let state = CoreJobState::parse(&state_raw).ok_or_else(ApiError::internal_error)?;
    // Decode the bounded JSON separately from the row. Unsupported historical
    // formats (including excessive nesting) must not abort the supervisor tick.
    let payload_text: &str = row
        .try_get("payload")
        .map_err(|_| ApiError::internal_error())?;
    let plan_hash: String = row
        .try_get("plan_hash")
        .map_err(|_| ApiError::internal_error())?;
    // Hash the original keys before Serde adds defaults for older plans.
    let (payload, payload_hash_matches) = match serde_json::from_str::<Value>(payload_text) {
        Ok(value) => {
            let matches = generation_plan_hash(&value)? == plan_hash;
            (serde_json::from_value(value).ok(), matches)
        }
        Err(_) => (None, false),
    };
    let (payload, result_manifest) = super::model::decode_job_evidence(row, payload)?;
    let failure_class_raw: Option<String> = row
        .try_get("failure_class")
        .map_err(|_| ApiError::internal_error())?;
    let revision_raw: i64 = row
        .try_get("study_revision")
        .map_err(|_| ApiError::internal_error())?;
    let study_revision = u64::try_from(revision_raw).map_err(|_| ApiError::internal_error())?;
    let variant_count_raw: i32 = row
        .try_get("variant_count")
        .map_err(|_| ApiError::internal_error())?;
    Ok(GenerationJobRecord {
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
        command_id: row
            .try_get("command_id")
            .map_err(|_| ApiError::internal_error())?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| ApiError::internal_error())?,
        plan_hash,
        request_id: row
            .try_get("request_id")
            .map_err(|_| ApiError::internal_error())?,
        study_revision,
        payload,
        payload_hash_matches,
        variant_count: u32::try_from(variant_count_raw).map_err(|_| ApiError::internal_error())?,
        source_ref: row
            .try_get("source_ref")
            .map_err(|_| ApiError::internal_error())?,
        source_commit: row
            .try_get("source_commit")
            .map_err(|_| ApiError::internal_error())?,
        isolated_ref: row
            .try_get("isolated_ref")
            .map_err(|_| ApiError::internal_error())?,
        isolated_commit: row
            .try_get("isolated_commit")
            .map_err(|_| ApiError::internal_error())?,
        state,
        attempt: parse_optional_u32(
            row.try_get("attempt")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        infrastructure_attempts: parse_optional_u32(
            row.try_get("infrastructure_attempts")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        task_attempts: parse_optional_u32(
            row.try_get("task_attempts")
                .map_err(|_| ApiError::internal_error())?,
        )?,
        failure_class: parse_core_failure_class(failure_class_raw.as_deref())?,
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
        adapter_versions: decode_json_vec(row, "adapter_versions")?,
        artifact_refs: decode_json_vec(row, "artifact_refs")?,
        metadata: decode_json_object(row, "metadata")?,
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

pub(crate) fn generation_job_view(
    record: &GenerationJobRecord,
) -> ApiResult<DesignGenerationJobView> {
    let plan = record.payload.as_ref().ok_or_else(|| {
        conflict_error("The stored generation plan is unreadable. Start a new generation.")
    })?;
    let adapter_versions = record
        .adapter_versions
        .iter()
        .filter_map(|value| match value {
            Value::Object(map) => Some(map.clone()),
            _ => None,
        })
        .collect();
    let artifact_refs = record
        .artifact_refs
        .iter()
        .filter_map(|value| match value {
            Value::Object(map) => Some(map.clone()),
            _ => None,
        })
        .collect();
    Ok(DesignGenerationJobView {
        id: atrium_contracts::design::DesignGenerationJobId::from_uuid(record.id),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(record.project_id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        round_id: DesignRoundId::from_uuid(record.round_id),
        task_id: record.task_id.map(atrium_contracts::ids::TaskId::from_uuid),
        command_id: record
            .command_id
            .map(atrium_contracts::ids::CommandId::from_uuid),
        idempotency_key: record.idempotency_key.clone(),
        plan_hash: record.plan_hash.clone(),
        request_id: atrium_contracts::ids::RenderRequestId::from_uuid(record.request_id),
        source_ref: record.source_ref.clone(),
        source_commit: record.source_commit.clone(),
        isolated_ref: record.isolated_ref.clone(),
        isolated_commit: record.isolated_commit.clone(),
        variants: plan.variants.clone(),
        limits: plan.limits.clone(),
        output_prefix: plan.output_prefix.clone(),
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
        adapter_versions,
        artifact_refs,
        metadata: record.metadata.clone(),
        created_by: atrium_contracts::ids::AccountId::from_uuid(record.created_by),
        created_at: crate::api::http::timestamp_from_datetime(record.created_at)?,
        started_at: record
            .started_at
            .map(crate::api::http::timestamp_from_datetime)
            .transpose()?,
        finished_at: record
            .finished_at
            .map(crate::api::http::timestamp_from_datetime)
            .transpose()?,
        updated_at: crate::api::http::timestamp_from_datetime(record.updated_at)?,
    })
}

fn default_generation_variants(count: usize) -> Vec<RenderVariantRequest> {
    let count = count.clamp(2, 3);
    let all = [
        RenderVariantRequest {
            id: "concept_a".to_owned(),
            name: "Concept A — Balanced".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("balanced".to_owned()),
        },
        RenderVariantRequest {
            id: "concept_b".to_owned(),
            name: "Concept B — Bold".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("bold".to_owned()),
        },
        RenderVariantRequest {
            id: "concept_c".to_owned(),
            name: "Concept C — Compact".to_owned(),
            viewport: Viewport {
                width: 1440,
                height: 900,
                device_scale_factor: 1.0,
            },
            route: Some("/".to_owned()),
            theme: Some("compact".to_owned()),
        },
    ];
    all.into_iter().take(count).collect()
}

pub(crate) async fn authorize_source(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    project_id: Uuid,
    task_id: Option<Uuid>,
) -> ApiResult<()> {
    use crate::api::access::authorize_project_conn;
    use crate::authz::Capability;
    for (capability, scope) in [
        (Capability::CaptureRead, "capture:read"),
        (Capability::ArtifactRead, "artifact:read"),
    ] {
        authorize_project_conn(tx.as_mut(), actor, project_id, capability, &[scope]).await?;
    }
    if let Some(task_id) = task_id {
        authorize_project_conn(
            tx.as_mut(),
            actor,
            project_id,
            Capability::TaskRead,
            &["task:read"],
        )
        .await?;
        let team_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT team_id FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL",
        )
        .bind(task_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
        if !actor.allows_team(team_id) {
            return Err(ApiError::not_found());
        }
    } else if !actor.allows_team(None) {
        return Err(ApiError::not_found());
    }
    Ok(())
}

/// Never derive source IDs from the brief. The caller authorizes capture and
/// artifact reads before collecting this context.
async fn collect_generation_context_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> ApiResult<(Vec<String>, Vec<DesignGenerationVisualEvidence>)> {
    let mut annotations: Vec<String> = Vec::new();
    let mut seen_notes = std::collections::BTreeSet::new();
    let comment_rows = sqlx::query(
        "SELECT body FROM design_comments WHERE study_id = $1 \
         ORDER BY created_at ASC, id ASC LIMIT 32",
    )
    .bind(study.id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for row in comment_rows {
        let body: String = row
            .try_get("body")
            .map_err(|_| ApiError::internal_error())?;
        let note = bound_text(&sanitize_design_text(&body, 4000), 4000);
        if !note.trim().is_empty() && seen_notes.insert(note.clone()) && annotations.len() < 64 {
            annotations.push(note);
        }
    }
    let mut evidence: Vec<DesignGenerationVisualEvidence> = Vec::new();
    if study.source_capture_id.is_none() && study.task_id.is_none() {
        return Ok((annotations, evidence));
    }
    let visual_rows = capture_rows(tx, study, now, true)
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    let mut capture_notes = Vec::new();
    for row in visual_rows {
        let summary: Option<String> = row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?;
        let notes: Vec<String> = row
            .try_get("notes")
            .map_err(|_| ApiError::internal_error())?;
        let summary = summary.filter(|text| {
            study.brief.as_deref().is_none_or(|brief| {
                brief
                    .strip_prefix(text.trim())
                    .is_none_or(|rest| !rest.is_empty() && !rest.starts_with('\n'))
            })
        });
        for text in summary.into_iter().chain(notes) {
            let note = sanitize_design_text(text.trim(), 4000);
            if !note.is_empty() && seen_notes.insert(note.clone()) {
                capture_notes.push(note);
            }
        }
        evidence.push(text_evidence(&row).map_err(|error| database_error(&error))?);
    }
    // Reserve room for the fixed instructions, variants, title and separators
    // in the worker's 24k prompt. Never silently drop selected notes.
    let input_chars = study.brief.as_deref().unwrap_or_default().chars().count()
        + capture_notes
            .iter()
            .map(|note| note.chars().count() + 3)
            .sum::<usize>();
    if input_chars > 21_000 {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::body(
                "/source_capture",
                "too_long",
                "Shorten the brief or screenshot notes before generation.",
            ),
        ]));
    }
    capture_notes.extend(annotations);
    Ok((capture_notes, evidence))
}

fn text_evidence(
    row: &sqlx::postgres::PgRow,
) -> Result<DesignGenerationVisualEvidence, sqlx::Error> {
    Ok(DesignGenerationVisualEvidence {
        label: "Screenshot description and notes".to_owned(),
        note: "Text only. No image supplied. Do not fetch the artifact.".to_owned(),
        artifact_id: Some(atrium_contracts::ids::ArtifactId::from_uuid(
            row.try_get("media_artifact_id")?,
        )),
        mime: row.try_get("mime")?,
    })
}

/// `None` means a selected source is unavailable. A task without a selected
/// source can instead return an empty list. Keep that distinction on replay,
/// dispatch and claim, even for an old job with an empty evidence snapshot.
async fn capture_rows(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    now: OffsetDateTime,
    include_notes: bool,
) -> Result<Option<Vec<sqlx::postgres::PgRow>>, sqlx::Error> {
    let mut source = study.source_capture_id.zip(study.source_round_id);
    if source.is_none()
        && let Some(task) = study.task_id
    {
        // Creating a task from Capture copies the artifact into a new intake
        // round. Its annotations belong to the capture's original round. Only
        // the immutable created_task link selects that source, never a later
        // attachment, an ID in the brief, or another screenshot on the task.
        let links: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT c.id, c.round_id, EXISTS (
                 SELECT FROM visual_round_artifacts a
                 WHERE a.round_id=l.round_id AND a.kind='screenshot' AND a.artifact_id=c.media_artifact_id)
             FROM visual_task_links l JOIN visual_captures c
               ON c.id=l.capture_id AND c.project_id=l.project_id
             WHERE l.project_id=$1 AND l.task_id=$2 AND l.kind='created_task' AND c.kind='screenshot'
             LIMIT 2",
        )
        .bind(study.project_id).bind(task).fetch_all(tx.as_mut()).await?;
        match links.as_slice() {
            [] => {}
            [(capture, round, true)] => source = Some((*capture, *round)),
            _ => return Ok(None),
        }
    }
    let rows = sqlx::query(
        "SELECT CASE WHEN $6 THEN c.summary END AS summary, c.media_artifact_id, a.mime, \
                CASE WHEN $6 THEN ARRAY(SELECT va.note FROM visual_annotations va \
                      WHERE va.capture_id = c.id AND va.round_id = r.id AND va.note IS NOT NULL \
                      ORDER BY va.ordinal LIMIT 65) END AS notes \
         FROM visual_captures c \
         JOIN visual_rounds r ON r.id=c.round_id AND r.capture_id=c.id AND r.project_id=c.project_id \
         JOIN visual_round_artifacts ra ON ra.round_id=r.id AND ra.kind='screenshot' \
             AND ra.artifact_id=c.media_artifact_id \
         JOIN artifacts a ON a.id=ra.artifact_id AND a.project_id=c.project_id \
         WHERE c.project_id=$1 AND c.kind='screenshot' \
           AND a.deleted_at IS NULL AND a.purged_at IS NULL \
           AND (a.retention_until IS NULL OR a.retention_until > $5) \
           AND ((c.id=$2 AND r.id=$3 AND r.kind='intake' AND a.kind='capture_media') \
             OR ($2 IS NULL AND $4::uuid IS NOT NULL AND \
                (c.task_id=$4 OR EXISTS (SELECT 1 FROM visual_task_links l \
                  WHERE l.project_id=c.project_id AND l.task_id=$4 AND l.capture_id=c.id \
                    AND l.round_id=r.id)))) \
         ORDER BY c.created_at DESC, c.id DESC LIMIT 16 FOR SHARE OF a",
    )
    .bind(study.project_id)
    .bind(source.map(|(capture, _)| capture))
    .bind(source.map(|(_, round)| round))
    .bind(study.task_id)
    .bind(now)
    .bind(include_notes)
    .fetch_all(tx.as_mut()).await?;
    Ok((source.is_none() || rows.len() == 1).then_some(rows))
}

/// Render and rebuild commands never carry screenshot text or media. Recheck
/// the source under the same lock used for generation, including imported tasks.
pub(super) async fn capture_available(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    if study.source_capture_id.is_none() && study.task_id.is_none() {
        return Ok(true);
    }
    Ok(capture_rows(tx, study, now, false).await?.is_some())
}

pub(super) async fn check_capture_available(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> ApiResult<()> {
    if !capture_available(tx, study, now)
        .await
        .map_err(|error| database_error(&error))?
    {
        return Err(ApiError::not_found());
    }
    Ok(())
}

pub(crate) async fn authorize_render_source(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> ApiResult<()> {
    if study.source_capture_id.is_some() || study.task_id.is_some() {
        authorize_source(tx, actor, study.project_id, study.task_id).await?;
        check_capture_available(tx, study, now).await?;
    }
    Ok(())
}

/// Check the immutable snapshot at lease time, including pre-upgrade queued
/// commands and automatic retries. Never collect new text on a worker token.
async fn source_is_current(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    job: &GenerationJobRecord,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    if job.task_id != study.task_id {
        return Ok(false);
    }
    let Some(plan) = &job.payload else {
        return Ok(false);
    };
    if study.source_capture_id.is_none() && study.task_id.is_none() {
        return Ok(plan.visual_evidence.is_empty());
    }
    let Some(rows) = capture_rows(tx, study, now, false).await? else {
        return Ok(false);
    };
    let current = rows
        .iter()
        .map(text_evidence)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(current == plan.visual_evidence)
}

fn generation_plan_hash(payload: &Value) -> ApiResult<String> {
    let bytes = serde_json::to_vec(payload)
        .map_err(|error| internal_error("generation plan encoding failed", &error))?;
    Ok(crate::artifacts::sha256_hex(&bytes))
}

fn generation_request_fingerprint(
    project_id: Uuid,
    study_id: Uuid,
    request: &RequestDesignGenerationRequest,
    submitter: Option<(Uuid, Option<u64>)>,
) -> ApiResult<String> {
    let mut value = json!({
        "project_id": project_id,
        "study_id": study_id,
        "variant_count": request.variant_count.unwrap_or(3),
    });
    if let Some((account, if_match)) = submitter {
        value["account"] = json!(account);
        value["expected_revision"] = json!(request.expected_revision);
        value["if_match"] = json!(if_match);
    }
    generation_plan_hash(&value)
}

async fn load_generation_idempotency_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    idempotency_key: &str,
) -> ApiResult<Option<(Uuid, Uuid, String, Option<i64>)>> {
    let row = sqlx::query(
        "SELECT generation_job_id, study_id, request_hash, response_revision \
         FROM design_generation_idempotency_keys \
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
        row.try_get("generation_job_id")
            .map_err(|_| ApiError::internal_error())?,
        row.try_get("study_id")
            .map_err(|_| ApiError::internal_error())?,
        row.try_get("request_hash")
            .map_err(|_| ApiError::internal_error())?,
        row.try_get("response_revision")
            .map_err(|_| ApiError::internal_error())?,
    )))
}

#[allow(clippy::too_many_arguments)]
async fn record_generation_idempotency_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    idempotency_key: &str,
    study_id: Uuid,
    job_id: Uuid,
    request_hash: &str,
    revision: i64,
    now: OffsetDateTime,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO design_generation_idempotency_keys \
         (project_id, idempotency_key, study_id, generation_job_id, request_hash, created_at, response_revision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (project_id, idempotency_key) DO NOTHING",
    )
    .bind(project_id)
    .bind(idempotency_key)
    .bind(study_id)
    .bind(job_id)
    .bind(request_hash)
    .bind(now)
    .bind(revision)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some((stored_job_id, stored_study_id, stored_hash, _)) =
        load_generation_idempotency_key_in_tx(tx, project_id, idempotency_key).await?
        && (stored_job_id != job_id || stored_study_id != study_id || stored_hash != request_hash)
    {
        return Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different generation request.",
        ));
    }
    Ok(())
}

async fn active_generation_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
) -> ApiResult<Option<GenerationJobRecord>> {
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs \
         WHERE study_id = $1 AND state IN ('queued', 'running') \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE NOWAIT"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(super::cancel::design_lock_error)?;
    row.as_ref().map(map_generation_job_row).transpose()
}

async fn load_generation_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    study_id: Uuid,
    job_id: Uuid,
    for_update: bool,
) -> ApiResult<Option<GenerationJobRecord>> {
    let suffix = if for_update { " FOR UPDATE NOWAIT" } else { "" };
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs \
         WHERE id = $1 AND study_id = $2 AND project_id = $3{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .bind(study_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(super::cancel::design_lock_error)?;
    row.as_ref().map(map_generation_job_row).transpose()
}

fn generation_event_value(
    job: &GenerationJobRecord,
    state: CoreJobState,
) -> Result<Value, QueueError> {
    serde_json::to_value(DesignGenerationJobEventPayload {
        job_id: atrium_contracts::design::DesignGenerationJobId::from_uuid(job.id),
        study_id: DesignStudyId::from_uuid(job.study_id),
        round_id: DesignRoundId::from_uuid(job.round_id),
        command_id: job
            .command_id
            .map(atrium_contracts::ids::CommandId::from_uuid),
        state: contract_job_state(state),
        variant_count: job.variant_count,
        failure_code: job.failure_code.clone(),
        failure_class: job.failure_class.map(|class| class.as_str().to_owned()),
        retryable: job.retryable,
        failure_message: job.failure_message.clone(),
    })
    .map_err(|_| QueueError::Internal("generation event encoding"))
}

fn generation_event_value_with_failure(
    job: &GenerationJobRecord,
    state: CoreJobState,
    failure_code: Option<&str>,
    failure_class: Option<&str>,
    retryable: bool,
    failure_message: Option<&str>,
) -> Result<Value, QueueError> {
    serde_json::to_value(DesignGenerationJobEventPayload {
        job_id: atrium_contracts::design::DesignGenerationJobId::from_uuid(job.id),
        study_id: DesignStudyId::from_uuid(job.study_id),
        round_id: DesignRoundId::from_uuid(job.round_id),
        command_id: job
            .command_id
            .map(atrium_contracts::ids::CommandId::from_uuid),
        state: contract_job_state(state),
        variant_count: job.variant_count,
        failure_code: failure_code.map(str::to_owned),
        failure_class: failure_class.map(str::to_owned),
        retryable,
        failure_message: failure_message.map(str::to_owned),
    })
    .map_err(|_| QueueError::Internal("generation event encoding"))
}

pub(super) fn generation_revision_matches(job: &GenerationJobRecord, study: &StudyRecord) -> bool {
    job.study_id == study.id
        && job.project_id == study.project_id
        && study.generation_job_id == Some(job.id)
        && study.active_round_id == Some(job.round_id)
        && job.study_revision == study.revision
}

/// True when a generation job still belongs to the study's current brief/round/revision.
fn generation_job_matches_study(job: &GenerationJobRecord, study: &StudyRecord) -> bool {
    if !generation_revision_matches(job, study) {
        return false;
    }
    let current_brief = study
        .brief
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_default(|value| sanitize_design_text(value, 16_000));
    job.payload
        .as_ref()
        .is_some_and(|plan| plan.brief == current_brief)
}

/// The loop endpoint already holds the project, loop, study and job rows.
/// Check the same round, brief and source snapshot used when issuing a lease.
pub(crate) async fn validate_selection_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    project_id: Uuid,
    study_id: Uuid,
    selection: atrium_contracts::ops::GenerationSelection,
    now: OffsetDateTime,
) -> ApiResult<i32> {
    let study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if study.task_id.is_some() || study.source_capture_id.is_some() {
        authorize_source(tx, actor, project_id, study.task_id).await?;
    }
    let job =
        load_generation_job_in_tx(tx, project_id, study_id, selection.job_id.as_uuid(), false)
            .await?
            .ok_or_else(ApiError::not_found)?;
    if study.state != DesignStudyState::Generating
        || job.state != CoreJobState::Queued
        || study.revision != selection.study_revision
        || plan::checked(&job).is_err()
        || !generation_job_matches_study(&job, &study)
        || !source_is_current(tx, &study, &job, now)
            .await
            .map_err(|error| database_error(&error))?
    {
        return Err(conflict_error(
            "Reload the study and select its current queued generation.",
        ));
    }
    i32::try_from(job.attempt).map_err(|_| ApiError::internal_error())
}

// Claims, completion and lease recovery lock command -> job -> study. An edit
// already holding the study must not wait in reverse order. Preserve the lease
// identity for the worker's late usage report.
async fn cancel_generation_command(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if let Some(command_id) = job.command_id {
        sqlx::query(
            "UPDATE worker_commands SET status='cancelled', finished_at=$1, updated_at=$1
             WHERE id=(SELECT id FROM worker_commands
               WHERE id=$2 AND project_id=$3 AND kind='design.generate'
                 AND status IN ('queued','claimed','running') FOR UPDATE NOWAIT)",
        )
        .bind(now)
        .bind(command_id)
        .bind(job.project_id)
        .execute(tx.as_mut())
        .await
        .map_err(super::cancel::design_lock_error)?;
    }
    Ok(())
}

/// Cancels one non-terminal generation job (and any active command) emitting a schema-conformant
/// `design.generation_cancelled` event. Used for supersession/stale revision invalidation.
pub(crate) async fn invalidate_generation_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    failure_code: &str,
    message: &str,
    actor: QueueActor,
    actor_worker: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    cancel_generation_command(tx, job, now).await?;
    release_design_generation_reservations_in_tx(tx, job.project_id, job.id, "cancelled", now)
        .await
        .map_err(QueueError::from)?;
    let bounded = sanitize_design_text(message, 1000);
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
         failure_code = $1, failure_message = $2, retryable = false, finished_at = $3, \
         updated_at = $3 WHERE id = $4 AND state IN ('queued', 'running', 'failed')",
    )
    .bind(failure_code)
    .bind(&bounded)
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await?;
    let mut cancelled = job.clone();
    cancelled.state = CoreJobState::Cancelled;
    cancelled.failure_class = Some(FailureClass::Infrastructure);
    cancelled.failure_code = Some(failure_code.to_owned());
    cancelled.failure_message = Some(bounded.clone());
    cancelled.retryable = false;
    cancelled.finished_at = Some(now);
    cancelled.updated_at = now;
    let event_value = generation_event_value_with_failure(
        &cancelled,
        CoreJobState::Cancelled,
        Some(failure_code),
        Some("infrastructure"),
        false,
        Some(&bounded),
    )?;
    let event = NewEvent::new(
        "design.generation_cancelled",
        Some(job.project_id),
        actor,
        event_value,
        now,
    )
    .with_links(job.task_id, None, actor_worker)
    .with_resource("design_generation_job", job.id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    Ok(())
}

/// Creates the deterministic queued generation job for a study (no worker command yet; the
/// supervisor tick dispatches it). Returns `Ok(None)` when the study has no usable brief or
/// already has an active generation job.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn create_generation_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    study_id: Uuid,
    round_id: Uuid,
    task_id: Option<Uuid>,
    actor_account_id: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
    variant_count: Option<u8>,
    agent_timeout_ms: u64,
) -> ApiResult<Option<GenerationJobRecord>> {
    if let Some(existing) = active_generation_job_in_tx(tx, study_id).await? {
        return Ok(Some(existing));
    }
    let study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let brief = study
        .brief
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map_or_default(|text| sanitize_design_text(text, 16_000));
    if brief.is_empty() {
        return Ok(None);
    }
    let project_row = sqlx::query(
        "SELECT description, default_branch, repository_url, settings->'agent_timeout_ms' AS agent_timeout \
         FROM projects WHERE id = $1",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let project_timeout: Option<Json<Value>> = project_row
        .try_get("agent_timeout")
        .map_err(|_| ApiError::internal_error())?;
    let description: Option<String> = project_row
        .try_get("description")
        .map_err(|_| ApiError::internal_error())?;
    let default_branch: String = project_row
        .try_get("default_branch")
        .map_err(|_| ApiError::internal_error())?;
    let repository_url: Option<String> = project_row
        .try_get("repository_url")
        .map_err(|_| ApiError::internal_error())?;
    let default_branch = if default_branch.trim().is_empty() {
        "dev".to_owned()
    } else {
        default_branch.trim().to_owned()
    };
    let (annotations, visual_evidence) = collect_generation_context_in_tx(tx, &study, now).await?;
    let variants = default_generation_variants(usize::from(variant_count.unwrap_or(3)));
    let job_id = Uuid::now_v7();
    let request_id = Uuid::now_v7();
    let payload = DesignGenerateCommandPayload {
        job_id: atrium_contracts::design::DesignGenerationJobId::from_uuid(job_id),
        study_id: DesignStudyId::from_uuid(study_id),
        round_id: DesignRoundId::from_uuid(round_id),
        request_id: atrium_contracts::ids::RenderRequestId::from_uuid(request_id),
        study_title: bound_text(&sanitize_design_text(study.title.trim(), 200), 200),
        role_key: atrium_core::roles::DESIGNER_ROLE_KEY.to_owned(),
        model: None,
        brief,
        annotations,
        visual_evidence,
        variants,
        // Freeze the model session budget in this plan. Static previews share the
        // output caps with manual rendering, which has its own wall clock.
        limits: RenderLimits {
            wall_timeout_ms: crate::config::effective_agent_timeout_ms(
                agent_timeout_ms,
                project_timeout.and_then(|ms| ms.as_u64()),
            ),
            ..SERVER_RENDER_CAPS
        },
        output_prefix: format!("design/{study_id}/{round_id}/generation"),
        source_ref: Some(default_branch.clone()),
        source_commit: None,
        default_branch,
        project_description: description.map(|value| sanitize_design_text(&value, 4000)),
        repository_url: crate::projects::command_repository_url(repository_url.as_deref()),
    };
    if let Err(issues) = payload.validate() {
        return Err(body_validation_failed(issues));
    }
    let value = serde_json::to_value(&payload).map_err(|_| ApiError::internal_error())?;
    if !fits_command_storage(tx, &value)
        .await
        .map_err(|error| database_error(&error))?
    {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::body(
                "",
                "too_long",
                "Generation command payload exceeds 64 KiB.",
            ),
        ]));
    }
    let plan_hash = generation_plan_hash(&value)?;
    let variant_count_u32 = u32::try_from(payload.variants.len()).unwrap_or(3);
    let idempotency_key = format!("design.generate:{study_id}:{round_id}:{job_id}:{plan_hash}");
    let insert = format!(
        "INSERT INTO design_generation_jobs \
         (id, project_id, study_id, round_id, task_id, command_id, idempotency_key, plan_hash, \
          request_id, study_revision, payload, variant_count, source_ref, source_commit, state, \
          attempt, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NULL, $6, $7, $8, $9, $10, $11, $12, NULL, 'queued', 0, \
                 $13, $14, $14) \
         RETURNING {GENERATION_JOB_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(insert))
        .bind(job_id)
        .bind(project_id)
        .bind(study_id)
        .bind(round_id)
        .bind(task_id)
        .bind(&idempotency_key)
        .bind(&plan_hash)
        .bind(request_id)
        .bind(i64::try_from(study.revision).unwrap_or(i64::MAX))
        .bind(Json(value))
        .bind(i32::try_from(variant_count_u32).unwrap_or(3))
        .bind(payload.source_ref.as_deref())
        .bind(actor_account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let job = map_generation_job_row(&row)?;
    sqlx::query(
        "UPDATE design_studies SET generation_job_id = $1, generation_state = 'queued', \
         generation_failure_class = NULL, generation_failure_code = NULL, \
         generation_failure_message = NULL, generation_retryable = false, updated_at = $2 \
         WHERE id = $3 AND project_id = $4",
    )
    .bind(job.id)
    .bind(now)
    .bind(study_id)
    .bind(project_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let event_value =
        generation_event_value(&job, CoreJobState::Queued).map_err(map_queue_error)?;
    let event = NewEvent::new(
        "design.generation_requested",
        Some(project_id),
        actor,
        event_value,
        now,
    )
    .with_links(study.task_id, None, None)
    .with_resource("design_generation_job", job.id.to_string(), None);
    append_event_in_tx(tx, &event)
        .await
        .map_err(map_queue_error)?;
    Ok(Some(job))
}

/// Cancels an active automatic generation job/command (for example when a human edits the brief
/// or requests an explicit render).
pub(crate) async fn cancel_active_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    actor: QueueActor,
    now: OffsetDateTime,
) -> ApiResult<Option<Uuid>> {
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs \
         WHERE study_id = $1 AND (state IN ('queued', 'running') OR (state = 'failed' AND retryable)) \
         ORDER BY CASE WHEN state IN ('queued', 'running') THEN 0 ELSE 1 END, \
                  created_at DESC, id DESC FOR UPDATE NOWAIT"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(super::cancel::design_lock_error)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let message = sanitize_design_text("Design generation was cancelled or superseded.", 1000);
    let mut primary_job_id: Option<Uuid> = None;
    for row in &rows {
        let job = map_generation_job_row(row)?;
        if primary_job_id.is_none() {
            primary_job_id = Some(job.id);
        }
        invalidate_generation_job_in_tx(tx, &job, "cancelled", &message, actor, None, now)
            .await
            .map_err(map_queue_error)?;
    }
    let primary_job_id = primary_job_id.ok_or_else(ApiError::internal_error)?;
    sqlx::query(
        "UPDATE design_studies SET generation_job_id = $1, generation_state = 'cancelled', \
         generation_failure_class = 'infrastructure', generation_failure_code = 'cancelled', \
         generation_failure_message = $2, generation_retryable = false, updated_at = $3 \
         WHERE id = $4",
    )
    .bind(primary_job_id)
    .bind(&message)
    .bind(now)
    .bind(study_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(Some(primary_job_id))
}

// Studies are assigned to a role, without allocating an implementation desk.
// Linked tasks retain their team override. A malformed override never falls
// back to the runtime's default model or stops dispatch for other projects.
async fn designer_model(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
) -> Result<Option<atrium_contracts::model_defaults::EffectiveModel>, QueueError> {
    let team_id = if let Some(task) = task_id {
        let Some(team) = sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT team_id FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL FOR SHARE",
        ).bind(task).bind(project_id).fetch_optional(tx.as_mut()).await? else {
            return Ok(None);
        };
        team
    } else {
        None
    };
    match crate::model_defaults::resolve_role_model_in(
        tx.as_mut(),
        project_id,
        team_id,
        Some(atrium_core::roles::DESIGNER_ROLE_KEY),
    )
    .await
    {
        Ok(model) => Ok(Some(model)),
        Err(error) if error.code() == ErrorCode::Conflict => Ok(None),
        Err(_) => Err(QueueError::Internal("designer model lookup")),
    }
}

async fn fail_missing_designer_model(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if let Some(command_id) = job.command_id {
        sqlx::query(
            "UPDATE worker_commands SET status='cancelled', finished_at=$1, updated_at=$1 \
             WHERE id=$2 AND status='queued'",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
    }
    fail_generation_job_in_tx(
        tx,
        job,
        "designer_model_required",
        Some("configuration"),
        false,
        "Set a provider/model for the Designer role in project settings and start a new generation.",
        false,
        None,
        now,
    )
    .await
}

/// Deterministic supervisor trigger: dispatches queued generation jobs and retries retryable
/// infrastructure failures on the separate infrastructure budget.
#[allow(clippy::too_many_lines)]
pub(crate) async fn dispatch_pending_generation_jobs_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
    heartbeat_threshold: OffsetDateTime,
    deploy_draining: bool,
) -> Result<(), QueueError> {
    if deploy_draining {
        return Ok(());
    }
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j \
         WHERE ((state = 'queued' AND command_id IS NULL) \
            OR (state = 'failed' AND retryable AND failure_class = 'infrastructure' \
                AND infrastructure_attempts < $1)) \
           AND EXISTS (SELECT FROM projects p WHERE p.id=j.project_id AND p.status='active' AND p.deleted_at IS NULL) \
           AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=j.project_id AND ps.enabled \
             AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$2)) \
           AND NOT EXISTS (SELECT FROM project_loops pl WHERE pl.project_id=j.project_id \
             AND (pl.state <> 'active' OR pl.only_task_id IS NOT NULL OR pl.deadline_at <= $2 \
               OR (pl.only_generation_job_id IS NOT NULL AND (pl.only_generation_job_id<>j.id \
                 OR pl.generation_attempts_used<>j.attempt OR j.state<>'queued' OR pl.deadline_at IS NULL)))) \
         ORDER BY EXISTS (SELECT FROM project_loops pl WHERE pl.project_id=j.project_id \
             AND pl.only_generation_job_id=j.id) DESC, created_at ASC, id ASC LIMIT 50 FOR UPDATE SKIP LOCKED"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(i32::try_from(MAX_GENERATION_INFRA_ATTEMPTS).unwrap_or(i32::MAX))
        .bind(now)
        .fetch_all(tx.as_mut())
        .await?;
    for row in rows {
        let mut job = map_generation_job_row(&row)
            .map_err(|_| QueueError::CorruptRow("design_generation_job"))?;
        // Filter before LIMIT so a paused queue cannot starve the selected job.
        // Lock and recheck before resolving a model or reserving any money.
        if !crate::queue::tx::loop_permits_generation_in_tx(
            tx,
            job.project_id,
            job.id,
            job.attempt,
            now,
        )
        .await?
        {
            continue;
        }
        let locked = sqlx::query(
            "SELECT id FROM design_studies WHERE id=$1 AND project_id=$2 FOR UPDATE SKIP LOCKED",
        )
        .bind(job.study_id)
        .bind(job.project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        if locked.is_none() {
            continue;
        }
        let study = load_study(tx.as_mut(), job.project_id, job.study_id)
            .await?
            .ok_or(QueueError::CorruptRow("design_study"))?;
        if matches!(
            study.state,
            DesignStudyState::Approved
                | DesignStudyState::Rejected
                | DesignStudyState::Archived
                | DesignStudyState::VariantsReady
                | DesignStudyState::Rendering
        ) {
            invalidate_generation_job_in_tx(
                tx,
                &job,
                "cancelled",
                "Design generation was superseded by study state.",
                QueueActor::System,
                None,
                now,
            )
            .await?;
            continue;
        }
        if generation_revision_matches(&job, &study)
            && let Err(problem) = plan::checked(&job)
        {
            problem.reject(tx, &job, now).await?;
            continue;
        }
        if !generation_job_matches_study(&job, &study) {
            invalidate_generation_job_in_tx(
                tx,
                &job,
                "cancelled",
                "Design generation was superseded by a changed study revision.",
                QueueActor::System,
                None,
                now,
            )
            .await?;
            continue;
        }
        if !source_is_current(tx, &study, &job, now).await? {
            plan::Problem::CaptureUnavailable
                .reject(tx, &job, now)
                .await?;
            continue;
        }
        let task_id = job.task_id.or(study.task_id);
        let Some(selection) = designer_model(tx, job.project_id, task_id).await? else {
            fail_generation_job_in_tx(
                tx,
                &job,
                "config_invalid",
                Some("configuration"),
                false,
                "Check the linked task and Designer model before starting a new generation.",
                false,
                None,
                now,
            )
            .await?;
            continue;
        };
        let was_retry = job.state == CoreJobState::Failed;
        let next_attempt = job.attempt.saturating_add(1);
        let command_id = Uuid::now_v7();
        let command_key = format!("design.generate:{}:attempt:{next_attempt}", job.id);
        let mut command_payload = job
            .payload
            .clone()
            .ok_or(QueueError::CorruptRow("generation plan"))?;
        command_payload.repository_url =
            crate::projects::command_repository_url(command_payload.repository_url.as_deref());
        command_payload.model = selection.full_reference();
        if command_payload.model.is_none()
            && super::availability::requires_explicit_model(
                tx,
                job.project_id,
                now,
                heartbeat_threshold,
            )
            .await?
        {
            fail_missing_designer_model(tx, &job, now).await?;
            continue;
        }
        let payload_value = serde_json::to_value(&command_payload)
            .map_err(|_| QueueError::Internal("generation payload encoding"))?;
        if command_payload.validate().is_err() {
            plan::Problem::Invalid.reject(tx, &job, now).await?;
            continue;
        }
        if !fits_command_storage(tx, &payload_value).await? {
            plan::Problem::TooLarge.reject(tx, &job, now).await?;
            continue;
        }
        // Reserve the design model-call budget atomically through the shared project/day (and
        // optional linked task) gate before any worker command exists. A waiting/blocked project
        // leaves the generation job queued without a command so a later supervisor tick can
        // reserve and dispatch it once capacity is available.
        let (budget_outcome, _estimate) =
            reserve_design_generation_in_tx(tx, job.project_id, job.id, task_id, command_id, now)
                .await
                .map_err(QueueError::from)?;
        if !budget_outcome.evaluation.is_allowed() {
            continue;
        }
        let insert = "INSERT INTO worker_commands \
             (id, project_id, task_id, run_id, kind, status, idempotency_key, payload, priority, \
              created_at, updated_at) \
              VALUES ($1, $2, $3, NULL, 'design.generate', 'queued', $4, $5, $6, $7, $7) \
              ON CONFLICT (idempotency_key) DO NOTHING";
        let result = sqlx::query(insert)
            .bind(command_id)
            .bind(job.project_id)
            .bind(task_id)
            .bind(&command_key)
            .bind(Json(payload_value))
            .bind(900_000_i32)
            .bind(now)
            .execute(tx.as_mut())
            .await?;
        if result.rows_affected() == 0 {
            // A unique violation would poison the entire PostgreSQL transaction.
            // Fail closed and release the new reservation without adopting the old command.
            plan::Problem::Occupied.reject(tx, &job, now).await?;
            continue;
        }
        let brief = study.brief.clone().unwrap_or_default();
        let new_revision: i64 = sqlx::query_scalar(
            "UPDATE design_studies SET state = 'generating', status = 'brief_ready', \
             brief_approved_by = COALESCE(brief_approved_by, created_by), \
             brief_approved_at = COALESCE(brief_approved_at, $1), \
             generation_job_id = $2, generation_state = 'queued', \
             generation_failure_class = NULL, generation_failure_code = NULL, \
             generation_failure_message = NULL, generation_retryable = false, \
             revision = revision + 1, updated_at = $1 WHERE id = $3 RETURNING revision",
        )
        .bind(now)
        .bind(job.id)
        .bind(study.id)
        .fetch_one(tx.as_mut())
        .await?;
        sqlx::query(
            "UPDATE design_generation_jobs SET state = 'queued', command_id = $1, \
             source_commit = COALESCE(source_commit, NULL), failure_class = NULL, \
             failure_code = NULL, failure_message = NULL, retryable = false, started_at = NULL, \
             finished_at = NULL, study_revision = $2, updated_at = $3 WHERE id = $4",
        )
        .bind(command_id)
        .bind(new_revision)
        .bind(now)
        .bind(job.id)
        .execute(tx.as_mut())
        .await?;
        sqlx::query(
            "UPDATE design_rounds SET brief_snapshot = $1, adapter = 'static-html', \
             adapter_config = '{}'::jsonb, source_ref = $2, state = 'render_requested', \
             updated_at = $3 WHERE id = $4 AND study_id = $5",
        )
        .bind(&brief)
        .bind(job.source_ref.as_deref())
        .bind(now)
        .bind(job.round_id)
        .bind(job.study_id)
        .execute(tx.as_mut())
        .await?;
        job.command_id = Some(command_id);
        job.state = CoreJobState::Queued;
        job.failure_class = None;
        job.failure_code = None;
        job.failure_message = None;
        job.retryable = false;
        job.started_at = None;
        job.finished_at = None;
        job.study_revision = u64::try_from(new_revision).unwrap_or(job.study_revision);
        job.updated_at = now;
        let event_value = generation_event_value(&job, CoreJobState::Queued)
            .map_err(|_| QueueError::Internal("generation event encoding"))?;
        let event = NewEvent::new(
            "design.generation_requested",
            Some(job.project_id),
            QueueActor::System,
            event_value,
            now,
        )
        .with_links(task_id, None, None)
        .with_resource("design_generation_job", job.id.to_string(), None);
        append_event_in_tx(tx, &event).await?;
        record_queue_audit_in_tx(
            tx,
            QueueActor::System,
            if was_retry {
                "design.generate.retry_scheduled"
            } else {
                "design.generate.dispatched"
            },
            Some(job.project_id),
            "design_generation_job",
            job.id,
            json!({
                "job_id": job.id,
                "study_id": job.study_id,
                "round_id": job.round_id,
                "command_id": command_id,
                "attempt": next_attempt,
                "retry": was_retry,
                "variant_count": job.variant_count,
            }),
        )
        .await?;
    }
    Ok(())
}

/// Claimed `design.generate` command ready to be turned into a wire command envelope.
pub(crate) struct ClaimedDesignGenerate {
    pub command_id: Uuid,
    pub project_id: Uuid,
    pub task_id: Option<Uuid>,
    pub idempotency_key: String,
    pub attempt: u32,
    pub lease_id: Uuid,
    pub lease_token: String,
    pub lease_expires_at: OffsetDateTime,
    pub issued_at: OffsetDateTime,
    pub payload: DesignGenerateCommandPayload,
}

#[derive(Debug, Clone)]
struct GenerationCommandLeaseRow {
    id: Uuid,
    project_id: Uuid,
    task_id: Option<Uuid>,
    status: String,
    worker_id: Option<Uuid>,
    lease_id: Option<Uuid>,
    lease_expires_at: Option<OffsetDateTime>,
    lease_token_hash: Option<String>,
    attempt: u32,
    result: Option<Value>,
    finished_at: Option<OffsetDateTime>,
    idempotency_key: String,
}

fn parse_command_status(raw: &str) -> Result<CommandStatus, QueueError> {
    CommandStatus::parse(raw).ok_or(QueueError::CorruptRow("command status"))
}

async fn lock_command_row(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
) -> Result<Option<(GenerationCommandLeaseRow, String, String)>, QueueError> {
    let row = sqlx::query(
        "SELECT id, project_id, task_id, kind, status, worker_id, lease_id, \
         command_lease_deadline(lease_expires_at, lease_renewed_at, $2) AS lease_expires_at, \
         lease_token_hash, attempt, result, finished_at, idempotency_key, payload::text AS payload \
         FROM worker_commands WHERE id = $1 FOR UPDATE",
    )
    .bind(command_id)
    .bind(DEFAULT_LEASE_TTL)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let kind: String = row.try_get("kind")?;
    let idempotency_key: String = row.try_get("idempotency_key")?;
    let payload: String = row.try_get("payload")?;
    let attempt_raw: i32 = row.try_get("attempt")?;
    let result: Option<Json<Value>> = row.try_get("result")?;
    Ok(Some((
        GenerationCommandLeaseRow {
            id: row.try_get("id")?,
            project_id: row.try_get("project_id")?,
            task_id: row.try_get("task_id")?,
            status: row.try_get("status")?,
            worker_id: row.try_get("worker_id")?,
            lease_id: row.try_get("lease_id")?,
            lease_expires_at: row.try_get("lease_expires_at")?,
            lease_token_hash: row.try_get("lease_token_hash")?,
            attempt: u32::try_from(attempt_raw).unwrap_or(0),
            result: result.map(|value| value.0),
            finished_at: row.try_get("finished_at")?,
            idempotency_key,
        },
        kind,
        payload,
    )))
}

async fn load_job_by_command(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
) -> Result<Option<GenerationJobRecord>, QueueError> {
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs \
         WHERE command_id = $1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command_id)
        .fetch_optional(tx.as_mut())
        .await?;
    if let Some(row) = row {
        return map_generation_job_row(&row)
            .map(Some)
            .map_err(|_| QueueError::CorruptRow("design_generation_job"));
    }
    // A retried job points `command_id` at its newest command. Late usage from an earlier
    // attempt still belongs to the same job, so resolve it from the deterministic per-command
    // idempotency key (`design.generate:{job_id}:attempt:{n}`) and lock that job row.
    let idempotency_key: Option<String> = sqlx::query_scalar(
        "SELECT idempotency_key FROM worker_commands \
         WHERE id = $1 AND kind = 'design.generate'",
    )
    .bind(command_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(idempotency_key) = idempotency_key else {
        return Ok(None);
    };
    let Some(job_id) = idempotency_key
        .strip_prefix("design.generate:")
        .and_then(|rest| rest.split(':').next())
        .and_then(|token| Uuid::parse_str(token).ok())
    else {
        return Ok(None);
    };
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs \
         WHERE id = $1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref()
        .map(map_generation_job_row)
        .transpose()
        .map_err(|_| QueueError::CorruptRow("design_generation_job"))
}

fn lease_is_valid(
    row: &GenerationCommandLeaseRow,
    worker_id: Uuid,
    lease_id: Uuid,
    lease_token: &str,
    now: OffsetDateTime,
) -> bool {
    let status = CommandStatus::parse(&row.status);
    if !status.is_some_and(CommandStatus::is_active) {
        return false;
    }
    if row.worker_id != Some(worker_id) || row.lease_id != Some(lease_id) {
        return false;
    }
    let Some(expires_at) = row.lease_expires_at else {
        return false;
    };
    if expires_at <= now {
        return false;
    }
    let Some(hash) = row.lease_token_hash.as_deref() else {
        return false;
    };
    verify_hashed_secret(lease_token, hash)
}

fn cancelled_design_command_idempotency_key(original: &str, command_id: Uuid) -> String {
    let suffix = format!(":cancelled:{command_id}");
    let original_len = original.chars().count();
    let suffix_len = suffix.chars().count();
    if original_len + suffix_len <= 300 {
        return format!("{original}{suffix}");
    }
    let keep = 300usize.saturating_sub(suffix_len);
    let prefix: String = original.chars().take(keep).collect();
    format!("{prefix}{suffix}")
}

/// Claims the next queued `design.generate` command for a worker.
#[allow(clippy::too_many_lines)]
pub(crate) async fn claim_design_generate_if_next(
    state: &AppState,
    worker_id: Uuid,
    allowed_project_ids: &[Uuid],
    allowed_team_ids: Option<&[Uuid]>,
    kind_whitelist: &[String],
    available_slots: u32,
    now: OffsetDateTime,
) -> Result<Option<ClaimedDesignGenerate>, QueueError> {
    if available_slots == 0
        || allowed_project_ids.is_empty()
        || !kind_whitelist.iter().any(|kind| kind == "design.generate")
    {
        return Ok(None);
    }
    let mut tx = state.pool().begin().await?;
    if super::worker::lock_design_worker(&mut tx, worker_id, "design.generate", now)
        .await?
        .is_none()
    {
        tx.rollback().await?;
        return Ok(None);
    }
    // A worker can appear after dispatch. Prefer commands it can actually
    // execute so an older job awaiting another worker never blocks them.
    let candidate_sql = format!(
        "SELECT c.id, (c.payload->>'model' IS NULL AND 'explicit-model-required-v1' = ANY(w.capability_tags)) AS needs_model
         FROM worker_commands c JOIN workers w ON w.id=$3
         WHERE c.status='queued' AND c.project_id=ANY($1)
           AND ($2::uuid[] IS NULL OR EXISTS (SELECT 1 FROM tasks t
                WHERE t.id=c.task_id AND t.project_id=c.project_id AND t.deleted_at IS NULL
                AND t.team_id=ANY($2)))
           AND c.kind='design.generate' AND {}
           AND EXISTS (SELECT 1 FROM projects p WHERE p.id=c.project_id AND p.status='active' AND p.deleted_at IS NULL)
           AND NOT EXISTS (SELECT 1 FROM project_loops pl WHERE pl.project_id=c.project_id
               AND (pl.state <> 'active' OR pl.only_task_id IS NOT NULL OR pl.deadline_at <= $4
                 OR (pl.only_generation_job_id IS NOT NULL AND NOT EXISTS (
                    SELECT FROM design_generation_jobs j WHERE j.project_id=pl.project_id
                    AND j.id=pl.only_generation_job_id AND j.command_id=c.id AND j.state='queued'
                    AND j.attempt=pl.generation_attempts_used AND pl.deadline_at IS NOT NULL))))
           AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=c.project_id AND ps.enabled
               AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$4))
         ORDER BY needs_model, c.priority DESC, c.created_at ASC, c.id ASC
         FOR UPDATE OF c SKIP LOCKED LIMIT 1",
        super::availability::OFFERS_DESIGN_MODEL
    );
    let candidate = sqlx::query(sqlx::AssertSqlSafe(candidate_sql))
        .bind(allowed_project_ids)
        .bind(allowed_team_ids)
        .bind(worker_id)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(candidate) = candidate else {
        tx.rollback().await?;
        return Ok(None);
    };
    let command_id: Uuid = candidate.try_get("id")?;
    let (row, kind, payload_text) = lock_command_row(&mut tx, command_id)
        .await?
        .ok_or_else(|| QueueError::Internal("command reload"))?;
    if kind != "design.generate" || row.status != "queued" {
        tx.rollback().await?;
        return Ok(None);
    }
    let Some(job) = load_job_by_command(&mut tx, command_id).await? else {
        sqlx::query(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1 \
             WHERE id = $2 AND status = 'queued'",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
        tx.commit().await?;
        return Ok(None);
    };
    if !crate::queue::tx::loop_permits_generation_in_tx(
        &mut tx,
        row.project_id,
        job.id,
        job.attempt,
        now,
    )
    .await?
    {
        tx.rollback().await?;
        return Ok(None);
    }
    if job.state != CoreJobState::Queued || job.command_id != Some(command_id) {
        sqlx::query(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1 \
             WHERE id = $2 AND status = 'queued'",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
        tx.commit().await?;
        return Ok(None);
    }
    let Some(study) = super::worker::lock_study(&mut tx, job.study_id).await? else {
        sqlx::query(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1 \
             WHERE id = $2 AND status = 'queued'",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
        tx.commit().await?;
        return Ok(None);
    };
    if !generation_revision_matches(&job, &study) {
        invalidate_generation_job_in_tx(
            &mut tx,
            &job,
            "cancelled",
            "Design generation was superseded by a changed study revision.",
            QueueActor::System,
            None,
            now,
        )
        .await?;
        tx.commit().await?;
        return Ok(None);
    }
    let payload = match plan::command(&job, &payload_text) {
        Ok(payload)
            if generation_job_matches_study(&job, &study)
                && row.project_id == job.project_id
                && row.task_id == job.task_id =>
        {
            payload
        }
        problem => {
            problem
                .err()
                .unwrap_or(plan::Problem::Invalid)
                .reject(&mut tx, &job, now)
                .await?;
            tx.commit().await?;
            return Ok(None);
        }
    };
    if candidate.try_get::<bool, _>("needs_model")? {
        let age_ms = i64::try_from(state.config().worker_offline_after_ms()).unwrap_or(i64::MAX);
        if super::availability::requires_explicit_model(
            &mut tx,
            job.project_id,
            now,
            now.saturating_sub(time::Duration::milliseconds(age_ms)),
        )
        .await?
        {
            fail_missing_designer_model(&mut tx, &job, now).await?;
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }
        return Ok(None);
    }
    if !design_generation_reservation_valid_for_claim_in_tx(
        &mut tx,
        row.project_id,
        job.id,
        command_id,
        now,
    )
    .await
    .map_err(QueueError::from)?
    {
        // Missing/expired reservation: never launch a paid generation call. Cancel the stale
        // queued command, free its deterministic idempotency key and leave the job queued so the
        // next supervisor tick can re-reserve and dispatch a fresh command. The freed key is
        // command-scoped so repeated pre-claim expirations never collide with earlier cancellations.
        let freed_key = cancelled_design_command_idempotency_key(&row.idempotency_key, command_id);
        sqlx::query(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1, \
             lease_token_hash = NULL, idempotency_key = $2 \
             WHERE id = $3 AND status = 'queued'",
        )
        .bind(now)
        .bind(&freed_key)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
        sqlx::query(
            "UPDATE design_generation_jobs SET command_id = NULL, state = 'queued', updated_at = $1 \
             WHERE id = $2 AND state = 'queued'",
        )
        .bind(now)
        .bind(job.id)
        .execute(tx.as_mut())
        .await?;
        tx.commit().await?;
        return Ok(None);
    }
    let selection = designer_model(&mut tx, job.project_id, job.task_id).await?;
    let changed = selection.is_none_or(|model| model.full_reference() != payload.model);
    if changed || !source_is_current(&mut tx, &study, &job, now).await? {
        let problem = if changed {
            plan::Problem::ModelChanged
        } else {
            plan::Problem::CaptureUnavailable
        };
        problem.reject(&mut tx, &job, now).await?;
        tx.commit().await?;
        return Ok(None);
    }
    let lease_id = Uuid::now_v7();
    let lease_token = generate_session_token()?;
    let lease_token_hash = hash_secret(&lease_token);
    let lease_expires_at = now
        .checked_add(DEFAULT_LEASE_TTL)
        .ok_or(QueueError::Internal("lease expiry"))?;
    // A claim immediately before reservation expiry must still cover the new command lease so
    // capacity cannot be released while the claimed generation is running.
    extend_design_generation_reservation_for_lease_in_tx(
        &mut tx,
        row.project_id,
        job.id,
        command_id,
        lease_expires_at,
        now,
    )
    .await
    .map_err(QueueError::from)?;
    let attempt = job.attempt.saturating_add(row.attempt.saturating_add(1));
    let updated = sqlx::query(
        "UPDATE worker_commands SET status = 'running', worker_id = $1, lease_id = $2, \
         lease_token_hash = $3, lease_expires_at = $4, claimed_at = $5, started_at = $5, \
         attempt = $6, updated_at = $5 \
         WHERE id = $7 AND status = 'queued'",
    )
    .bind(worker_id)
    .bind(lease_id)
    .bind(&lease_token_hash)
    .bind(lease_expires_at)
    .bind(now)
    .bind(i32::try_from(attempt).unwrap_or(i32::MAX))
    .bind(command_id)
    .execute(tx.as_mut())
    .await?;
    if updated.rows_affected() != 1 {
        return Err(QueueError::Conflict(
            "Design generation command could not be claimed.",
        ));
    }
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'running', attempt = $1, started_at = $2, \
         updated_at = $2 WHERE id = $3 AND state = 'queued'",
    )
    .bind(i32::try_from(attempt).unwrap_or(i32::MAX))
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await?;
    sqlx::query(
        "UPDATE design_rounds SET state = 'rendering', updated_at = $1 \
         WHERE id = $2 AND study_id = $3 AND state IN ('brief_ready', 'render_requested')",
    )
    .bind(now)
    .bind(job.round_id)
    .bind(job.study_id)
    .execute(tx.as_mut())
    .await?;
    sqlx::query(
        "UPDATE design_studies SET state = 'generating', status = 'brief_ready', \
         generation_state = 'running', updated_at = $1 WHERE id = $2",
    )
    .bind(now)
    .bind(job.study_id)
    .execute(tx.as_mut())
    .await?;
    record_queue_audit_in_tx(
        &mut tx,
        QueueActor::Worker(worker_id),
        "queue.command_claimed",
        Some(row.project_id),
        "worker_command",
        command_id,
        json!({
            "command_id": command_id,
            "task_id": row.task_id,
            "worker_id": worker_id,
            "lease_id": lease_id,
            "kind": "design.generate",
            "attempt": attempt,
            "design_generation_job_id": job.id,
            "study_id": job.study_id,
            "round_id": job.round_id,
        }),
    )
    .await?;
    let started_job = GenerationJobRecord {
        state: CoreJobState::Running,
        command_id: Some(command_id),
        attempt,
        started_at: Some(now),
        updated_at: now,
        ..job.clone()
    };
    let event_value = generation_event_value(&started_job, CoreJobState::Running)
        .map_err(|_| QueueError::Internal("generation event encoding"))?;
    let event = NewEvent::new(
        "design.generation_started",
        Some(job.project_id),
        QueueActor::Worker(worker_id),
        event_value,
        now,
    )
    .with_links(row.task_id, None, Some(worker_id))
    .with_resource("design_generation_job", job.id.to_string(), None);
    append_event_in_tx(&mut tx, &event).await?;
    tx.commit().await?;
    Ok(Some(ClaimedDesignGenerate {
        command_id,
        project_id: row.project_id,
        task_id: row.task_id,
        idempotency_key: row.idempotency_key,
        attempt,
        lease_id,
        lease_token,
        lease_expires_at,
        issued_at: now,
        payload,
    }))
}

/// Recovers expired `design.generate` leases as infrastructure failures (no task attempt consumed).
#[allow(clippy::too_many_lines)]
pub(crate) async fn recover_expired_design_generation_jobs(
    pool: &PgPool,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    loop {
        let mut tx = pool.begin().await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM worker_commands \
             WHERE kind = 'design.generate' AND status IN ('claimed', 'running') \
               AND command_lease_deadline(lease_expires_at, lease_renewed_at, $2) <= $1 \
             ORDER BY command_lease_deadline(lease_expires_at, lease_renewed_at, $2), id \
             LIMIT 25 FOR UPDATE SKIP LOCKED",
        )
        .bind(now)
        .bind(DEFAULT_LEASE_TTL)
        .fetch_all(tx.as_mut())
        .await?;
        if ids.is_empty() {
            tx.commit().await?;
            break;
        }
        for command_id in ids {
            let Some((row, kind, payload_text)) = lock_command_row(&mut tx, command_id).await?
            else {
                continue;
            };
            if kind != "design.generate" {
                continue;
            }
            let Some(job) = load_job_by_command(&mut tx, command_id).await? else {
                sqlx::query(
                    "UPDATE worker_commands SET status = 'failed', finished_at = $1, updated_at = $1, \
                     lease_token_hash = NULL WHERE id = $2 AND status IN ('claimed', 'running')",
                )
                .bind(now)
                .bind(command_id)
                .execute(tx.as_mut())
                .await?;
                continue;
            };
            let stored = json!({
                "server_recovered": true,
                "lease_id": row.lease_id,
                "worker_id": row.worker_id,
                "idempotency_key": null,
                "status": "failed",
                "started_at_ms": row.lease_expires_at.map(|_| unix_millis(now)),
                "finished_at_ms": unix_millis(now),
                "result": null,
                "error": {
                    "code": "lease_expired",
                    "classification": "infrastructure",
                    "retryable": true,
                    "message": "Generation lease expired on the worker.",
                    "details": {},
                },
                "usage": null,
                "artifacts": [],
            });
            let stored = normalize_json_value(&stored, MAX_RESULT_BYTES)?;
            sqlx::query(
                "UPDATE worker_commands SET status = 'failed', result = $1, finished_at = $2, \
                 updated_at = $2 \
                 WHERE id = $3 AND status IN ('claimed', 'running')",
            )
            .bind(Json(stored))
            .bind(now)
            .bind(command_id)
            .execute(tx.as_mut())
            .await?;
            // The lookup also resolves earlier commands for late usage. Never
            // release the reservation of a newer attempt on the same job.
            if job.command_id != Some(command_id) || job.state != CoreJobState::Running {
                continue;
            }
            release_design_generation_reservations_in_tx(
                &mut tx,
                job.project_id,
                job.id,
                "expired",
                now,
            )
            .await
            .map_err(QueueError::from)?;
            let study = super::worker::lock_study(&mut tx, job.study_id).await?;
            let Some(study) = study.filter(|study| generation_revision_matches(&job, study)) else {
                invalidate_generation_job_in_tx(
                    &mut tx,
                    &job,
                    "cancelled",
                    "Design generation was superseded by a changed study revision.",
                    QueueActor::System,
                    row.worker_id,
                    now,
                )
                .await?;
                continue;
            };
            if let Err(problem) = plan::command(&job, &payload_text).and_then(|_| {
                generation_job_matches_study(&job, &study)
                    .then_some(())
                    .ok_or(plan::Problem::Invalid)
            }) {
                problem.reject(&mut tx, &job, now).await?;
                continue;
            }
            if !source_is_current(&mut tx, &study, &job, now).await? {
                plan::Problem::CaptureUnavailable
                    .reject(&mut tx, &job, now)
                    .await?;
                continue;
            }
            let message = sanitize_design_text("Generation lease expired on the worker.", 1000);
            fail_generation_job_in_tx(
                &mut tx,
                &job,
                "lease_expired",
                Some("infrastructure"),
                true,
                &message,
                false,
                row.worker_id,
                now,
            )
            .await?;
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Renews an active `design.generate` lease.
pub(crate) async fn renew_design_generation_lease(
    state: &AppState,
    command_id: Uuid,
    worker_id: Uuid,
    lease_id: Uuid,
    lease_token: &str,
    extend_ms: Option<u64>,
    now: OffsetDateTime,
) -> Result<LeaseRenewal, QueueError> {
    if lease_token.trim().is_empty() {
        return Err(QueueError::LeaseLost);
    }
    let expires_at = QueueConfig::default().renewed_lease_expiry(now, extend_ms)?;
    let mut tx = state.pool().begin().await?;
    let Some((row, kind, _payload)) = lock_command_row(&mut tx, command_id).await? else {
        return Err(QueueError::LeaseLost);
    };
    if kind != "design.generate" || !lease_is_valid(&row, worker_id, lease_id, lease_token, now) {
        return Err(QueueError::LeaseLost);
    }
    let Some(job) = load_job_by_command(&mut tx, command_id).await? else {
        return Err(QueueError::LeaseLost);
    };
    let reservation_valid = design_generation_reservation_valid_for_claim_in_tx(
        &mut tx,
        row.project_id,
        job.id,
        command_id,
        now,
    )
    .await
    .map_err(QueueError::from)?;
    if !reservation_valid {
        // Persist the expired release before rejecting the lease renewal so capacity is freed while
        // the worker is told to stop and never launches an unreserved continuation.
        tx.commit().await?;
        return Err(QueueError::LeaseLost);
    }
    let result = sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = $1, updated_at = $2 \
         WHERE id = $3 AND kind = 'design.generate' AND status IN ('claimed', 'running') \
           AND lease_id = $4 AND worker_id = $5",
    )
    .bind(expires_at)
    .bind(now)
    .bind(command_id)
    .bind(lease_id)
    .bind(worker_id)
    .execute(tx.as_mut())
    .await?;
    if result.rows_affected() != 1 {
        return Err(QueueError::LeaseLost);
    }
    // Keep the design budget reservation alive for as long as the renewed lease keeps the paid
    // generation running, even across the original reservation/lease expiry.
    extend_design_generation_reservation_for_lease_in_tx(
        &mut tx,
        row.project_id,
        job.id,
        command_id,
        expires_at,
        now,
    )
    .await
    .map_err(QueueError::from)?;
    tx.commit().await?;
    Ok(LeaseRenewal {
        command_id,
        lease_id,
        expires_at,
    })
}

/// Appends a deduplicated worker event batch for an active `design.generate` lease.
#[allow(clippy::too_many_lines)]
pub(crate) async fn append_design_generation_events(
    state: &AppState,
    request: &AppendWorkerEventsRequest,
) -> Result<EventBatchAck, QueueError> {
    if request.lease_token.trim().is_empty() {
        return Err(QueueError::LeaseLost);
    }
    if request.events.is_empty() || request.events.len() > MAX_EVENT_BATCH_SIZE {
        return Err(QueueError::Validation(
            "Event batch must contain between 1 and 200 events.",
        ));
    }
    let mut normalized = Vec::with_capacity(request.events.len());
    let mut previous_seq = 0_u64;
    for event in &request.events {
        if event.worker_seq == 0 {
            return Err(QueueError::Validation("worker_seq starts at 1."));
        }
        if event.worker_seq <= previous_seq {
            return Err(QueueError::Validation(
                "worker_seq must strictly increase within a batch.",
            ));
        }
        validate_event_type(&event.event_type)?;
        let payload = normalize_object_payload(&event.payload, MAX_PAYLOAD_BYTES)?;
        normalized.push((
            event.worker_seq,
            event.event_type.as_str(),
            event.occurred_at,
            payload,
        ));
        previous_seq = event.worker_seq;
    }
    let mut tx = state.pool().begin().await?;
    let Some((row, kind, _payload)) = lock_command_row(&mut tx, request.command_id).await? else {
        return Err(QueueError::LeaseLost);
    };
    if kind != "design.generate"
        || !lease_is_valid(
            &row,
            request.worker_id,
            request.lease_id,
            &request.lease_token,
            request.now,
        )
    {
        return Err(QueueError::LeaseLost);
    }
    let existing_sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events \
         WHERE command_id = $1 AND worker_seq IS NOT NULL ORDER BY worker_seq ASC"
    );
    let existing_rows = sqlx::query(sqlx::AssertSqlSafe(existing_sql))
        .bind(request.command_id)
        .fetch_all(tx.as_mut())
        .await?;
    let mut existing = BTreeMap::new();
    for row in &existing_rows {
        let record = map_event_row(row)?;
        if let Some(seq) = record.worker_seq {
            existing.insert(seq, record);
        }
    }
    let mut stored_max = existing.keys().copied().max().unwrap_or(0);
    let mut appended = 0_u64;
    let job_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM design_generation_jobs WHERE command_id = $1")
            .bind(request.command_id)
            .fetch_optional(tx.as_mut())
            .await?;
    for (worker_seq, event_type, occurred_at, payload) in normalized {
        if let Some(previous) = existing.get(&worker_seq) {
            if previous.event_type != event_type || previous.payload != payload {
                return Err(QueueError::IdempotencyConflict(
                    "Worker event sequence was reused with a different payload.",
                ));
            }
            continue;
        }
        if worker_seq != stored_max.saturating_add(1) {
            return Err(QueueError::Validation(
                "Worker event sequence must increase without gaps.",
            ));
        }
        let resource = match job_id {
            Some(job_id) => ("design_generation_job".to_owned(), job_id.to_string()),
            None => ("worker_command".to_owned(), row.id.to_string()),
        };
        let event = NewEvent::new(
            event_type,
            Some(row.project_id),
            QueueActor::Worker(request.worker_id),
            payload,
            occurred_at,
        )
        .with_links(row.task_id, None, Some(request.worker_id))
        .with_worker_command(row.id, worker_seq)
        .with_resource(resource.0, resource.1, None)
        .with_dedupe_key(format!("worker_event:{}:{worker_seq}", row.id));
        append_event_in_tx(&mut tx, &event).await?;
        appended += 1;
        stored_max = worker_seq;
    }
    sqlx::query("UPDATE worker_commands SET updated_at = $1 WHERE id = $2")
        .bind(request.now)
        .bind(request.command_id)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    Ok(EventBatchAck {
        accepted_up_to: stored_max,
        appended,
    })
}

fn command_target_status(status: CommandCompletionStatus) -> CommandStatus {
    match status {
        CommandCompletionStatus::Succeeded => CommandStatus::Completed,
        CommandCompletionStatus::Failed => CommandStatus::Failed,
        CommandCompletionStatus::Cancelled => CommandStatus::Cancelled,
    }
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
async fn settle_auto_render_mirror_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
    now: OffsetDateTime,
    success: bool,
    failure_class: Option<&str>,
    failure_code: Option<&str>,
    failure_message: Option<&str>,
    retryable: bool,
) -> Result<(), QueueError> {
    let command_status = if success {
        "completed"
    } else if failure_class == Some("cancelled") {
        "cancelled"
    } else {
        "failed"
    };
    sqlx::query(
        "UPDATE worker_commands SET status = $1, finished_at = $2, updated_at = $2 \
         WHERE id IN ( \
             SELECT command_id FROM design_render_jobs \
             WHERE study_id = $3 AND auto_generated AND command_id IS NOT NULL \
               AND state IN ('queued', 'running') \
         ) AND status IN ('queued', 'claimed', 'running')",
    )
    .bind(command_status)
    .bind(now)
    .bind(study_id)
    .execute(tx.as_mut())
    .await?;
    if success {
        sqlx::query(
            "UPDATE design_render_jobs SET state = 'succeeded', failure_class = NULL, \
             failure_code = NULL, failure_message = NULL, retryable = false, \
             finished_at = $1, updated_at = $1 \
             WHERE study_id = $2 AND auto_generated AND state IN ('queued', 'running')",
        )
        .bind(now)
        .bind(study_id)
        .execute(tx.as_mut())
        .await?;
    } else if failure_class == Some("cancelled") {
        sqlx::query(
            "UPDATE design_render_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
             failure_code = 'cancelled', failure_message = $1, retryable = false, \
             finished_at = $2, updated_at = $2 \
             WHERE study_id = $3 AND auto_generated AND state IN ('queued', 'running')",
        )
        .bind(failure_message.unwrap_or("Automatic generation was superseded."))
        .bind(now)
        .bind(study_id)
        .execute(tx.as_mut())
        .await?;
    } else {
        let class = failure_class.unwrap_or("infrastructure");
        let code = failure_code.unwrap_or("generation_failed");
        let message = failure_message.unwrap_or("Design generation failed.");
        sqlx::query(
            "UPDATE design_render_jobs SET state = 'failed', failure_class = $1, \
             failure_code = $2, failure_message = $3, retryable = $4, \
             finished_at = $5, updated_at = $5 \
             WHERE study_id = $6 AND auto_generated AND state IN ('queued', 'running')",
        )
        .bind(class)
        .bind(code)
        .bind(message)
        .bind(retryable)
        .bind(now)
        .bind(study_id)
        .execute(tx.as_mut())
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) async fn fail_generation_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    raw_code: &str,
    proposed_classification: Option<&str>,
    retryable: bool,
    message: &str,
    cancelled: bool,
    actor_worker: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let first = classify_generation_failure(
        raw_code,
        proposed_classification,
        retryable,
        0,
        MAX_GENERATION_INFRA_ATTEMPTS,
        0,
        MAX_GENERATION_TASK_ATTEMPTS,
    );
    let infra_attempts = if !cancelled && first.class.is_infrastructure() {
        job.infrastructure_attempts.saturating_add(1)
    } else {
        job.infrastructure_attempts
    };
    let task_attempts = if !cancelled && first.class.is_task_attributable() {
        job.task_attempts.saturating_add(1)
    } else {
        job.task_attempts
    };
    let proposed = if first.class.is_infrastructure() {
        "infrastructure"
    } else if first.class.is_configuration() {
        "configuration"
    } else {
        "task"
    };
    let review = classify_generation_failure(
        &first.error_code,
        Some(proposed),
        retryable,
        infra_attempts,
        MAX_GENERATION_INFRA_ATTEMPTS,
        task_attempts,
        MAX_GENERATION_TASK_ATTEMPTS,
    );
    let bounded = sanitize_design_text(message, 1000);
    let final_state = if cancelled { "cancelled" } else { "failed" };
    let failure_class = if cancelled {
        "infrastructure"
    } else {
        review.class.as_str()
    };
    let failure_code = if cancelled {
        "cancelled"
    } else {
        review.error_code.as_str()
    };
    let failure_message = if message.trim().is_empty() {
        if cancelled {
            "Design generation was cancelled.".to_owned()
        } else {
            "Design generation failed.".to_owned()
        }
    } else {
        bounded
    };
    let retry_allowed = !cancelled && review.retry_allowed;
    if cancelled {
        release_design_generation_reservations_in_tx(tx, job.project_id, job.id, "cancelled", now)
            .await
            .map_err(QueueError::from)?;
    } else {
        release_design_generation_reservations_in_tx(tx, job.project_id, job.id, "released", now)
            .await
            .map_err(QueueError::from)?;
    }
    sqlx::query(
        "UPDATE design_generation_jobs SET state = $1, failure_class = $2, failure_code = $3, \
         failure_message = $4, retryable = $5, infrastructure_attempts = $6, task_attempts = $7, \
         finished_at = $8, updated_at = $8 WHERE id = $9",
    )
    .bind(final_state)
    .bind(failure_class)
    .bind(failure_code)
    .bind(&failure_message)
    .bind(retry_allowed)
    .bind(i32::try_from(infra_attempts).unwrap_or(i32::MAX))
    .bind(i32::try_from(task_attempts).unwrap_or(i32::MAX))
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await?;
    sqlx::query(
        "UPDATE design_rounds SET state = 'failed', updated_at = $1, \
         source_ref = COALESCE(source_ref, $4), source_commit = COALESCE(source_commit, $5) \
         WHERE id = $2 AND study_id = $3",
    )
    .bind(now)
    .bind(job.round_id)
    .bind(job.study_id)
    .bind(job.source_ref.as_deref())
    .bind(job.source_commit.as_deref())
    .execute(tx.as_mut())
    .await?;
    let new_revision: i64 = sqlx::query_scalar(
        "UPDATE design_studies SET state = 'generation_failed', status = 'failed', \
         generation_job_id = $1, generation_state = $2, generation_failure_class = $3, \
         generation_failure_code = $4, generation_failure_message = $5, \
         generation_retryable = $6, selected_variant_id = NULL, revision = revision + 1, \
         updated_at = $7 WHERE id = $8 RETURNING revision",
    )
    .bind(job.id)
    .bind(final_state)
    .bind(failure_class)
    .bind(failure_code)
    .bind(&failure_message)
    .bind(retry_allowed)
    .bind(now)
    .bind(job.study_id)
    .fetch_one(tx.as_mut())
    .await?;
    sqlx::query("UPDATE design_generation_jobs SET study_revision = $1 WHERE id = $2")
        .bind(new_revision)
        .bind(job.id)
        .execute(tx.as_mut())
        .await?;
    if cancelled {
        settle_auto_render_mirror_in_tx(
            tx,
            job.study_id,
            now,
            false,
            Some("cancelled"),
            Some("cancelled"),
            Some("Design generation was cancelled."),
            false,
        )
        .await?;
    } else {
        settle_auto_render_mirror_in_tx(
            tx,
            job.study_id,
            now,
            false,
            Some(failure_class),
            Some(failure_code),
            Some(&failure_message),
            retry_allowed,
        )
        .await?;
    }
    let actor = actor_worker.map_or(QueueActor::System, QueueActor::Worker);
    let event_type = if cancelled {
        "design.generation_cancelled"
    } else {
        "design.generation_failed"
    };
    let event_value = generation_event_value_with_failure(
        job,
        if cancelled {
            CoreJobState::Cancelled
        } else {
            CoreJobState::Failed
        },
        Some(failure_code),
        Some(failure_class),
        retry_allowed,
        Some(&failure_message),
    )?;
    let event = NewEvent::new(event_type, Some(job.project_id), actor, event_value, now)
        .with_links(job.task_id, None, actor_worker)
        .with_resource("design_generation_job", job.id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    record_queue_audit_in_tx(
        tx,
        actor,
        if cancelled {
            "design.generate.cancelled"
        } else {
            "design.generate.failed"
        },
        Some(job.project_id),
        "design_generation_job",
        job.id,
        json!({
            "job_id": job.id,
            "study_id": job.study_id,
            "round_id": job.round_id,
            "failure_code": failure_code,
            "failure_class": failure_class,
            "failure_message": failure_message,
            "retryable": retry_allowed,
            "infrastructure_attempts": infra_attempts,
            "task_attempts": task_attempts,
        }),
    )
    .await?;
    Ok(())
}

fn is_valid_isolated_branch_ref(value: &str) -> bool {
    if value.is_empty()
        || value.len() > 256
        || value == "@"
        || value.starts_with('-')
        || value.starts_with('/')
        || value.ends_with('/')
        || value.ends_with('.')
        || value.contains("..")
        || value.contains("@{")
        || value.contains("//")
        || value.contains('\0')
    {
        return false;
    }
    if value.chars().any(|character| {
        character.is_control()
            || matches!(
                character,
                ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\' | '\u{7f}'
            )
    }) {
        return false;
    }
    value.split('/').all(|component| {
        !component.is_empty()
            && !component.starts_with('.')
            && !component.ends_with('.')
            && !std::path::Path::new(component)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("lock"))
    })
}

/// Validates worker-reported isolated branch/commit provenance before storing any variants:
/// only the deterministic worker-owned branch for this generation job is accepted, and it may
/// never be the project default branch, a protected `main`/`master` ref, a malformed ref or a
/// commit that does not advance beyond the reported source commit.
fn validate_generation_isolated_provenance(
    job: &GenerationJobRecord,
    plan: &DesignGenerateCommandPayload,
    result: &DesignGenerateResult,
) -> Result<(), &'static str> {
    let isolated_ref = result.isolated_ref.as_str();
    if isolated_ref.trim() != isolated_ref || !is_valid_isolated_branch_ref(isolated_ref) {
        return Err("Generation result reported an invalid isolated branch ref.");
    }
    let short_ref = isolated_ref
        .strip_prefix("refs/heads/")
        .unwrap_or(isolated_ref);
    let default_branch = plan.default_branch.trim();
    if is_protected_branch(isolated_ref)
        || is_protected_branch(short_ref)
        || short_ref.eq_ignore_ascii_case(default_branch)
        || default_branch
            .strip_prefix("refs/heads/")
            .is_some_and(|short| short.eq_ignore_ascii_case(short_ref))
    {
        return Err("Generation result isolated ref points at a protected or default branch.");
    }
    let expected_ref = format!("atrium/task-design-{}", job.id);
    if short_ref != expected_ref {
        return Err("Generation result isolated ref is not owned by this generation job.");
    }
    let isolated_commit = result.isolated_commit.as_str();
    if isolated_commit.trim() != isolated_commit || !is_full_commit_oid(isolated_commit) {
        return Err("Generation result reported an invalid isolated commit.");
    }
    if result
        .source_commit
        .as_deref()
        .or(job.source_commit.as_deref())
        .is_some_and(|source| source.trim().eq_ignore_ascii_case(isolated_commit))
    {
        return Err("Generation result isolated commit does not advance beyond the source commit.");
    }
    Ok(())
}

fn generation_manifest_render_request(
    job: &GenerationJobRecord,
    plan: &DesignGenerateCommandPayload,
    manifest: &RenderManifest,
) -> RenderRequest {
    RenderRequest {
        protocol_version: atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION,
        request_id: atrium_contracts::ids::RenderRequestId::from_uuid(job.request_id),
        action: RenderAction::Render,
        adapter: RendererAdapter::StaticHtml,
        adapter_config: Metadata::new(),
        project: RenderProject {
            project_id: atrium_contracts::ids::ProjectId::from_uuid(job.project_id),
            source_dir: ".".to_owned(),
            source_commit: manifest.source_commit.clone(),
        },
        output_dir: "out".to_owned(),
        variants: plan.variants.clone(),
        limits: plan.limits.clone(),
    }
}

fn render_artifact_kind_label(
    kind: atrium_contracts::renderer::RenderArtifactKind,
) -> &'static str {
    use atrium_contracts::renderer::RenderArtifactKind as K;
    match kind {
        K::Screenshot => "screenshot",
        K::PreviewHtml => "preview_html",
        K::Pdf => "pdf",
        K::Css => "css",
        K::Asset => "asset",
        K::Log => "log",
        K::Metadata => "metadata",
    }
}

/// Parses actual design generation usage from the stored completion payload, preserving explicit
/// zero versus missing/unknown values and completeness flags when worker phase metadata is present.
fn design_generation_usage_from_stored_result(
    stored_result: &Value,
) -> (atrium_core::budget::ReportedUsage, bool, bool) {
    let detailed = stored_result
        .pointer("/result/generation_metadata/ai_usage/design_generation")
        .or_else(|| stored_result.pointer("/error/details/ai_usage/design_generation"));
    if let Some(raw) = detailed {
        return parse_reported_usage_with_flags(raw);
    }
    if let Some(raw) = stored_result.get("usage").filter(|value| value.is_object()) {
        return parse_reported_usage_with_flags(raw);
    }
    if let Some(raw) = stored_result
        .pointer("/result/generation_metadata")
        .filter(|value| value.is_object())
    {
        return parse_reported_usage_with_flags(raw);
    }
    (atrium_core::budget::ReportedUsage::UNKNOWN, false, false)
}

/// Records design generation usage once per worker command and consumes its reservation when
/// still active. Used for normal completion, late cancellation/lease-expired delivery, and any
/// terminal replay path that still carries actual usage.
#[allow(clippy::too_many_arguments)]
async fn settle_design_generation_completion_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    command_id: Uuid,
    worker_id: Uuid,
    attempt: Option<u32>,
    stored_result: &Value,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if stored_result["error"]["details"]["model_session_started"] == false
        && stored_result["result"].is_null()
        && crate::budgets::hook::no_session_evidence(stored_result)
    {
        // The failure path releases the reservation. A preflight rejection
        // must not consume it or add an unknown model call to the ledger.
        return Ok(());
    }
    let (usage, cost_complete, tokens_complete) =
        design_generation_usage_from_stored_result(stored_result);
    let reservation_key = design_generation_reservation_key(job.id, command_id);
    let actor = BudgetActor {
        audit_actor: crate::audit::AuditActor::worker(worker_id),
        queue_actor: QueueActor::Worker(worker_id),
        request_context: None,
    };
    record_design_generation_usage_in_tx(
        tx,
        job.project_id,
        job.id,
        job.task_id,
        command_id,
        attempt,
        usage,
        cost_complete,
        tokens_complete,
        Some(&reservation_key),
        now,
        Some(actor),
    )
    .await
    .map_err(QueueError::from)?;
    Ok(())
}

/// Completes a `design.generate` command idempotently and ingests generated variants/artifacts.
#[allow(clippy::too_many_lines, clippy::nonminimal_bool)]
pub(crate) async fn complete_design_generate_command(
    state: &AppState,
    request: &CompleteCommandRequest,
) -> Result<CompletionOutcome, QueueError> {
    if request.lease_token.trim().is_empty() {
        return Err(QueueError::LeaseLost);
    }
    if request.status == CommandCompletionStatus::Succeeded && request.result.is_none() {
        return Err(QueueError::Validation(
            "Succeeded results require a result payload.",
        ));
    }
    if request.status == CommandCompletionStatus::Failed && request.error.is_none() {
        return Err(QueueError::Validation(
            "Failed results require an error object.",
        ));
    }
    if request
        .result
        .as_ref()
        .is_some_and(|value| !value.is_object())
    {
        return Err(QueueError::Validation("Result must be a JSON object."));
    }
    if request
        .error
        .as_ref()
        .is_some_and(|value| !value.is_object())
    {
        return Err(QueueError::Validation("Error must be a JSON object."));
    }
    if request
        .usage
        .as_ref()
        .is_some_and(|value| !value.is_object())
    {
        return Err(QueueError::Validation("Usage must be a JSON object."));
    }
    if let Some(key) = request.idempotency_key.as_deref()
        && (key.trim().is_empty() || key.len() > 256)
    {
        return Err(QueueError::Validation(
            "Idempotency key must be 1..=256 characters.",
        ));
    }
    if let (Some(started), Some(finished)) = (request.started_at, request.finished_at)
        && finished < started
    {
        return Err(QueueError::Validation(
            "finished_at must not be before started_at.",
        ));
    }
    let raw_result = json!({
        "lease_id": request.lease_id,
        "worker_id": request.worker_id,
        "idempotency_key": request.idempotency_key,
        "status": request.status.as_str(),
        "started_at_ms": request.started_at.map(unix_millis),
        "finished_at_ms": request.finished_at.map(unix_millis),
        "result": request.result,
        "error": request.error,
        "usage": request.usage,
        "artifacts": request.artifacts,
    });
    let stored_result = normalize_json_value(&raw_result, MAX_RESULT_BYTES)?;
    let now = request.now;
    let mut tx = state.pool().begin().await?;
    let Some((row, kind, payload_text)) = lock_command_row(&mut tx, request.command_id).await?
    else {
        return Err(QueueError::LeaseLost);
    };
    if kind != "design.generate" {
        return Err(QueueError::Conflict(
            "Command is not a design.generate command.",
        ));
    }
    let row_status = parse_command_status(&row.status)?;
    if row_status.is_terminal() {
        let hash = row
            .lease_token_hash
            .as_deref()
            .ok_or(QueueError::LeaseLost)?;
        if row.worker_id != Some(request.worker_id)
            || row.lease_id != Some(request.lease_id)
            || !verify_hashed_secret(&request.lease_token, hash)
        {
            return Err(QueueError::LeaseLost);
        }
        // The server alone can set this flag on the envelope. A worker's own
        // "lease_expired" error is an ordinary terminal result with exact replay.
        let recovered = row_status == CommandStatus::Failed
            && row
                .result
                .as_ref()
                .and_then(|v| v.get("server_recovered"))
                .and_then(Value::as_bool)
                == Some(true);
        let cancelled = row_status == CommandStatus::Cancelled && row.result.is_none();
        if !cancelled && !recovered {
            let Some(recorded_result) = row.result.clone() else {
                return Err(QueueError::LeaseLost);
            };
            if recorded_result != stored_result {
                return Err(QueueError::Conflict(
                    "Command result conflicts with the stored terminal result.",
                ));
            }
            let status = recorded_result
                .get("status")
                .and_then(Value::as_str)
                .and_then(CommandCompletionStatus::parse)
                .ok_or(QueueError::CorruptRow("command result status"))?;
            return Ok(CompletionOutcome {
                command_id: request.command_id,
                status,
                recorded_at: row.finished_at.unwrap_or(now),
                run_id: None,
                replayed: true,
                stored_result: recorded_result,
            });
        }
        // The closed lease authorizes late accounting only, never variant ingestion.
        if let Some(job) = load_job_by_command(&mut tx, request.command_id).await? {
            let attempt = (row.attempt > 0).then_some(row.attempt);
            settle_design_generation_completion_usage_in_tx(
                &mut tx,
                &job,
                request.command_id,
                request.worker_id,
                attempt,
                &stored_result,
                now,
            )
            .await?;
        }
        tx.commit().await?;
        return Err(QueueError::LeaseLost);
    }
    if !lease_is_valid(
        &row,
        request.worker_id,
        request.lease_id,
        &request.lease_token,
        now,
    ) {
        let identity_matches =
            row.worker_id == Some(request.worker_id) && row.lease_id == Some(request.lease_id);
        let token_matches = row
            .lease_token_hash
            .as_deref()
            .is_some_and(|hash| verify_hashed_secret(&request.lease_token, hash));
        let expired = row
            .lease_expires_at
            .is_some_and(|expires_at| expires_at <= now);
        if identity_matches && token_matches && expired {
            if let Some(job) = load_job_by_command(&mut tx, request.command_id).await? {
                let attempt = (row.attempt > 0).then_some(row.attempt);
                settle_design_generation_completion_usage_in_tx(
                    &mut tx,
                    &job,
                    request.command_id,
                    request.worker_id,
                    attempt,
                    &stored_result,
                    now,
                )
                .await?;
            }
            tx.commit().await?;
        }
        return Err(QueueError::LeaseLost);
    }
    let Some(job) = load_job_by_command(&mut tx, request.command_id).await? else {
        return Err(QueueError::Conflict(
            "Generation job is missing for this command.",
        ));
    };
    let Some(study) = super::worker::lock_study(&mut tx, job.study_id).await? else {
        return Err(QueueError::Conflict("Generation study is missing."));
    };
    let command_attempt = (row.attempt > 0).then_some(row.attempt);
    settle_design_generation_completion_usage_in_tx(
        &mut tx,
        &job,
        request.command_id,
        request.worker_id,
        command_attempt,
        &stored_result,
        now,
    )
    .await?;
    // A valid lease can finish after the study revision has moved on. Record
    // incurred usage and the exact reply, without touching the newer study.
    if job.command_id != Some(row.id) || !generation_revision_matches(&job, &study) {
        let outcome = finish_generation_completion(
            &mut tx,
            request,
            stored_result,
            CommandStatus::Cancelled,
            now,
        )
        .await?;
        if job.command_id == Some(row.id) {
            invalidate_generation_job_in_tx(
                &mut tx,
                &job,
                "cancelled",
                "Design generation was superseded by a changed study revision.",
                QueueActor::System,
                Some(request.worker_id),
                now,
            )
            .await?;
        }
        tx.commit().await?;
        return Ok(outcome);
    }
    // Validate before applying either success or failure. A damaged plan
    // must not acquire a retry or consume a task attempt from the worker error.
    let plan = match plan::command(&job, &payload_text) {
        Ok(plan) if generation_job_matches_study(&job, &study) => plan,
        problem => {
            problem
                .err()
                .unwrap_or(plan::Problem::Invalid)
                .reject(&mut tx, &job, now)
                .await?;
            let outcome = finish_generation_completion(
                &mut tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await?;
            tx.commit().await?;
            return Ok(outcome);
        }
    };
    if !source_is_current(&mut tx, &study, &job, now).await? {
        plan::Problem::CaptureUnavailable
            .reject(&mut tx, &job, now)
            .await?;
        let outcome = finish_generation_completion(
            &mut tx,
            request,
            stored_result,
            CommandStatus::Failed,
            now,
        )
        .await?;
        tx.commit().await?;
        return Ok(outcome);
    }
    if matches!(
        request.status,
        CommandCompletionStatus::Failed | CommandCompletionStatus::Cancelled
    ) {
        let cancelled = matches!(request.status, CommandCompletionStatus::Cancelled);
        let (code, proposed, retryable, message) = match &request.error {
            Some(error_value) => {
                match serde_json::from_value::<CommandError>(error_value.clone()) {
                    Ok(error) => (
                        error.code,
                        Some(match error.classification {
                            atrium_contracts::domain::ProtocolFailureClass::Infrastructure => {
                                "infrastructure"
                            }
                            atrium_contracts::domain::ProtocolFailureClass::Task => "task",
                        }),
                        error.retryable,
                        error.message,
                    ),
                    Err(_) => (
                        "protocol_error".to_owned(),
                        Some("infrastructure"),
                        true,
                        "Malformed generation error.".to_owned(),
                    ),
                }
            }
            None => (
                "cancelled".to_owned(),
                Some("infrastructure"),
                false,
                "Generation was cancelled.".to_owned(),
            ),
        };
        fail_generation_job_in_tx(
            &mut tx,
            &job,
            &code,
            proposed,
            retryable,
            &message,
            cancelled,
            Some(request.worker_id),
            now,
        )
        .await?;
    } else {
        let result_value = request.result.clone().ok_or(QueueError::Validation(
            "Succeeded results require a result payload.",
        ))?;
        let generate_result: DesignGenerateResult = serde_json::from_value(result_value)
            .map_err(|_| QueueError::Validation("Malformed design.generate result payload."))?;
        // Worker-supplied success metadata/strings are untrusted: redact recursively before
        // validation, storage, events or audit metadata.
        let redacted_result_value = RedactionConfig::default().redact_json_value(
            &serde_json::to_value(&generate_result)
                .map_err(|_| QueueError::Internal("generation result encoding"))?,
        );
        let generate_result: DesignGenerateResult =
            serde_json::from_value(redacted_result_value)
                .map_err(|_| QueueError::Validation("Malformed design.generate result payload."))?;
        let plan = &plan;
        let render_request =
            generation_manifest_render_request(&job, plan, &generate_result.manifest);
        if generate_result
            .manifest
            .validate_against(&render_request)
            .is_err()
        {
            fail_generation_job_in_tx(
                &mut tx,
                &job,
                "manifest_invalid",
                Some("infrastructure"),
                true,
                "Generation manifest failed validation.",
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            let outcome = finish_generation_completion(
                &mut tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await?;
            tx.commit().await?;
            return Ok(outcome);
        }
        if let Err(message) = validate_generation_isolated_provenance(&job, plan, &generate_result)
        {
            fail_generation_job_in_tx(
                &mut tx,
                &job,
                "manifest_invalid",
                Some("infrastructure"),
                true,
                message,
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            let outcome = finish_generation_completion(
                &mut tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await?;
            tx.commit().await?;
            return Ok(outcome);
        }
        let manifest = &generate_result.manifest;
        let manifest_value = serde_json::to_value(manifest)
            .map_err(|_| QueueError::Internal("manifest encoding"))?;
        let manifest_bytes = serde_json::to_vec(&manifest_value)
            .map_err(|_| QueueError::Internal("manifest encoding"))?;
        if manifest_bytes.len() > 131_072 {
            return Err(QueueError::Validation(
                "Generation manifest exceeds metadata size cap.",
            ));
        }
        for artifact in &generate_result.artifacts {
            if artifact.validate().is_err() {
                return Err(QueueError::Validation(
                    "Generation result contains an invalid artifact reference.",
                ));
            }
            let prefixed_path = format!(
                "{}/{}",
                plan.output_prefix.trim_end_matches('/'),
                artifact.path
            );
            let Some(manifest_artifact) = manifest.artifacts.iter().find(|candidate| {
                candidate.path == artifact.path || candidate.path == prefixed_path
            }) else {
                fail_generation_job_in_tx(
                    &mut tx,
                    &job,
                    "manifest_invalid",
                    Some("infrastructure"),
                    true,
                    "Generation result declared an artifact not present in the manifest.",
                    false,
                    Some(request.worker_id),
                    now,
                )
                .await?;
                let outcome = finish_generation_completion(
                    &mut tx,
                    request,
                    stored_result,
                    CommandStatus::Failed,
                    now,
                )
                .await?;
                tx.commit().await?;
                return Ok(outcome);
            };
            if manifest_artifact.sha256 != artifact.sha256
                || manifest_artifact.size_bytes != artifact.size_bytes
                || !manifest_artifact.mime.eq_ignore_ascii_case(&artifact.mime)
            {
                fail_generation_job_in_tx(
                    &mut tx,
                    &job,
                    "hash_mismatch",
                    Some("infrastructure"),
                    true,
                    "Generation artifact hash/size does not match the manifest.",
                    false,
                    Some(request.worker_id),
                    now,
                )
                .await?;
                let outcome = finish_generation_completion(
                    &mut tx,
                    request,
                    stored_result,
                    CommandStatus::Failed,
                    now,
                )
                .await?;
                tx.commit().await?;
                return Ok(outcome);
            }
        }
        let mut resolved: BTreeMap<String, ArtifactRecord> = BTreeMap::new();
        let mut missing_artifact = false;
        for artifact in &manifest.artifacts {
            let mime = artifact.mime.to_ascii_lowercase();
            let found = find_project_artifact_for_manifest(
                &mut tx,
                job.project_id,
                artifact.sha256.as_str(),
                artifact.size_bytes,
                &mime,
            )
            .await
            .map_err(|_| QueueError::Internal("artifact lookup failed"))?;
            if let Some(record) = found {
                resolved.insert(artifact.path.clone(), record);
            } else {
                missing_artifact = true;
            }
        }
        if missing_artifact {
            fail_generation_job_in_tx(
                &mut tx,
                &job,
                "artifact_io_failed",
                Some("infrastructure"),
                true,
                "Generation artifacts are missing from the project artifact store.",
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            let outcome = finish_generation_completion(
                &mut tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await?;
            tx.commit().await?;
            return Ok(outcome);
        }
        let adapter_version = manifest.adapter.version.clone();
        let mut all_artifact_refs: Vec<Value> = Vec::new();
        let mut variants_created: Vec<(Uuid, String)> = Vec::new();
        for (position, manifest_variant) in manifest.variants.iter().enumerate() {
            let requested = plan
                .variants
                .iter()
                .find(|variant| variant.id == manifest_variant.id);
            let preview = resolved
                .get(&manifest_variant.preview_path)
                .ok_or(QueueError::Internal("preview resolution"))?;
            let screenshot_path = manifest_variant.screenshot_path.as_deref();
            let screenshot = match screenshot_path {
                Some(path) => Some(
                    resolved
                        .get(path)
                        .ok_or(QueueError::Internal("screenshot resolution"))?,
                ),
                None => None,
            };
            let variant_artifacts: Vec<Value> = manifest_variant
                .artifact_paths
                .iter()
                .filter_map(|path| {
                    let artifact_entry = manifest
                        .artifacts
                        .iter()
                        .find(|candidate| &candidate.path == path)?;
                    let record = resolved.get(path)?;
                    let role = if path == &manifest_variant.preview_path {
                        "preview"
                    } else if screenshot_path == Some(path.as_str()) {
                        "screenshot"
                    } else {
                        "asset"
                    };
                    Some(json!({
                        "role": role,
                        "path": path,
                        "artifact_id": atrium_contracts::ids::ArtifactId::from_uuid(record.id).to_string(),
                        "sha256": record.sha256,
                        "mime": record.mime,
                        "size_bytes": record.size_bytes,
                        "kind": record.kind,
                        "manifest_kind": render_artifact_kind_label(artifact_entry.kind),
                    }))
                })
                .collect();
            for value in &variant_artifacts {
                if let Some(object) = value.as_object() {
                    let mut summary = object.clone();
                    summary.insert(
                        "variant_id".to_owned(),
                        Value::String(manifest_variant.id.clone()),
                    );
                    all_artifact_refs.push(Value::Object(summary));
                }
            }
            let viewport_value = serde_json::to_value(&manifest_variant.viewport)
                .map_err(|_| QueueError::Internal("viewport encoding"))?;
            let mut metadata = Map::new();
            metadata.insert("artifacts".to_owned(), Value::Array(variant_artifacts));
            metadata.insert(
                "adapter_versions".to_owned(),
                serde_json::to_value(&generate_result.adapter_versions)
                    .map_err(|_| QueueError::Internal("adapter versions encoding"))?,
            );
            metadata.insert(
                "warnings".to_owned(),
                serde_json::to_value(&manifest_variant.warnings)
                    .map_err(|_| QueueError::Internal("warnings encoding"))?,
            );
            metadata.insert(
                "manifest_metadata".to_owned(),
                Value::Object(manifest.metadata.clone()),
            );
            metadata.insert("generation_job_id".to_owned(), json!(job.id));
            metadata.insert("source_ref".to_owned(), json!(plan.source_ref));
            metadata.insert(
                "source_commit".to_owned(),
                json!(
                    generate_result
                        .source_commit
                        .clone()
                        .or(job.source_commit.clone())
                ),
            );
            metadata.insert(
                "isolated_ref".to_owned(),
                json!(generate_result.isolated_ref),
            );
            metadata.insert(
                "isolated_commit".to_owned(),
                json!(generate_result.isolated_commit),
            );
            metadata.insert(
                "generation_metadata".to_owned(),
                Value::Object(generate_result.generation_metadata.clone()),
            );
            let variant_id = Uuid::now_v7();
            let insert_variant = "INSERT INTO design_variants \
                 (id, study_id, round_id, render_job_id, variant_key, name, viewport, route, theme, \
                  position, status, state, manifest, renderer_adapter, renderer_version, \
                  manifest_artifact_id, preview_artifact_id, screenshot_artifact_id, warnings, \
                  metadata, created_at, updated_at) \
                 VALUES ($1, $2, $3, NULL, $4, $5, $6, $7, $8, $9, 'ready', 'ready', $10, \
                         'static-html', $11, NULL, $12, $13, $14, $15, $16, $16)";
            sqlx::query(sqlx::AssertSqlSafe(insert_variant))
                .bind(variant_id)
                .bind(job.study_id)
                .bind(job.round_id)
                .bind(&manifest_variant.id)
                .bind(&manifest_variant.name)
                .bind(Json(viewport_value))
                .bind(
                    requested
                        .and_then(|variant| variant.route.clone())
                        .or_else(|| manifest_variant.route.clone()),
                )
                .bind(requested.and_then(|variant| variant.theme.clone()))
                .bind(i32::try_from(position).unwrap_or(i32::MAX))
                .bind(Json(manifest_value.clone()))
                .bind(&adapter_version)
                .bind(preview.id)
                .bind(screenshot.map(|record| record.id))
                .bind(Json(
                    serde_json::to_value(&manifest_variant.warnings)
                        .map_err(|_| QueueError::Internal("warnings encoding"))?,
                ))
                .bind(Json(Value::Object(metadata)))
                .bind(now)
                .execute(tx.as_mut())
                .await?;
            variants_created.push((variant_id, manifest_variant.name.clone()));
        }
        let mut warnings = manifest.warnings.clone();
        warnings.extend(generate_result.warnings.clone());
        let adapter_versions: Vec<Value> = serde_json::to_value(&generate_result.adapter_versions)
            .map_err(|_| QueueError::Internal("adapter versions encoding"))?
            .as_array()
            .cloned()
            .unwrap_or_default();
        let mut job_metadata = job.metadata.clone();
        for (key, value) in &generate_result.generation_metadata {
            job_metadata.insert(key.clone(), value.clone());
        }
        job_metadata.insert("source_ref".to_owned(), json!(plan.source_ref));
        job_metadata.insert(
            "source_commit".to_owned(),
            json!(
                generate_result
                    .source_commit
                    .clone()
                    .or(job.source_commit.clone())
            ),
        );
        job_metadata.insert(
            "isolated_ref".to_owned(),
            json!(generate_result.isolated_ref),
        );
        job_metadata.insert(
            "isolated_commit".to_owned(),
            json!(generate_result.isolated_commit),
        );
        sqlx::query(
            "UPDATE design_generation_jobs SET state = 'succeeded', result_manifest = $1, \
             warnings = $2, adapter_versions = $3, artifact_refs = $4, source_commit = $5, \
             isolated_ref = $6, isolated_commit = $7, metadata = $8, failure_class = NULL, \
             failure_code = NULL, failure_message = NULL, retryable = false, \
             finished_at = $9, updated_at = $9 WHERE id = $10",
        )
        .bind(Json(manifest_value.clone()))
        .bind(Json(
            serde_json::to_value(&warnings)
                .map_err(|_| QueueError::Internal("warnings encoding"))?,
        ))
        .bind(Json(Value::Array(adapter_versions)))
        .bind(Json(Value::Array(all_artifact_refs.clone())))
        .bind(
            generate_result
                .source_commit
                .clone()
                .or(job.source_commit.clone()),
        )
        .bind(&generate_result.isolated_ref)
        .bind(&generate_result.isolated_commit)
        .bind(Json(Value::Object(job_metadata)))
        .bind(now)
        .bind(job.id)
        .execute(tx.as_mut())
        .await?;
        sqlx::query(
            "UPDATE design_rounds SET state = 'ready', updated_at = $1 WHERE id = $2 AND study_id = $3",
        )
        .bind(now)
        .bind(job.round_id)
        .bind(job.study_id)
        .execute(tx.as_mut())
        .await?;
        let new_revision: i64 = sqlx::query_scalar(
            "UPDATE design_studies SET state = 'variants_ready', status = 'awaiting_decision', \
             selected_variant_id = NULL, generation_job_id = $1, generation_state = 'succeeded', \
             generation_failure_class = NULL, generation_failure_code = NULL, \
             generation_failure_message = NULL, generation_retryable = false, \
             revision = revision + 1, updated_at = $2 WHERE id = $3 RETURNING revision",
        )
        .bind(job.id)
        .bind(now)
        .bind(job.study_id)
        .fetch_one(tx.as_mut())
        .await?;
        sqlx::query("UPDATE design_generation_jobs SET study_revision = $1 WHERE id = $2")
            .bind(new_revision)
            .bind(job.id)
            .execute(tx.as_mut())
            .await?;
        settle_auto_render_mirror_in_tx(&mut tx, job.study_id, now, true, None, None, None, false)
            .await?;
        let _ = &study;
        for (variant_id, name) in &variants_created {
            let payload =
                serde_json::to_value(atrium_contracts::events::DesignVariantReadyPayload {
                    study_id: DesignStudyId::from_uuid(job.study_id),
                    variant_id: DesignVariantId::from_uuid(*variant_id),
                    name: name.clone(),
                })
                .map_err(|_| QueueError::Internal("variant event encoding"))?;
            let event = NewEvent::new(
                "design.variant_ready",
                Some(job.project_id),
                QueueActor::Worker(request.worker_id),
                payload,
                now,
            )
            .with_links(job.task_id, None, Some(request.worker_id))
            .with_resource("design_variant", variant_id.to_string(), Some(1));
            append_event_in_tx(&mut tx, &event).await?;
        }
        let completed_job = GenerationJobRecord {
            state: CoreJobState::Succeeded,
            command_id: Some(request.command_id),
            ..job.clone()
        };
        let completed_payload = generation_event_value(&completed_job, CoreJobState::Succeeded)
            .map_err(|_| QueueError::Internal("generation event encoding"))?;
        let completed_event = NewEvent::new(
            "design.generation_completed",
            Some(job.project_id),
            QueueActor::Worker(request.worker_id),
            completed_payload,
            now,
        )
        .with_links(job.task_id, None, Some(request.worker_id))
        .with_resource("design_generation_job", job.id.to_string(), None);
        append_event_in_tx(&mut tx, &completed_event).await?;
        let round_event = NewEvent::new(
            "design.round_ready",
            Some(job.project_id),
            QueueActor::Worker(request.worker_id),
            json!({
                "job_id": job.id,
                "generation_job_id": job.id,
                "study_id": job.study_id,
                "round_id": job.round_id,
                "state": "succeeded",
                "variant_count": variants_created.len(),
                "adapter": "static-html",
                "adapter_version": adapter_version,
                "isolated_ref": generate_result.isolated_ref,
                "isolated_commit": generate_result.isolated_commit,
            }),
            now,
        )
        .with_links(job.task_id, None, Some(request.worker_id))
        .with_resource("design_generation_job", job.id.to_string(), None);
        append_event_in_tx(&mut tx, &round_event).await?;
        record_queue_audit_in_tx(
            &mut tx,
            QueueActor::Worker(request.worker_id),
            "design.generate.completed",
            Some(job.project_id),
            "design_generation_job",
            job.id,
            json!({
                "job_id": job.id,
                "study_id": job.study_id,
                "round_id": job.round_id,
                "variant_count": variants_created.len(),
                "artifact_count": resolved.len(),
                "adapter_version": adapter_version,
                "isolated_ref": generate_result.isolated_ref,
                "isolated_commit": generate_result.isolated_commit,
                "warnings_count": warnings.len(),
            }),
        )
        .await?;
        let _ = &request.artifacts;
        let outcome = finish_generation_completion(
            &mut tx,
            request,
            stored_result,
            CommandStatus::Completed,
            now,
        )
        .await?;
        tx.commit().await?;
        return Ok(outcome);
    }
    let outcome = finish_generation_completion(
        &mut tx,
        request,
        stored_result,
        command_target_status(request.status),
        now,
    )
    .await?;
    tx.commit().await?;
    Ok(outcome)
}

pub(crate) async fn finish_generation_completion(
    tx: &mut Transaction<'_, Postgres>,
    request: &CompleteCommandRequest,
    stored_result: Value,
    target_status: CommandStatus,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let updated = sqlx::query(
        "UPDATE worker_commands SET status = $1, result = $2, finished_at = $3, updated_at = $3 \
         WHERE id = $4 AND status IN ('claimed', 'running') AND lease_id = $5 AND worker_id = $6",
    )
    .bind(target_status.as_str())
    .bind(Json(stored_result.clone()))
    .bind(now)
    .bind(request.command_id)
    .bind(request.lease_id)
    .bind(request.worker_id)
    .execute(tx.as_mut())
    .await?;
    if updated.rows_affected() != 1 {
        return Err(QueueError::LeaseLost);
    }
    Ok(CompletionOutcome {
        command_id: request.command_id,
        status: request.status,
        recorded_at: now,
        run_id: None,
        replayed: false,
        stored_result,
    })
}

#[allow(clippy::too_many_arguments)]
async fn audit_generation(
    tx: &mut Transaction<'_, Postgres>,
    context: &RequestContext,
    actor: &Actor<'_>,
    action: &str,
    project_id: Uuid,
    job_id: Uuid,
    metadata: Value,
) -> ApiResult<()> {
    let record = AuditRecord::custom(actor.audit_actor(), action)
        .with_project_id(project_id)
        .with_target_ref("design_generation_job", job_id)
        .with_metadata(metadata);
    record_audit_in_tx(tx, context, record).await
}

/// Lists generation jobs for a study (cursor paginated, newest first).
#[allow(clippy::too_many_lines)]
pub(crate) async fn list_generation_jobs(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    limit: u32,
    cursor: Option<String>,
) -> ApiResult<DesignGenerationJobPage> {
    if limit == 0 || limit > 200 {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::query(
                "/limit",
                "out_of_range",
                "Must be between 1 and 200.",
            ),
        ]));
    }
    crate::design::service::load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let scope = format!("design_generation_jobs:v1:project={project_id}:study={study_id}");
    let position = cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = sqlx::QueryBuilder::<Postgres>::new("SELECT ");
    builder.push(GENERATION_JOB_SELECT);
    builder
        .push(" FROM design_generation_jobs WHERE project_id = ")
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
    let records: Vec<GenerationJobRecord> = rows
        .iter()
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(map_generation_job_row)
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
        // The study carries the diagnostic. Do not invent variants or limits
        // to project an unreadable job, or hide usable plans on this page.
        if record.payload.is_some() {
            items.push(generation_job_view(record)?);
        }
    }
    super::availability::annotate(state, project_id, &mut items).await?;
    Ok(CursorPage::new(items, next_cursor))
}

/// Loads one generation job.
pub(crate) async fn get_generation_job(
    state: &AppState,
    project_id: Uuid,
    study_id: Uuid,
    job_id: Uuid,
) -> ApiResult<DesignGenerationJobView> {
    crate::design::service::load_study(state.pool(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let job = load_generation_job_in_tx(&mut tx, project_id, study_id, job_id, false)
        .await?
        .ok_or_else(ApiError::not_found)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut view = generation_job_view(&job)?;
    super::availability::annotate(state, project_id, std::slice::from_mut(&mut view)).await?;
    Ok(view)
}

async fn load_study_view(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    study_id: Uuid,
) -> ApiResult<DesignStudyDetailView> {
    let study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    crate::design::model::study_view(&study)
}

/// Requests explicit deterministic AI generation for a study (idempotent per explicit
/// `Idempotency-Key` ledger entry and while one job is active for the current study revision).
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(crate) async fn request_generation(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    study_id: Uuid,
    request: &RequestDesignGenerationRequest,
    idempotency_key: Option<&str>,
    if_match: Option<u64>,
) -> ApiResult<DesignGenerationResponse> {
    request.validate().map_err(body_validation_failed)?;
    if let Some(key) = idempotency_key
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::header(
                "/Idempotency-Key",
                "invalid_format",
                "Idempotency-Key must be 1..=300 characters.",
            ),
        ]));
    }
    let explicit_key = idempotency_key.map(str::trim);
    let request_fingerprint = generation_request_fingerprint(
        project_id,
        study_id,
        request,
        Some((actor.account_id, if_match)),
    )?;
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let study =
        lock_study_for_mutation(&mut tx, actor, project_id, study_id, StudyMutation::Edit).await?;
    if study.source_capture_id.is_some() || study.task_id.is_some() {
        authorize_source(&mut tx, actor, project_id, study.task_id).await?;
    }
    if let Some(key) = explicit_key
        && let Some((existing_job_id, existing_study_id, stored_hash, revision)) =
            load_generation_idempotency_key_in_tx(&mut tx, project_id, key).await?
    {
        let matches = if revision.is_some() {
            stored_hash == request_fingerprint
        } else {
            request.expected_revision.is_none()
                && if_match.is_none()
                && stored_hash
                    == generation_request_fingerprint(project_id, study_id, request, None)?
        };
        if existing_study_id != study_id || !matches {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Idempotency key was reused with a different generation request.",
            ));
        }
        let job = load_generation_job_in_tx(&mut tx, project_id, study_id, existing_job_id, false)
            .await?
            .ok_or_else(ApiError::internal_error)?;
        // Earlier receipts did not save an account binding. Never return
        // another submitter's job for a guessed historical key.
        if revision.is_none() && job.created_by != actor.account_id {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Generation request belongs to a different submitter.",
            ));
        }
        super::retry::authorize_replay(
            &mut tx,
            actor,
            &study,
            super::retry::Job::Generation(&job),
            revision.and_then(|n| u64::try_from(n).ok()),
        )
        .await?;
        check_capture_available(&mut tx, &study, now).await?;
        let view = generation_job_view(&job)?;
        let study_view = load_study_view(&mut tx, project_id, study_id).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        return Ok(DesignGenerationResponse {
            job: view,
            study: study_view,
            replayed: true,
        });
    }
    check_expected_revision(request.expected_revision, if_match, study.revision)?;
    // A rebuild uses a manual render slot while the study stays `variants_ready`.
    // The study lock serializes this check with rebuild admission.
    if super::service::manual_render_active(&mut tx, study_id).await? {
        return Err(conflict_error(
            "A render or preview rebuild is still active.",
        ));
    }
    if let Some(existing) = active_generation_job_in_tx(&mut tx, study_id).await? {
        if generation_job_matches_study(&existing, &study) {
            // A new key joins someone else's submission or an earlier action
            // by this account. Neither proves possession of the original receipt.
            super::retry::authorize_replay(
                &mut tx,
                actor,
                &study,
                super::retry::Job::Generation(&existing),
                None,
            )
            .await?;
            check_capture_available(&mut tx, &study, now).await?;
            if let Some(key) = explicit_key {
                record_generation_idempotency_key_in_tx(
                    &mut tx,
                    project_id,
                    key,
                    study_id,
                    existing.id,
                    &request_fingerprint,
                    i64::try_from(study.revision).map_err(|_| ApiError::internal_error())?,
                    now,
                )
                .await?;
            }
            let view = generation_job_view(&existing)?;
            let study_view = load_study_view(&mut tx, project_id, study_id).await?;
            tx.commit().await.map_err(|error| database_error(&error))?;
            return Ok(DesignGenerationResponse {
                job: view,
                study: study_view,
                replayed: true,
            });
        }
        invalidate_generation_job_in_tx(
            &mut tx,
            &existing,
            "cancelled",
            "Design generation was superseded by a changed study revision.",
            actor.queue_actor(),
            None,
            now,
        )
        .await
        .map_err(map_queue_error)?;
    }
    if matches!(
        study.state,
        DesignStudyState::Approved
            | DesignStudyState::Rejected
            | DesignStudyState::Archived
            | DesignStudyState::Rendering
    ) {
        return Err(conflict_error("Study state does not allow generation."));
    }
    // Invalidate stale failed/retryable jobs before superseding them with a fresh job.
    let _ = cancel_active_generation_in_tx(&mut tx, study_id, actor.queue_actor(), now).await?;
    let active_round_id = match study.active_round_id {
        Some(id) => id,
        // A legacy draft or interrupted recovery may lack its first round.
        // Create it only in this explicit, revision-checked user request.
        None if study.state == DesignStudyState::Draft
            || (study.state == DesignStudyState::GenerationFailed
                && study.generation_job_id.is_none()
                && study.generation_failure_code.as_deref() == Some("generation_plan_invalid")) =>
        {
            let id = Uuid::now_v7();
            let brief = study.brief.as_deref().unwrap_or_default().trim();
            sqlx::query(
                "INSERT INTO design_rounds \
                 (id, study_id, round_number, brief_snapshot, state, created_by, created_at, updated_at) \
                 VALUES ($1, $2, 1, $3, 'brief_ready', $4, $5, $5)",
            )
            .bind(id)
            .bind(study_id)
            .bind(sanitize_design_text(brief, 16_000))
            .bind(actor.account_id)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            id
        }
        None => return Err(conflict_error("Study has no active round.")),
    };
    let round_id = if study.state == DesignStudyState::VariantsReady {
        let previous_round_number: i32 = sqlx::query_scalar(
            "SELECT round_number FROM design_rounds WHERE id = $1 AND study_id = $2",
        )
        .bind(active_round_id)
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| conflict_error("Study active round is missing."))?;
        let next_round_number = previous_round_number
            .checked_add(1)
            .ok_or_else(ApiError::internal_error)?;
        let new_round_id = Uuid::now_v7();
        sqlx::query(
            "UPDATE design_rounds SET state = 'superseded', updated_at = $1 \
             WHERE study_id = $2 AND state <> 'superseded'",
        )
        .bind(now)
        .bind(study_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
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
        sqlx::query(
            "INSERT INTO design_rounds \
             (id, study_id, round_number, previous_round_id, brief_snapshot, adapter, \
              adapter_config, state, created_by, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, 'static-html', '{}'::jsonb, 'brief_ready', $6, $7, $7)",
        )
        .bind(new_round_id)
        .bind(study_id)
        .bind(next_round_number)
        .bind(active_round_id)
        .bind(study.brief.clone().unwrap_or_default())
        .bind(actor.account_id)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        new_round_id
    } else {
        active_round_id
    };
    let Some(job) = create_generation_job_in_tx(
        &mut tx,
        project_id,
        study_id,
        round_id,
        study.task_id,
        actor.account_id,
        actor.queue_actor(),
        now,
        request.variant_count,
        state.config().agent_timeout_ms(),
    )
    .await?
    else {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::body(
                "/brief",
                "required",
                "A non-empty brief is required for generation.",
            ),
        ]));
    };
    let new_revision: i64 = sqlx::query_scalar(
        "UPDATE design_studies SET state = 'generating', status = 'brief_ready', \
         selected_variant_id = NULL, \
         brief_approved_by = COALESCE(brief_approved_by, $1), \
         brief_approved_at = COALESCE(brief_approved_at, $2), \
         generation_job_id = $3, generation_state = 'queued', \
         generation_failure_class = NULL, generation_failure_code = NULL, \
         generation_failure_message = NULL, generation_retryable = false, \
         revision = revision + 1, updated_at = $2 WHERE id = $4 AND project_id = $5 \
         RETURNING revision",
    )
    .bind(actor.account_id)
    .bind(now)
    .bind(job.id)
    .bind(study_id)
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE design_generation_jobs SET study_revision = $1, updated_at = $2 WHERE id = $3",
    )
    .bind(new_revision)
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated_job = load_generation_job_in_tx(&mut tx, project_id, study_id, job.id, false)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    if let Some(key) = explicit_key {
        record_generation_idempotency_key_in_tx(
            &mut tx,
            project_id,
            key,
            study_id,
            updated_job.id,
            &request_fingerprint,
            new_revision,
            now,
        )
        .await?;
    }
    let view = generation_job_view(&updated_job)?;
    let study_view = load_study_view(&mut tx, project_id, study_id).await?;
    audit_generation(
        &mut tx,
        context,
        actor,
        "design.generate.requested",
        project_id,
        job.id,
        json!({
            "job_id": job.id,
            "study_id": study_id,
            "round_id": job.round_id,
            "variant_count": job.variant_count,
            "state": "queued",
        }),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(DesignGenerationResponse {
        job: view,
        study: study_view,
        replayed: false,
    })
}

/// Retries a retryable failed generation job by queueing it for supervisor dispatch.
#[allow(clippy::too_many_lines)]
pub(super) async fn retry_generation(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    study_id: Uuid,
    job_id: Uuid,
    request: &super::retry::RetryRequest,
) -> ApiResult<DesignGenerationResponse> {
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let study =
        lock_study_for_mutation(&mut tx, actor, project_id, study_id, StudyMutation::Edit).await?;
    if study.source_capture_id.is_some() || study.task_id.is_some() {
        authorize_source(&mut tx, actor, project_id, study.task_id).await?;
    }
    let job = load_generation_job_in_tx(&mut tx, project_id, study_id, job_id, true)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let super::retry::Action::Submit(receipt) = request
        .begin(
            &mut tx,
            actor,
            &study,
            super::retry::Job::Generation(&job),
            now,
        )
        .await?
    else {
        check_capture_available(&mut tx, &study, now).await?;
        return Ok(DesignGenerationResponse {
            job: generation_job_view(&job)?,
            study: crate::design::model::study_view(&study)?,
            replayed: true,
        });
    };
    atrium_core::design::can_retry_generation_job(
        job.state,
        job.failure_class,
        job.retryable,
        job.infrastructure_attempts,
        MAX_GENERATION_INFRA_ATTEMPTS,
        job.task_attempts,
        MAX_GENERATION_TASK_ATTEMPTS,
    )
    .map_err(|_| conflict_error("Generation job cannot be retried."))?;
    if super::service::manual_render_active(&mut tx, study_id).await? {
        return Err(conflict_error(
            "A render or preview rebuild is still active.",
        ));
    }
    if generation_revision_matches(&job, &study)
        && let Err(problem) = plan::checked(&job)
    {
        problem
            .reject(&mut tx, &job, now)
            .await
            .map_err(map_queue_error)?;
        super::retry::complete(&mut tx, receipt, None).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        return Err(conflict_error(
            "The saved generation plan is invalid. Start a new generation.",
        ));
    }
    if !generation_job_matches_study(&job, &study) {
        invalidate_generation_job_in_tx(
            &mut tx,
            &job,
            "cancelled",
            "Design generation was superseded by a changed study revision.",
            actor.queue_actor(),
            None,
            now,
        )
        .await
        .map_err(map_queue_error)?;
        super::retry::complete(&mut tx, receipt, None).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        return Err(conflict_error(
            "Generation job is stale for the current study revision.",
        ));
    }
    // Refuse to replay pre-upgrade context or an expired/detached source.
    if !source_is_current(&mut tx, &study, &job, now)
        .await
        .map_err(|error| database_error(&error))?
    {
        return Err(conflict_error(
            "Screenshot context changed. Start a new generation.",
        ));
    }
    let new_revision: i64 = sqlx::query_scalar(
        "UPDATE design_studies SET state = 'generating', status = 'brief_ready', \
         selected_variant_id = NULL, \
         brief_approved_by = COALESCE(brief_approved_by, $1), \
         brief_approved_at = COALESCE(brief_approved_at, $2), \
         generation_job_id = $3, generation_state = 'queued', \
         generation_failure_class = NULL, generation_failure_code = NULL, \
         generation_failure_message = NULL, generation_retryable = false, \
         revision = revision + 1, updated_at = $2 WHERE id = $4 AND project_id = $5 \
         RETURNING revision",
    )
    .bind(actor.account_id)
    .bind(now)
    .bind(job.id)
    .bind(study_id)
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'queued', command_id = NULL, \
         failure_class = NULL, failure_code = NULL, failure_message = NULL, retryable = false, \
         started_at = NULL, finished_at = NULL, study_revision = $3, updated_at = $1 \
         WHERE id = $2",
    )
    .bind(now)
    .bind(job.id)
    .bind(new_revision)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE design_rounds SET state = 'render_requested', updated_at = $1 \
         WHERE id = $2 AND study_id = $3",
    )
    .bind(now)
    .bind(job.round_id)
    .bind(study_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated_job = load_generation_job_in_tx(&mut tx, project_id, study_id, job_id, false)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let view = generation_job_view(&updated_job)?;
    let study_view = load_study_view(&mut tx, project_id, study_id).await?;
    audit_generation(
        &mut tx,
        context,
        actor,
        "design.generate.retried",
        project_id,
        job.id,
        json!({
            "job_id": job.id,
            "study_id": study_id,
            "round_id": job.round_id,
            "state": "queued",
        }),
    )
    .await?;
    super::retry::complete(&mut tx, receipt, Some(study_view.revision)).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(DesignGenerationResponse {
        job: view,
        study: study_view,
        replayed: false,
    })
}

/// Cancels a queued/running generation job and its active command.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn cancel_generation(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    study_id: Uuid,
    job_id: Uuid,
    expected_revision: Option<u64>,
    if_match: Option<u64>,
) -> ApiResult<DesignGenerationResponse> {
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let study =
        lock_study_for_mutation(&mut tx, actor, project_id, study_id, StudyMutation::Edit).await?;
    check_expected_revision(expected_revision, if_match, study.revision)?;
    let job = load_generation_job_in_tx(&mut tx, project_id, study_id, job_id, true)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if job.state.is_terminal() {
        return Err(conflict_error("Generation job is already terminal."));
    }
    if !generation_revision_matches(&job, &study) {
        return Err(conflict_error(
            "This generation has been superseded by a newer study revision.",
        ));
    }
    cancel_generation_command(&mut tx, &job, now).await?;
    release_design_generation_reservations_in_tx(&mut tx, project_id, job.id, "cancelled", now)
        .await
        .map_err(QueueError::from)
        .map_err(map_queue_error)?;
    let message = sanitize_design_text("Design generation was cancelled by a human.", 1000);
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
         failure_code = 'cancelled', failure_message = $1, retryable = false, \
         finished_at = $2, updated_at = $2 WHERE id = $3",
    )
    .bind(&message)
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE design_studies SET state = 'generation_failed', status = 'failed', \
         generation_job_id = $1, generation_state = 'cancelled', \
         generation_failure_class = 'infrastructure', generation_failure_code = 'cancelled', \
         generation_failure_message = $2, generation_retryable = false, \
         revision = revision + 1, updated_at = $3 WHERE id = $4 AND project_id = $5",
    )
    .bind(job.id)
    .bind(&message)
    .bind(now)
    .bind(study_id)
    .bind(project_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    settle_auto_render_mirror_in_tx(
        &mut tx,
        study_id,
        now,
        false,
        Some("cancelled"),
        Some("cancelled"),
        Some(&message),
        false,
    )
    .await
    .map_err(map_queue_error)?;
    sqlx::query(
        "UPDATE design_rounds SET state = 'failed', source_ref = COALESCE(source_ref, $4), \
         updated_at = $1 WHERE id = $2 AND study_id = $3",
    )
    .bind(now)
    .bind(job.round_id)
    .bind(study_id)
    .bind(job.source_ref.as_deref())
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated_job = load_generation_job_in_tx(&mut tx, project_id, study_id, job_id, false)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let view = generation_job_view(&updated_job)?;
    let study_view = load_study_view(&mut tx, project_id, study_id).await?;
    let event_value =
        generation_event_value(&updated_job, CoreJobState::Cancelled).map_err(map_queue_error)?;
    let event = NewEvent::new(
        "design.generation_cancelled",
        Some(project_id),
        actor.queue_actor(),
        event_value,
        now,
    )
    .with_links(study.task_id, None, None)
    .with_resource("design_generation_job", job.id.to_string(), None);
    crate::queue::append_event_in_tx(&mut tx, &event)
        .await
        .map_err(map_queue_error)?;
    audit_generation(
        &mut tx,
        context,
        actor,
        "design.generate.cancelled",
        project_id,
        job.id,
        json!({
            "job_id": job.id,
            "study_id": study_id,
            "round_id": job.round_id,
            "state": "cancelled",
        }),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(DesignGenerationResponse {
        job: view,
        study: study_view,
        replayed: false,
    })
}
