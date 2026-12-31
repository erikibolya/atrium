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

use std::collections::BTreeSet;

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
    CommandEnvelope, CommandError, CommandPayload, DesignGenerateCommandPayload,
    DesignGenerateResult, MAX_DESIGN_ANNOTATIONS, is_protected_branch,
};
use atrium_core::FailureClass;
use atrium_core::budget::BudgetGateDecision;
use atrium_core::design::{
    DesignGenerationJobState as CoreJobState, DesignStudyState, MAX_GENERATION_INFRA_ATTEMPTS,
    MAX_GENERATION_TASK_ATTEMPTS, classify_generation_failure, sanitize_design_text,
};
use atrium_core::redaction::RedactionConfig;
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::artifacts::Inspection;
use crate::AppState;
use crate::api::access::{Actor, map_queue_error, record_audit_in_tx};
use crate::api::http::{
    CursorPosition, body_validation_failed, check_expected_revision, conflict_error,
    database_error, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
    internal_error,
};
use crate::artifacts::{ArtifactStore, VerifiedFiles};
use crate::audit::AuditRecord;
use crate::auth::{RequestContext, generate_session_token, hash_secret};
use crate::budgets::BudgetActor;
use crate::budgets::ai::{
    admit_design_claim_in_tx, design_generation_reservation_key,
    extend_design_generation_reservation_for_lease_in_tx,
    release_design_generation_reservations_in_tx, reserve_design_generation_in_tx,
};
use crate::budgets::hook::parse_reported_usage_with_flags;
use crate::budgets::ledger::record_design_generation_usage_in_tx;
use crate::design::artifacts::resolve_manifest;
use crate::design::cancel::{LegacyRender, settle_legacy_render};
use crate::design::model::StudyRecord;
use crate::design::mutation::DesignWrite;
use crate::design::service::{SERVER_RENDER_CAPS, fits_command_storage, load_study};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::claim::{ClaimAttempt, ClaimScan, ClaimTarget};
use crate::queue::contention::Candidate;
use crate::queue::delivery::{CommandLeaseRow, Kind};
use crate::queue::error::QueueError;
use crate::queue::evidence::Guard;
use crate::queue::model::{MAX_RESULT_BYTES, normalize_json_value, unix_millis};
use crate::queue::{
    CommandCompletionStatus, CommandStatus, CompleteCommandRequest, CompletionOutcome,
    DEFAULT_LEASE_TTL, NewEvent, QueueActor, append_event_in_tx,
    record_audit_in_tx as record_queue_audit_in_tx,
};
use crate::tokens::grant::{Check, Credential};
use crate::visual::evidence::{self as capture, Read, Screenshot};

mod binding;
mod dispatch;
mod plan;
pub(crate) use binding::matches_attempt;
pub(super) use plan::reject_recovery;

/// Column list for `design_generation_jobs AS j` selects. A queued retry
/// points to the next dispatch (or NULL), so validate its last issued lease
/// independently. Reads, replay, dispatch and claim use the same proof.
pub(crate) const GENERATION_JOB_SELECT: &str = "
    id, project_id, study_id, round_id, task_id, command_id, idempotency_key, plan_hash,
    request_id, study_revision, payload::text AS payload, variant_count, source_ref, source_commit, isolated_ref,
    isolated_commit, state, attempt, infrastructure_attempts, task_attempts, failure_class,
    failure_code, failure_message, retryable, result_manifest::text AS result_manifest, warnings, adapter_versions,
    artifact_refs, metadata, created_by, created_at, started_at, finished_at, updated_at,
    (j.state<>'queued' OR (
        j.attempt=j.task_attempts::bigint+j.infrastructure_attempts
        AND (j.attempt=0 OR EXISTS (
            SELECT FROM design_generation_claims g WHERE g.job_id=j.id AND g.attempt=j.attempt
              AND g.command_status='failed' AND g.reservation_status<>'active'))
        AND (SELECT CASE WHEN j.command_id IS NULL THEN count(*)=0
                  ELSE count(*)=1 AND max(d.command_ref) IS NOT DISTINCT FROM j.command_id::text END
             FROM design_generation_open_dispatches d WHERE d.job_id=j.id)
    )) AND CASE WHEN j.command_id IS NULL THEN CASE WHEN j.state='queued' THEN
        NOT EXISTS (SELECT FROM budget_reservations b
            WHERE b.design_generation_job_id=j.id AND b.phase='design' AND b.status='active')
        AND NOT EXISTS (SELECT FROM worker_commands c WHERE c.status='queued' AND
            c.idempotency_key='design.generate:'||j.id::text||':attempt:'||(j.attempt::bigint+1)::text)
        ELSE j.state IN ('failed','cancelled') AND NOT j.retryable END
    ELSE EXISTS (
        SELECT FROM worker_commands c WHERE c.id=j.command_id AND c.kind='design.generate'
          AND c.project_id=j.project_id AND c.task_id IS NOT DISTINCT FROM j.task_id AND c.run_id IS NULL
          AND c.payload->>'job_id'=j.id::text AND c.payload->>'study_id'=j.study_id::text
          AND c.payload->>'round_id'=j.round_id::text AND c.payload->>'request_id'=j.request_id::text
          AND c.idempotency_key='design.generate:'||j.id::text||':attempt:'||
            (j.attempt::bigint+CASE WHEN c.attempt=0 THEN 1 ELSE 0 END)::text
          AND CASE WHEN c.attempt=0 THEN
            j.state NOT IN ('running','succeeded') AND NOT j.retryable AND EXISTS (
                SELECT FROM budget_reservations b
                WHERE b.project_id=j.project_id AND b.task_id IS NOT DISTINCT FROM j.task_id
                  AND b.design_generation_job_id=j.id AND b.phase='design' AND b.run_id IS NULL
                  AND b.reservation_key='design-generate:'||j.id::text||':command:'||c.id::text
                  AND (j.state<>'queued' OR (c.status='queued' AND (b.status='active'
                    OR (b.status='released' AND b.released_reason='expired')))))
          ELSE c.attempt=j.attempt AND j.state<>'queued' AND EXISTS (
            SELECT FROM design_generation_claims g WHERE g.job_id=j.id AND g.command_id=c.id
              AND (NOT j.retryable OR (g.command_status='failed' AND g.reservation_status<>'active')))
          END
    ) END AS command_bound";

#[derive(Debug, Clone)]
pub(crate) struct GenerationJobRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub study_id: Uuid,
    pub round_id: Uuid,
    pub task_id: Option<Uuid>,
    pub command_id: Option<Uuid>,
    command_bound: bool,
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
        command_bound: row
            .try_get("command_bound")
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
    let plan = plan::for_view(record).ok_or_else(|| {
        conflict_error("The stored generation plan could not be verified. Reload the study.")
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

pub(crate) enum Source {
    /// Task recorded on the selected Capture round, or the backing task of a legacy study.
    RoundTask(Option<Uuid>),
    /// An independent study can select a task-owned upload without adopting its task.
    Screenshot { capture: Uuid, round: Uuid },
}

pub(crate) async fn authorize_source(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    project_id: Uuid,
    source: Source,
) -> ApiResult<()> {
    use crate::api::access::authorize_project_conn;
    use crate::authz::Capability;
    for (capability, scope) in [
        (Capability::CaptureRead, "capture:read"),
        (Capability::ArtifactRead, "artifact:read"),
    ] {
        authorize_project_conn(tx.as_mut(), actor, project_id, capability, &[scope]).await?;
    }
    let task_id = match source {
        Source::RoundTask(task) => task,
        // A later attachment does not change the original task grant. Lock both
        // sides of the binding through the receipt, even on a creation replay.
        Source::Screenshot { capture, round } => sqlx::query_scalar(
            "SELECT r.task_id FROM visual_captures c
             JOIN visual_rounds r ON r.id=c.round_id AND r.project_id=c.project_id AND r.capture_id=c.id
             WHERE c.project_id=$1 AND c.id=$2 AND r.id=$3 AND c.kind='screenshot'
               AND c.task_id IS NOT DISTINCT FROM r.task_id
             FOR SHARE OF c,r NOWAIT",
        )
        .bind(project_id)
        .bind(capture)
        .bind(round)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(QueueError::from)?
        .ok_or_else(ApiError::not_found)?,
    };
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
            "SELECT team_id FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL FOR SHARE NOWAIT",
        )
        .bind(task_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(QueueError::from)?
        .ok_or_else(ApiError::not_found)?;
        if !actor.allows_team(team_id) {
            return Err(ApiError::not_found());
        }
    } else if !actor.allows_team(None) {
        return Err(ApiError::not_found());
    }
    Ok(())
}

async fn authorize_study_source(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    study: &StudyRecord,
) -> ApiResult<()> {
    let source = match (
        study.task_id,
        study.source_capture_id,
        study.source_round_id,
    ) {
        (None, None, None) => return Ok(()),
        (Some(task), None, None) => Source::RoundTask(Some(task)),
        (None, Some(capture), Some(round)) => Source::Screenshot { capture, round },
        _ => return Err(ApiError::not_found()),
    };
    authorize_source(tx, actor, study.project_id, source).await
}

/// Keep the stored study and round for human review. Exclude historical
/// automatic Capture descriptions from new jobs and the prompt budget.
fn generation_brief(study: &StudyRecord) -> String {
    let text = atrium_core::design::designer_brief(
        study.brief.as_deref().unwrap_or_default(),
        &study.title,
    );
    sanitize_design_text(&text, atrium_core::design::MAX_BRIEF_CHARS)
}

fn generation_title(study: &StudyRecord) -> String {
    sanitize_design_text(study.title.trim(), 200)
}

// Leave space for the instructions, variants and title in the 24k prompt.
const MAX_GENERATION_TEXT_CHARS: usize = 21_000;

/// Use the first generation event as the comment boundary. A human may add
/// a comment after planning, even with an identical database timestamp.
/// A retry must reproduce the original plan, without adopting later text.
async fn generation_context(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    screenshots: Vec<Screenshot>,
    job: Option<Uuid>,
) -> Result<(Vec<String>, Vec<DesignGenerationVisualEvidence>, usize), QueueError> {
    let mut annotations = Vec::new();
    let mut evidence = Vec::with_capacity(screenshots.len());
    let mut seen = BTreeSet::new();
    let brief = generation_brief(study);
    for row in screenshots {
        evidence.push(DesignGenerationVisualEvidence {
            label: "Screenshot description and notes".to_owned(),
            note: "Text only. No image supplied. Do not fetch the artifact.".to_owned(),
            artifact_id: Some(row.artifact_id),
            mime: Some(row.mime),
        });
        let summary = row.summary.filter(|text| {
            brief
                .strip_prefix(text.trim())
                .is_none_or(|rest| !rest.is_empty() && !rest.starts_with('\n'))
        });
        // Validate the entire upload first. Deduplicate in pin order before
        // applying the command's 64-note limit, including across screenshots.
        for text in summary.into_iter().chain(row.notes) {
            let note = sanitize_design_text(text.trim(), 4000);
            if !note.is_empty() && seen.insert(note.clone()) {
                annotations.push(note);
            }
        }
    }
    let mut input_chars = brief.chars().count()
        + annotations
            .iter()
            .map(|note| note.chars().count() + 3)
            .sum::<usize>();
    // The human explicitly selected the pins. Reject oversize selections,
    // but do not let an additional discussion disable future generations.
    // Only whole, distinct comments that still fit may follow the selection.
    if annotations.len() >= MAX_DESIGN_ANNOTATIONS || input_chars >= MAX_GENERATION_TEXT_CHARS {
        return Ok((annotations, evidence, input_chars));
    }
    let comments: Vec<String> = sqlx::query_scalar(
        "SELECT d.body FROM design_comments d WHERE d.study_id=$1 AND
         ($2::text IS NULL OR EXISTS (
            SELECT FROM events e WHERE e.type='design.comment_created' AND e.project_id=$3
             AND e.resource_kind='design_comment' AND e.resource_id=d.id::text
             AND e.payload->>'study_id'=d.study_id::text AND e.seq < (
                SELECT min(g.seq) FROM events g WHERE g.type='design.generation_requested'
                  AND g.project_id=$3 AND g.resource_kind='design_generation_job' AND g.resource_id=$2
             )))
         ORDER BY d.created_at ASC,d.id ASC LIMIT 32",
    )
    .bind(study.id)
    .bind(job.map(|id| id.to_string()))
    .bind(study.project_id)
    .fetch_all(tx.as_mut())
    .await?;
    for body in comments {
        let note = sanitize_design_text(body.trim(), atrium_core::design::MAX_COMMENT_CHARS);
        if !note.is_empty() && seen.insert(note.clone()) {
            let cost = note.chars().count() + 3; // "- " and newline
            if annotations.len() == MAX_DESIGN_ANNOTATIONS
                || input_chars + cost > MAX_GENERATION_TEXT_CHARS
            {
                break;
            }
            input_chars += cost;
            annotations.push(note);
        }
    }
    Ok((annotations, evidence, input_chars))
}

/// Never derive source IDs from the brief. The caller authorizes capture and
/// artifact reads before collecting this context.
async fn collect_generation_context_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> ApiResult<(Vec<String>, Vec<DesignGenerationVisualEvidence>)> {
    let rows = capture_rows(tx, study, inspection, now)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    let (annotations, evidence, input_chars) = generation_context(tx, study, rows, None)
        .await
        .map_err(map_queue_error)?;
    if input_chars > MAX_GENERATION_TEXT_CHARS {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::body(
                "/source_capture",
                "too_long",
                "Shorten the brief or screenshot notes before generation.",
            ),
        ]));
    }
    Ok((annotations, evidence))
}

/// `None` means a selected source is unavailable. A task without a selected
/// source can instead return an empty list. Keep that distinction on replay,
/// dispatch and claim, even for an old job with an empty evidence snapshot.
async fn capture_rows(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> Result<Option<Vec<Screenshot>>, QueueError> {
    if study.source_capture_id.is_some() != study.source_round_id.is_some() {
        return Ok(None);
    }
    let read = if inspection.locked {
        Read::Locked
    } else {
        Read::Snapshot
    };
    let (rows, records) = match Box::pin(capture::screenshots(
        tx.as_mut(),
        read,
        study.project_id,
        study.id,
        study.task_id,
        study.source_capture_id.zip(study.source_round_id),
    ))
    .await
    {
        Ok(inputs) => inputs,
        Err(
            QueueError::NotFound(_)
            | QueueError::CorruptRow(_)
            | QueueError::Conflict(capture::UNAVAILABLE),
        ) => return Ok(None),
        // A busy source defers the candidate; it is not lost evidence.
        Err(error) => return Err(error),
    };
    if !records.is_empty() {
        let Some(store) = inspection.store else {
            return Ok(None);
        };
        let mut files = inspection
            .files
            .clone()
            .unwrap_or_else(|| VerifiedFiles::new(store));
        for record in &records {
            files.include(record);
        }
        if files.expired(now) || !files.available().await? {
            return Ok(None);
        }
        inspection.files = Some(files);
    }
    Ok(Some(rows))
}

/// Render and rebuild commands never carry screenshot text or media. Recheck
/// the source under the same lock used for generation, including imported tasks.
pub(super) async fn capture_available(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    store: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> Result<bool, QueueError> {
    if study.source_capture_id.is_none() && study.task_id.is_none() {
        return Ok(study.source_round_id.is_none());
    }
    Ok(capture_rows(tx, study, store, now).await?.is_some())
}

pub(super) async fn check_capture_available(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    if !capture_available(tx, study, inspection, now)
        .await
        .map_err(map_queue_error)?
    {
        return Err(ApiError::not_found());
    }
    Ok(())
}

pub(crate) async fn authorize_render_source(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    study: &StudyRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    authorize_study_source(tx, actor, study).await?;
    check_capture_available(tx, study, inspection, now).await
}

/// Check the immutable snapshot at lease time, including pre-upgrade queued
/// commands and automatic retries. Only the original saved text can be leased.
async fn source_problem(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    job: &GenerationJobRecord,
    store: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> Result<Option<plan::Problem>, QueueError> {
    if job.task_id != study.task_id {
        return Ok(Some(plan::Problem::CaptureUnavailable));
    }
    let Some(plan) = &job.payload else {
        return Ok(Some(plan::Problem::Unreadable));
    };
    let Some(rows) = capture_rows(tx, study, store, now).await? else {
        return Ok(Some(plan::Problem::CaptureUnavailable));
    };
    let (annotations, evidence, input_chars) =
        generation_context(tx, study, rows, Some(job.id)).await?;
    if input_chars <= MAX_GENERATION_TEXT_CHARS
        && evidence == plan.visual_evidence
        && annotations == plan.annotations
    {
        Ok(None)
    } else if study.task_id.is_none() && study.source_capture_id.is_none() {
        // A text-only study has no media to restore. Never replay notes
        // from an earlier project-wide context query, even with a valid hash.
        Ok(Some(plan::Problem::Invalid))
    } else {
        Ok(Some(plan::Problem::CaptureUnavailable))
    }
}

async fn plan_problem(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    job: &GenerationJobRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> Result<Option<plan::Problem>, QueueError> {
    if let Err(problem) = plan::for_study(job, study) {
        return Ok(Some(problem));
    }
    source_problem(tx, study, job, inspection, now).await
}

/// A lost response can be acknowledged without changing the job. Pending
/// work must still match the current revision, including the selected notes.
/// A terminal receipt can describe an older round after a subsequent edit.
async fn replay_generation(
    tx: &mut Transaction<'_, Postgres>,
    study: &StudyRecord,
    job: &GenerationJobRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> ApiResult<DesignGenerationResponse> {
    if job.task_id != study.task_id {
        return Err(ApiError::not_found());
    }
    let problem = if job.state.is_terminal() && !job.retryable {
        check_capture_available(tx, study, inspection, now).await?;
        plan::checked(job).err()
    } else {
        plan_problem(tx, study, job, inspection, now)
            .await
            .map_err(map_queue_error)?
    };
    match problem {
        Some(plan::Problem::CaptureUnavailable) => Err(ApiError::not_found()),
        Some(_) => Err(conflict_error(
            "The saved generation plan could not be verified. Reload the study.",
        )),
        None => Ok(DesignGenerationResponse {
            job: generation_job_view(job)?,
            study: super::model::study_view(study)?,
            replayed: true,
        }),
    }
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

pub(super) async fn active_generation_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
) -> ApiResult<Option<GenerationJobRecord>> {
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j \
         WHERE study_id = $1 AND state IN ('queued', 'running') \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE NOWAIT"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(QueueError::from)?;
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
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j \
         WHERE id = $1 AND study_id = $2 AND project_id = $3{suffix}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .bind(study_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(QueueError::from)?;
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

/// A pre-upgrade plan can have a valid hash but still contain private text
/// from the automatic Capture description. It needs a new, explicit request.
pub(super) fn generation_job_matches_study(job: &GenerationJobRecord, study: &StudyRecord) -> bool {
    generation_revision_matches(job, study)
        && job.payload.as_ref().is_some_and(|plan| {
            plan.study_title == generation_title(study) && plan.brief == generation_brief(study)
        })
}

/// The loop endpoint already holds the project, loop, study and job rows.
/// Check the same round, brief and source snapshot used when issuing a lease.
pub(crate) async fn validate_selection_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    project_id: Uuid,
    study_id: Uuid,
    selection: atrium_contracts::ops::GenerationSelection,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
) -> ApiResult<i32> {
    let study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    authorize_study_source(tx, actor, &study).await?;
    let job =
        load_generation_job_in_tx(tx, project_id, study_id, selection.job_id.as_uuid(), false)
            .await?
            .ok_or_else(ApiError::not_found)?;
    if study.state != DesignStudyState::Generating
        || job.state != CoreJobState::Queued
        || study.revision != selection.study_revision
        || plan_problem(tx, &study, &job, inspection, now)
            .await
            .map_err(map_queue_error)?
            .is_some()
    {
        return Err(conflict_error(
            "Reload the study and select its current queued generation.",
        ));
    }
    i32::try_from(job.attempt).map_err(|_| ApiError::internal_error())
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
    let command = binding::cancel(tx, job, now).await?;
    release_design_generation_reservations_in_tx(tx, job.project_id, job.id, "cancelled", now)
        .await
        .map_err(QueueError::from)?;
    let bounded = sanitize_design_text(message, 1000);
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
         failure_code = $1, failure_message = $2, retryable = false, finished_at = $3, \
         updated_at = $3, command_id=$5 WHERE id = $4 AND state IN ('queued', 'running', 'failed')",
    )
    .bind(failure_code)
    .bind(&bounded)
    .bind(now)
    .bind(job.id)
    .bind(command)
    .execute(tx.as_mut())
    .await?;
    let mut cancelled = job.clone();
    cancelled.command_id = command;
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
    inspection: &mut Inspection<'_>,
) -> ApiResult<Option<GenerationJobRecord>> {
    if let Some(existing) = active_generation_job_in_tx(tx, study_id).await? {
        return Ok(Some(existing));
    }
    let study = load_study(tx.as_mut(), project_id, study_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let brief = generation_brief(&study);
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
    let (annotations, visual_evidence) =
        collect_generation_context_in_tx(tx, &study, inspection, now).await?;
    let variants = default_generation_variants(usize::from(variant_count.unwrap_or(3)));
    let job_id = Uuid::now_v7();
    let request_id = Uuid::now_v7();
    let payload = DesignGenerateCommandPayload {
        job_id: atrium_contracts::design::DesignGenerationJobId::from_uuid(job_id),
        study_id: DesignStudyId::from_uuid(study_id),
        round_id: DesignRoundId::from_uuid(round_id),
        request_id: atrium_contracts::ids::RenderRequestId::from_uuid(request_id),
        study_title: generation_title(&study),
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
        "INSERT INTO design_generation_jobs AS j \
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
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j \
         WHERE study_id = $1 AND (state IN ('queued', 'running') OR (state = 'failed' AND retryable)) \
         ORDER BY CASE WHEN state IN ('queued', 'running') THEN 0 ELSE 1 END, \
                  created_at DESC, id DESC FOR UPDATE NOWAIT"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(QueueError::from)?;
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

/// A task writer can need the project for settlement or admission. A busy
/// task will be retried on a later pass. A missing link is handled separately
/// by the model check, so a deleted task never leaves an infinite wait.
async fn linked_task_busy(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    task: Option<Uuid>,
) -> Result<bool, QueueError> {
    let Some(task) = task else {
        return Ok(false);
    };
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL)
            AND NOT EXISTS(SELECT FROM tasks WHERE id=$1 AND project_id=$2 AND deleted_at IS NULL
                           FOR SHARE SKIP LOCKED)",
    )
    .bind(task)
    .bind(project)
    .fetch_one(tx.as_mut())
    .await?)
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
        Err(QueueError::Conflict(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

async fn fail_missing_designer_model(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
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

/// Recheck the loop and the latest round after taking the job and project
/// locks. Leave a busy study for a later pass, before reserving any money.
async fn lock_dispatch_study(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    now: OffsetDateTime,
) -> Result<Option<StudyRecord>, QueueError> {
    if !crate::queue::tx::loop_permits_generation_in_tx(
        tx,
        job.project_id,
        job.id,
        job.attempt,
        now,
    )
    .await?
    {
        return Ok(None);
    }
    let locked = sqlx::query(
        "SELECT id FROM design_studies WHERE id=$1 AND project_id=$2 FOR UPDATE SKIP LOCKED",
    )
    .bind(job.study_id)
    .bind(job.project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    if locked.is_none() {
        return Ok(None);
    }
    let study = load_study(tx.as_mut(), job.project_id, job.study_id)
        .await?
        .ok_or(QueueError::CorruptRow("design_study"))?;
    Ok(Some(study))
}

/// Deterministic supervisor trigger: dispatches queued generation jobs and retries retryable
/// infrastructure failures on the separate infrastructure budget.
pub(crate) async fn dispatch_pending_generation_jobs_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    store: Option<&ArtifactStore>,
    now: OffsetDateTime,
    heartbeat_threshold: OffsetDateTime,
    expected: &atrium_contracts::updates::PlatformExpectation,
    deploy_draining: bool,
) -> Result<Vec<Guard>, QueueError> {
    let mut guards = Vec::new();
    if deploy_draining {
        return Ok(guards);
    }
    // Explicit selections run first. Each queue advances independently so
    // a backlog of blocked previews cannot consume every dispatch slot.
    let pending = dispatch::PENDING;
    let max_attempts = i32::try_from(MAX_GENERATION_INFRA_ATTEMPTS).unwrap_or(i32::MAX);
    let lock = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j
         JOIN (SELECT id AS budget_project FROM projects WHERE status='active' AND deleted_at IS NULL) p
           ON p.budget_project=j.project_id
         WHERE {pending} AND j.id=$2 AND j.project_id=$3
         FOR UPDATE OF j SKIP LOCKED FOR NO KEY UPDATE OF p SKIP LOCKED"
    );
    let mut waiting_projects = BTreeSet::new();
    let mut waiting_tasks = BTreeSet::new();
    let mut remaining = 50;
    for selected in [true, false] {
        if remaining == 0 {
            break;
        }
        let mut page = dispatch::Page::load(tx, selected, max_attempts, now).await?;
        while remaining != 0
            && let Some((id, project, task)) = page.next()
        {
            if waiting_projects.contains(&project)
                || task.is_some_and(|task| waiting_tasks.contains(&(project, task)))
            {
                continue;
            }
            let mut candidate = Candidate::begin(tx).await?;
            let locks = &mut candidate.tx;
            let Some(row) = sqlx::query(sqlx::AssertSqlSafe(lock.as_str()))
                .bind(max_attempts)
                .bind(id)
                .bind(project)
                .fetch_optional(locks.as_mut())
                .await?
            else {
                candidate.tx.rollback().await?;
                continue;
            };
            let job = map_generation_job_row(&row)
                .map_err(|_| QueueError::CorruptRow("design_generation_job"))?;
            let Some(study) = lock_dispatch_study(locks, &job, now).await? else {
                candidate.tx.rollback().await?;
                continue;
            };
            let task_id = job.task_id.or(study.task_id);
            if linked_task_busy(locks, job.project_id, task_id).await? {
                candidate.tx.rollback().await?;
                if let Some(task) = task_id {
                    waiting_tasks.insert((project, task));
                }
                continue;
            }
            let mut inspection = Inspection::locked(store);
            let result = dispatch_locked(
                locks,
                job,
                &study,
                &mut inspection,
                now,
                heartbeat_threshold,
                expected,
            )
            .await;
            match candidate.finish(result).await? {
                Some(Dispatch::Funded) => {
                    guards.extend(inspection.into_guards());
                    remaining -= 1;
                }
                Some(Dispatch::Handled) => remaining -= 1,
                Some(Dispatch::WaitProject) => {
                    waiting_projects.insert(project);
                }
                Some(Dispatch::WaitTask) => {
                    if let Some(task) = task_id {
                        waiting_tasks.insert((project, task));
                    }
                }
                None => {}
            }
        }
        page.finish(tx, max_attempts).await?;
    }
    Ok(guards)
}

enum Dispatch {
    Handled,
    Funded,
    WaitProject,
    WaitTask,
}

/// Keep the savepoint until the final round, event and audit writes. A
/// concurrent edit can still block after the estimate has been reserved.
#[allow(clippy::too_many_lines)]
async fn dispatch_locked(
    tx: &mut Transaction<'_, Postgres>,
    mut job: GenerationJobRecord,
    study: &StudyRecord,
    inspection: &mut Inspection<'_>,
    now: OffsetDateTime,
    heartbeat_threshold: OffsetDateTime,
    expected: &atrium_contracts::updates::PlatformExpectation,
) -> Result<Dispatch, QueueError> {
    let task_id = job.task_id.or(study.task_id);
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
        return Ok(Dispatch::Handled);
    }
    if !generation_revision_matches(&job, study) {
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
        return Ok(Dispatch::Handled);
    }
    job.command_bound = binding::lock_admission(tx, &job).await?;
    if let Some(problem) = plan_problem(tx, study, &job, inspection, now).await? {
        problem.reject(tx, &job, now).await?;
        return Ok(Dispatch::Handled);
    }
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
        return Ok(Dispatch::Handled);
    };
    let was_retry = job.state == CoreJobState::Failed;
    let next_attempt = job.attempt.saturating_add(1);
    let command_id = Uuid::now_v7();
    let command_key = generation_key(job.id, next_attempt);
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
            expected,
            job.project_id,
            now,
            heartbeat_threshold,
        )
        .await?
    {
        fail_missing_designer_model(tx, &job, now).await?;
        return Ok(Dispatch::Handled);
    }
    let payload_value = serde_json::to_value(&command_payload)
        .map_err(|_| QueueError::Internal("generation payload encoding"))?;
    if command_payload.validate().is_err() {
        plan::Problem::Invalid.reject(tx, &job, now).await?;
        return Ok(Dispatch::Handled);
    }
    if !fits_command_storage(tx, &payload_value).await? {
        plan::Problem::TooLarge.reject(tx, &job, now).await?;
        return Ok(Dispatch::Handled);
    }
    // Reserve the design model-call budget atomically through the shared project/day (and
    // optional linked task) gate before any worker command exists. A waiting/blocked project
    // leaves the generation job queued without a command so a later supervisor tick can
    // reserve and dispatch it once capacity is available.
    let (budget_outcome, _estimate) =
        reserve_design_generation_in_tx(tx, job.project_id, job.id, task_id, command_id, now)
            .await
            .map_err(QueueError::from)?;
    // All Designer jobs in the project use the same estimate, and
    // admission holds the price lock for the rest of this transaction.
    match budget_outcome.decision() {
        BudgetGateDecision::Wait => return Ok(Dispatch::WaitProject),
        BudgetGateDecision::Block => return Ok(Dispatch::WaitTask),
        BudgetGateDecision::Allow => {}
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
        return Ok(Dispatch::Handled);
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
    Ok(Dispatch::Funded)
}

fn generation_key(job_id: Uuid, attempt: u32) -> String {
    format!("design.generate:{job_id}:attempt:{attempt}")
}

pub(crate) async fn active_job(
    tx: &mut Transaction<'_, Postgres>,
    command: &CommandLeaseRow,
) -> Result<Uuid, QueueError> {
    let job = binding::owner(tx, command)
        .await?
        .ok_or(QueueError::LeaseLost)?;
    plan::command(&job, command).map_err(|_| QueueError::LeaseLost)?;
    Ok(job.id)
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
pub(crate) async fn claim_design_generate_if_next(
    state: &AppState,
    credential: &Credential,
    allowed_project_ids: &[Uuid],
    kind_whitelist: &[String],
    available_slots: u32,
    now: OffsetDateTime,
) -> Result<Option<CommandEnvelope>, QueueError> {
    if available_slots == 0
        || !credential.project_wide()
        || allowed_project_ids.is_empty()
        || !kind_whitelist.iter().any(|kind| kind == "design.generate")
    {
        return Ok(None);
    }
    ClaimScan::run(allowed_project_ids, |mut scan| async move {
        let result =
            claim_generation_once(state, credential, allowed_project_ids, now, &mut scan).await;
        (scan, result)
    })
    .await
}

#[allow(clippy::too_many_lines)]
async fn claim_generation_once(
    state: &AppState,
    credential: &Credential,
    allowed_project_ids: &[Uuid],
    now: OffsetDateTime,
    scan: &mut ClaimScan,
) -> Result<ClaimAttempt<CommandEnvelope>, QueueError> {
    let worker_id = credential.worker;
    let mut tx = state.pool().begin().await?;
    let Some(slot) =
        super::worker::lock_design_worker(&mut tx, worker_id, "design.generate", state).await?
    else {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    };
    // A worker can appear after dispatch. Prefer commands it can actually
    // execute so an older job awaiting another worker never blocks them.
    // Lock the price before the reservation. A shared worker can skip a
    // project under edit and keep processing another project's commands.
    let skip_busy = if allowed_project_ids.len() > 1 {
        "SKIP LOCKED"
    } else {
        ""
    };
    let binding = matches_attempt();
    let candidate_sql = format!(
        "SELECT c.id, c.project_id, c.task_id,
                (c.payload->>'model' IS NULL AND 'explicit-model-required-v1' = ANY(w.capability_tags)) AS needs_model
         FROM worker_commands c JOIN workers w ON w.id=$2
         JOIN projects p ON p.id=c.project_id AND p.status='active' AND p.deleted_at IS NULL
         WHERE c.status='queued' AND c.project_id=ANY($1)
           AND c.id <> ALL($4::uuid[])
           AND c.kind='design.generate' AND {}
           AND NOT EXISTS (SELECT 1 FROM project_loops pl WHERE pl.project_id=c.project_id
               AND (pl.state <> 'active' OR pl.only_task_id IS NOT NULL OR pl.deadline_at <= $3
                 OR (pl.only_generation_job_id IS NOT NULL AND NOT EXISTS (
                    SELECT FROM design_generation_jobs j WHERE j.project_id=pl.project_id
                    AND j.id=pl.only_generation_job_id AND j.state='queued' AND {binding}
                    AND j.attempt=pl.generation_attempts_used AND pl.deadline_at IS NOT NULL))))
           AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=c.project_id AND ps.enabled
               AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$3))
         ORDER BY needs_model, c.priority DESC, c.created_at ASC, c.id ASC
          FOR UPDATE OF c SKIP LOCKED FOR NO KEY UPDATE OF p {skip_busy} LIMIT 1",
        super::availability::OFFERS_DESIGN_MODEL
    );
    // Take the task lock only after command and project. A task edit can
    // require either of those rows. Release both on contention and keep
    // looking for work for this worker, preserving the original reservation.
    let candidate: Option<(Uuid, Uuid, Option<Uuid>, bool)> =
        sqlx::query_as(sqlx::AssertSqlSafe(candidate_sql.as_str()))
            .bind(allowed_project_ids)
            .bind(worker_id)
            .bind(now)
            .bind(scan.examined())
            .fetch_optional(tx.as_mut())
            .await?;
    let Some((command_id, project, task, needs_model)) = candidate else {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    };
    scan.selected(&mut tx, command_id).await?;
    if linked_task_busy(&mut tx, project, task).await? {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    let row = CommandLeaseRow::lock(&mut tx, command_id, DEFAULT_LEASE_TTL).await?;
    if row.kind != Kind::Generation || row.status != CommandStatus::Queued {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    let Some(mut job) = binding::owner(&mut tx, &row).await? else {
        sqlx::query(
            "UPDATE worker_commands SET status = 'cancelled', finished_at = $1, updated_at = $1 \
             WHERE id = $2 AND status = 'queued'",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
        tx.commit().await?;
        return Ok(ClaimAttempt::Stale);
    };
    let dispatch = ClaimTarget::Generation {
        job: job.id,
        prior_attempt: job.attempt,
    };
    if !dispatch
        .authorized(&mut tx, credential, row.project_id, Check::Observe)
        .await?
        || !crate::queue::tx::loop_permits_generation_in_tx(
            &mut tx,
            row.project_id,
            job.id,
            job.attempt,
            credential.now(),
        )
        .await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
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
        return Ok(ClaimAttempt::Stale);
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
        return Ok(ClaimAttempt::Stale);
    }
    job.command_bound = match binding::lock_admission(&mut tx, &job).await {
        Err(QueueError::Database(error)) if crate::queue::error::lock_unavailable(&error) => {
            tx.rollback().await?;
            return Ok(ClaimAttempt::Stale);
        }
        result => result?,
    };
    let payload = match plan::command(&job, &row) {
        Ok(payload) if generation_job_matches_study(&job, &study) => payload,
        problem => {
            problem
                .err()
                .unwrap_or(plan::Problem::Invalid)
                .reject(&mut tx, &job, now)
                .await?;
            tx.commit().await?;
            return Ok(ClaimAttempt::Stale);
        }
    };
    if needs_model {
        if super::availability::requires_explicit_model(
            &mut tx,
            state.config().expected_platform(),
            job.project_id,
            now,
            now.saturating_sub(state.config().worker_offline_after()),
        )
        .await?
        {
            fail_missing_designer_model(&mut tx, &job, now).await?;
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }
        return Ok(ClaimAttempt::Stale);
    }
    let Some(hold) = admit_design_claim_in_tx(
        &mut tx,
        row.project_id,
        job.id,
        job.task_id,
        command_id,
        now,
    )
    .await
    .map_err(QueueError::from)?
    else {
        // Expired or repriced reservation: cancel the stale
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
        return Ok(ClaimAttempt::Stale);
    };
    let selection = designer_model(&mut tx, job.project_id, job.task_id).await?;
    let changed = selection.is_none_or(|model| model.full_reference() != payload.model);
    let mut inspection = Inspection::locked(Some(state.artifact_store()));
    let problem = if changed {
        Some(plan::Problem::ModelChanged)
    } else {
        source_problem(&mut tx, &study, &job, &mut inspection, now).await?
    };
    if let Some(problem) = problem {
        problem.reject(&mut tx, &job, now).await?;
        tx.commit().await?;
        return Ok(ClaimAttempt::Stale);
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
    let attempt = job.attempt.saturating_add(1);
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
    let envelope = super::worker::envelope(
        row,
        attempt,
        lease_id,
        lease_token,
        now,
        lease_expires_at,
        CommandPayload::DesignGenerate(payload),
    )?;
    let deadline = hold
        .expires_at
        .map_or(lease_expires_at, |end| end.min(lease_expires_at));
    if !inspection.available().await?
        || !dispatch
            .permitted(
                &mut tx,
                &slot,
                Some(credential),
                project,
                now,
                inspection.limit(deadline),
            )
            .await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    tx.commit().await?;
    Ok(ClaimAttempt::Claimed(Box::new(envelope)))
}

/// Reconcile the locked command and the matching generation attempt. The
/// queue rolls back both when any required evidence or budget row is busy.
pub(crate) async fn expire_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    store: Option<&ArtifactStore>,
    now: OffsetDateTime,
) -> Result<Option<Guard>, QueueError> {
    let row = CommandLeaseRow::lock(tx, command_id, DEFAULT_LEASE_TTL).await?;
    crate::budgets::gate::lock_project_budget_serialization_in_tx(tx, row.project_id).await?;
    let stored = json!({
        "server_recovered": true,
        "lease_id": row.lease_id,
        "worker_id": row.worker_id,
        "idempotency_key": null,
        "status": "failed",
        "started_at_ms": row.deadline.map(|_| unix_millis(now)),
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
    // Keep the original proof for late settlement even if a newer command
    // owns the job. Its reservation must survive this recovery.
    let Some(job) = binding::owner(tx, &row).await? else {
        return Ok(None);
    };
    release_design_generation_reservations_in_tx(tx, job.project_id, job.id, "expired", now)
        .await
        .map_err(QueueError::from)?;
    let study = super::worker::lock_study(tx, job.study_id).await?;
    let Some(study) = study.filter(|study| generation_revision_matches(&job, study)) else {
        invalidate_generation_job_in_tx(
            tx,
            &job,
            "cancelled",
            "Design generation was superseded by a changed study revision.",
            QueueActor::System,
            row.worker_id,
            now,
        )
        .await?;
        return Ok(None);
    };
    if let Err(problem) = plan::command(&job, &row).and_then(|_| {
        generation_job_matches_study(&job, &study)
            .then_some(())
            .ok_or(plan::Problem::Invalid)
    }) {
        problem.reject(tx, &job, now).await?;
        return Ok(None);
    }
    let mut inspection = Inspection::locked(store);
    if let Some(problem) = source_problem(tx, &study, &job, &mut inspection, now).await? {
        problem.reject(tx, &job, now).await?;
        return Ok(None);
    }
    let message = sanitize_design_text("Generation lease expired on the worker.", 1000);
    fail_generation_job_in_tx(
        tx,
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
    Ok(inspection.files.map(Guard::design))
}

fn command_target_status(status: CommandCompletionStatus) -> CommandStatus {
    match status {
        CommandCompletionStatus::Succeeded => CommandStatus::Completed,
        CommandCompletionStatus::Failed => CommandStatus::Failed,
        CommandCompletionStatus::Cancelled => CommandStatus::Cancelled,
    }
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
    // Issued commands finish with their worker result or expiry receipt.
    // A server-side stop or preflight failure owns the command transition.
    let mut job = std::borrow::Cow::Borrowed(job);
    if job.state != CoreJobState::Running || (cancelled && actor_worker.is_none()) {
        let command = binding::cancel(tx, &job, now).await?;
        if command != job.command_id {
            job.to_mut().command_id = command;
        }
    }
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
         finished_at = $8, updated_at = $8, command_id=$10 WHERE id = $9",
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
    .bind(job.command_id)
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
    let legacy = if cancelled {
        LegacyRender::Cancelled("Design generation was cancelled.")
    } else {
        LegacyRender::Failed {
            class: failure_class,
            code: failure_code,
            message: &failure_message,
            retryable: retry_allowed,
        }
    };
    settle_legacy_render(tx, job.study_id, legacy, now).await?;
    let actor = actor_worker.map_or(QueueActor::System, QueueActor::Worker);
    let event_type = if cancelled {
        "design.generation_cancelled"
    } else {
        "design.generation_failed"
    };
    let event_value = generation_event_value_with_failure(
        &job,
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
            "command_id": job.command_id,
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

/// The issued command, claim audit and independently persisted reservation identify
/// the original call, including after cancellation or a retry. We can still
/// settle actual usage when a saved plan is no longer readable.
async fn settle_design_generation_completion_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    row: &CommandLeaseRow,
    current: Option<&GenerationJobRecord>,
    stored_result: &Value,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let worker_id = row.worker_id.ok_or(QueueError::LeaseLost)?;
    let job_id = binding::job_id(row).ok_or(QueueError::LeaseLost)?;
    if row.attempt == 0
        || row.run_id.is_some()
        || row.idempotency_key != generation_key(job_id, row.attempt)
        || current.is_some_and(|job| {
            job.id != job_id || job.attempt != row.attempt || job.state != CoreJobState::Running
        })
    {
        return Err(QueueError::LeaseLost);
    }
    let reservation_key = design_generation_reservation_key(job_id, row.id);
    // The command is already locked and its lease secret has been proven.
    // Lock the original job and funding receipt through the same view that
    // gates retry. A newer attempt's pointer cannot authorize or veto spend.
    let binding = sqlx::query(
        "SELECT reservation_id FROM design_generation_claims
         WHERE job_id=$1 AND command_id=$2 AND attempt=$3 FOR SHARE",
    )
    .bind(job_id)
    .bind(row.id)
    .bind(i64::from(row.attempt))
    .fetch_optional(tx.as_mut())
    .await?;
    if binding.is_none() {
        return Err(QueueError::LeaseLost);
    }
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
    let actor = BudgetActor {
        audit_actor: crate::audit::AuditActor::worker(worker_id),
        queue_actor: QueueActor::Worker(worker_id),
        request_context: None,
    };
    record_design_generation_usage_in_tx(
        tx,
        row.project_id,
        job_id,
        row.task_id,
        row.id,
        Some(row.attempt),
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

/// A retry can already own a different command. Settle only this submission's
/// original job, project and reservation, without changing the current study.
pub(crate) async fn settle_late_usage_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    row: &CommandLeaseRow,
    stored_result: &Value,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    settle_design_generation_completion_usage_in_tx(tx, row, None, stored_result, now).await
}

/// Apply a proven generation result inside the queue's delivery savepoint.
#[allow(clippy::too_many_lines, clippy::nonminimal_bool)]
pub(crate) async fn complete_generation_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    inspection: &mut Inspection<'_>,
    row: &CommandLeaseRow,
    request: &CompleteCommandRequest,
    stored_result: Value,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let job = binding::owner(tx, row)
        .await?
        .ok_or(QueueError::LeaseLost)?;
    let Some(study) = super::worker::lock_study(tx, job.study_id).await? else {
        return Err(QueueError::Conflict("Generation study is missing."));
    };
    settle_design_generation_completion_usage_in_tx(tx, row, Some(&job), &stored_result, now)
        .await?;
    // A valid lease can finish after the study revision has moved on. Record
    // incurred usage and the exact reply, without touching the newer study.
    if !generation_revision_matches(&job, &study) {
        let outcome =
            finish_generation_completion(tx, request, stored_result, CommandStatus::Cancelled, now)
                .await?;
        invalidate_generation_job_in_tx(
            tx,
            &job,
            "cancelled",
            "Design generation was superseded by a changed study revision.",
            QueueActor::System,
            Some(request.worker_id),
            now,
        )
        .await?;
        return Ok(outcome);
    }
    // Validate before applying either success or failure. A damaged plan
    // must not acquire a retry or consume a task attempt from the worker error.
    let plan = match plan::command(&job, row) {
        Ok(plan) if generation_job_matches_study(&job, &study) => plan,
        problem => {
            problem
                .err()
                .unwrap_or(plan::Problem::Invalid)
                .reject(tx, &job, now)
                .await?;
            return finish_generation_completion(
                tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await;
        }
    };
    if let Some(problem) = source_problem(tx, &study, &job, inspection, now).await? {
        problem.reject(tx, &job, now).await?;
        return finish_generation_completion(
            tx,
            request,
            stored_result,
            CommandStatus::Failed,
            now,
        )
        .await;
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
            tx,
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
                tx,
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
            return finish_generation_completion(
                tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await;
        }
        if let Err(message) = validate_generation_isolated_provenance(&job, plan, &generate_result)
        {
            fail_generation_job_in_tx(
                tx,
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
            return finish_generation_completion(
                tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await;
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
                    tx,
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
                return finish_generation_completion(
                    tx,
                    request,
                    stored_result,
                    CommandStatus::Failed,
                    now,
                )
                .await;
            };
            if manifest_artifact.sha256 != artifact.sha256
                || manifest_artifact.size_bytes != artifact.size_bytes
                || !manifest_artifact.mime.eq_ignore_ascii_case(&artifact.mime)
            {
                fail_generation_job_in_tx(
                    tx,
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
                return finish_generation_completion(
                    tx,
                    request,
                    stored_result,
                    CommandStatus::Failed,
                    now,
                )
                .await;
            }
        }
        let Some(resolved) =
            resolve_manifest(tx, inspection, job.project_id, request, manifest, now).await?
        else {
            fail_generation_job_in_tx(
                tx,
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
            return finish_generation_completion(
                tx,
                request,
                stored_result,
                CommandStatus::Failed,
                now,
            )
            .await;
        };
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
        settle_legacy_render(tx, job.study_id, LegacyRender::Succeeded, now).await?;
        super::notifications::decision_pending(tx, &study, job.round_id, now).await?;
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
            append_event_in_tx(tx, &event).await?;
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
        append_event_in_tx(tx, &completed_event).await?;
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
        append_event_in_tx(tx, &round_event).await?;
        record_queue_audit_in_tx(
            tx,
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
        return finish_generation_completion(
            tx,
            request,
            stored_result,
            CommandStatus::Completed,
            now,
        )
        .await;
    }
    finish_generation_completion(
        tx,
        request,
        stored_result,
        command_target_status(request.status),
        now,
    )
    .await
}

use super::worker::finish_completion as finish_generation_completion;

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
        .push(" FROM design_generation_jobs j WHERE project_id = ")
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
        if plan::for_view(record).is_some() {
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
#[allow(clippy::too_many_lines)]
pub(crate) async fn request_generation(
    write: &DesignWrite<'_>,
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
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let explicit_key = idempotency_key.map(str::trim);
    let request_fingerprint = generation_request_fingerprint(
        project_id,
        study_id,
        request,
        Some((actor.account_id, if_match)),
    )?;
    let (mut tx, mut inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    authorize_study_source(&mut tx, actor, &study).await?;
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
        let job = load_generation_job_in_tx(&mut tx, project_id, study_id, existing_job_id, true)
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
        let response = replay_generation(&mut tx, &study, &job, &mut inspection, now).await?;
        write.commit(tx, inspection).await?;
        return Ok(response);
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
        if generation_revision_matches(&existing, &study) {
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
            if let Some(problem) = plan_problem(&mut tx, &study, &existing, &mut inspection, now)
                .await
                .map_err(map_queue_error)?
            {
                if matches!(problem, plan::Problem::CaptureUnavailable) {
                    return Err(ApiError::not_found());
                }
                // This revision is still current. Do not silently replace a
                // broken plan or leave a paid command running after rejection.
                let mut existing = existing;
                if existing.state == CoreJobState::Running {
                    existing.command_id = binding::cancel(&mut tx, &existing, now)
                        .await
                        .map_err(map_queue_error)?;
                }
                problem
                    .reject(&mut tx, &existing, now)
                    .await
                    .map_err(map_queue_error)?;
                write.commit(tx, inspection).await?;
                return Err(conflict_error(
                    "The saved generation plan is invalid. Start a new generation.",
                ));
            }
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
            write.commit(tx, inspection).await?;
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
        write.state.config().agent_timeout_ms(),
        &mut inspection,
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
    write.commit(tx, inspection).await?;
    Ok(DesignGenerationResponse {
        job: view,
        study: study_view,
        replayed: false,
    })
}

/// Retries a retryable failed generation job by queueing it for supervisor dispatch.
#[allow(clippy::too_many_lines)]
pub(super) async fn retry_generation(
    write: &DesignWrite<'_>,
    study_id: Uuid,
    job_id: Uuid,
    request: &super::retry::RetryRequest,
) -> ApiResult<DesignGenerationResponse> {
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, mut inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
    authorize_study_source(&mut tx, actor, &study).await?;
    let mut job = load_generation_job_in_tx(&mut tx, project_id, study_id, job_id, true)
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
        let response = replay_generation(&mut tx, &study, &job, &mut inspection, now).await?;
        write.commit(tx, inspection).await?;
        return Ok(response);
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
    if !generation_revision_matches(&job, &study) {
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
        write.commit(tx, inspection).await?;
        return Err(conflict_error(
            "Generation job is stale for the current study revision.",
        ));
    }
    job.command_bound = binding::lock_admission(&mut tx, &job).await?;
    if let Some(problem) = plan_problem(&mut tx, &study, &job, &mut inspection, now)
        .await
        .map_err(map_queue_error)?
    {
        if matches!(problem, plan::Problem::CaptureUnavailable) {
            return Err(conflict_error(
                "Screenshot context changed. Start a new generation.",
            ));
        }
        problem
            .reject(&mut tx, &job, now)
            .await
            .map_err(map_queue_error)?;
        super::retry::complete(&mut tx, receipt, None).await?;
        write.commit(tx, inspection).await?;
        return Err(conflict_error(
            "The saved generation plan is invalid. Start a new generation.",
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
    write.commit(tx, inspection).await?;
    Ok(DesignGenerationResponse {
        job: view,
        study: study_view,
        replayed: false,
    })
}

/// Cancels a queued/running generation job and its active command.
#[allow(clippy::too_many_lines)]
pub(crate) async fn cancel_generation(
    write: &DesignWrite<'_>,
    study_id: Uuid,
    job_id: Uuid,
    expected_revision: Option<u64>,
    if_match: Option<u64>,
) -> ApiResult<DesignGenerationResponse> {
    let (actor, context, project_id) = (write.actor, write.context, write.project_id);
    let (mut tx, inspection, study) = write.study(study_id).await?;
    let now = write.state.auth().now();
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
    let command = binding::cancel(&mut tx, &job, now).await?;
    release_design_generation_reservations_in_tx(&mut tx, project_id, job.id, "cancelled", now)
        .await
        .map_err(QueueError::from)
        .map_err(map_queue_error)?;
    let message = sanitize_design_text("Design generation was cancelled by a human.", 1000);
    sqlx::query(
        "UPDATE design_generation_jobs SET state = 'cancelled', failure_class = 'infrastructure', \
         failure_code = 'cancelled', failure_message = $1, retryable = false, \
         finished_at = $2, updated_at = $2, command_id=$4 WHERE id = $3",
    )
    .bind(&message)
    .bind(now)
    .bind(job.id)
    .bind(command)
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
    settle_legacy_render(&mut tx, study_id, LegacyRender::Cancelled(&message), now)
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
            "command_id": command,
            "state": "cancelled",
        }),
    )
    .await?;
    write.commit(tx, inspection).await?;
    // A corrupt saved plan must not roll back an authorized cancellation or
    // its settlement. Let the client reload the study without returning any
    // unverified job fields.
    if plan::for_view(&updated_job).is_none() {
        return Err(conflict_error(
            "Generation was cancelled. Reload the study; the saved plan could not be verified.",
        ));
    }
    Ok(DesignGenerationResponse {
        job: generation_job_view(&updated_job)?,
        study: study_view,
        replayed: false,
    })
}
