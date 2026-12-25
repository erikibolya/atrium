//! Missing-artifact detection and idempotent preview rebuild orchestration (P4-07).
//!
//! Rebuild jobs reuse the existing `design.render` queue/worker/command pipeline through
//! `design_render_jobs` + `worker_commands` rows, but complete into the variant preview
//! references/provenance instead of creating design variants or mutating studies/decisions.
//! Immutable decisions, original jobs, original artifact rows and study history are never
//! rewritten.
//!
//! Only `ready`/`approved` variants in `variants_ready`/`approved` studies are eligible;
//! superseded/rejected variants and archived projects are never rebuilt (retention/deletion of
//! domain references is not resurrected). Attempts are capped at
//! [`PREVIEW_REBUILD_MAX_ATTEMPTS`]; infrastructure failures record a bounded exponential-style
//! backoff (`next_attempt_at`) in history while manual human retries remain possible up to the
//! cap. Missing source plans, invalid configs/limits and unavailable adapters become typed
//! terminal `unrecoverable` jobs without creating worker commands or fake artifacts.

use std::collections::{BTreeMap, BTreeSet};

use atrium_contracts::common::Metadata;
use atrium_contracts::design::{DesignRenderJobId, DesignRoundId};
use atrium_contracts::domain::FailureClass as WireFailureClass;
use atrium_contracts::ids::{
    AccountId, ArtifactId, CommandId, DesignStudyId, DesignVariantId, ProjectId, RenderRequestId,
    Sha256Hash,
};
use atrium_contracts::preview::{
    PREVIEW_REBUILD_MAX_ATTEMPTS, PreviewArtifactRef, PreviewArtifactRole, PreviewArtifactState,
    PreviewRebuildJobId, PreviewRebuildJobView, PreviewRebuildRequest, PreviewRebuildResponse,
    PreviewRebuildState, PreviewRebuildTrigger, PreviewRecoveryReport,
};
use atrium_contracts::renderer::{
    RENDERER_PROTOCOL_VERSION, RenderAction, RenderLimits, RenderProject, RenderRequest,
    RenderVariantRequest, RendererAdapter, Viewport,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{CommandError, DesignRenderCommandPayload, DesignRenderResult};
use atrium_core::design::{classify_render_failure, sanitize_design_text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, map_queue_error, record_audit_in_tx};
use crate::api::http::{
    archived_error, body_validation_failed, check_expected_revision, conflict_error,
    database_error, timestamp_from_datetime,
};
use crate::audit::{AuditActor, AuditOutcome, AuditRecord, AuditRepository};
use crate::auth::RequestContext;
use crate::design::artifacts::find_project_artifact_for_manifest;
use crate::design::model::{JOB_SELECT, RenderJobRecord, map_job_row};
use crate::design::service::SERVER_RENDER_CAPS;
use crate::design::worker::finish_completion;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::{
    CommandCompletionStatus, CompleteCommandRequest, CompletionOutcome, NewEvent, QueueActor,
    QueueError, append_event_in_tx,
};

use super::serving::{
    VARIANT_CONTEXT_SELECT, VariantPreviewContext, inspect_variant_gap,
    load_variant_preview_context, map_variant_context, variant_artifact_ids,
};

fn preview_ref_from_design_artifact(
    role: PreviewArtifactRole,
    record: &crate::design::artifacts::ArtifactRecord,
) -> PreviewArtifactRef {
    PreviewArtifactRef {
        role,
        artifact_id: ArtifactId::from_uuid(record.id),
        sha256: Sha256Hash::parse(&record.sha256).ok(),
        mime: Some(record.mime.clone()),
        size_bytes: Some(record.size_bytes),
    }
}

const REBUILD_SELECT: &str = concat!(
    "id, project_id, study_id, variant_id, round_id, design_render_job_id, command_id, state, ",
    "trigger, attempt, max_attempts, retryable, idempotency_key, request_hash, ",
    "actor_account_id, adapter, source_commit, source_ref, original_artifacts, ",
    "rebuilt_artifacts, content_hash_equivalent, provenance, attempt_history, failure_class, ",
    "failure_code, failure_message, next_attempt_at, created_by, created_at, updated_at, ",
    "started_at, finished_at"
);

const REBUILD_BACKOFF_BASE_SECONDS: i64 = 30;
const MAX_RECOVERY_SCAN_VARIANTS: i64 = 500;

/// Persisted preview rebuild job row.
#[derive(Debug, Clone)]
pub(crate) struct PreviewRebuildRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub study_id: Uuid,
    pub variant_id: Uuid,
    pub round_id: Option<Uuid>,
    pub design_render_job_id: Option<Uuid>,
    pub command_id: Option<Uuid>,
    pub state: PreviewRebuildState,
    pub trigger: PreviewRebuildTrigger,
    pub attempt: u32,
    pub max_attempts: u32,
    pub retryable: bool,
    pub idempotency_key: Option<String>,
    pub request_hash: String,
    pub actor_account_id: Option<Uuid>,
    pub adapter: RendererAdapter,
    pub source_commit: Option<String>,
    pub source_ref: Option<String>,
    pub original_artifacts: Vec<PreviewArtifactRef>,
    pub rebuilt_artifacts: Vec<PreviewArtifactRef>,
    pub content_hash_equivalent: Option<bool>,
    pub provenance: Metadata,
    pub attempt_history: Vec<Value>,
    pub failure_class: Option<WireFailureClass>,
    pub failure_code: Option<String>,
    pub failure_message: Option<String>,
    pub next_attempt_at: Option<OffsetDateTime>,
    pub created_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub started_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
}

fn parse_adapter(raw: &str) -> Result<RendererAdapter, QueueError> {
    serde_json::from_value(Value::String(raw.to_owned()))
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.adapter"))
}

fn adapter_name(adapter: RendererAdapter) -> &'static str {
    match adapter {
        RendererAdapter::StaticHtml => "static-html",
        RendererAdapter::PlaywrightWeb => "playwright-web",
        RendererAdapter::BlazorStatic => "blazor-static",
    }
}

fn parse_trigger(raw: &str) -> Result<PreviewRebuildTrigger, QueueError> {
    match raw {
        "manual" => Ok(PreviewRebuildTrigger::Manual),
        "recovery_scan" => Ok(PreviewRebuildTrigger::RecoveryScan),
        "handoff_pending_rebuild" => Ok(PreviewRebuildTrigger::HandoffPendingRebuild),
        _ => Err(QueueError::CorruptRow("preview_rebuild_job.trigger")),
    }
}

fn parse_failure_class(raw: Option<&str>) -> Result<Option<WireFailureClass>, QueueError> {
    match raw {
        None => Ok(None),
        Some("infrastructure") => Ok(Some(WireFailureClass::Infrastructure)),
        Some("task_attributable") => Ok(Some(WireFailureClass::TaskAttributable)),
        Some("review_rejection") => Ok(Some(WireFailureClass::ReviewRejection)),
        Some("configuration") => Ok(Some(WireFailureClass::Configuration)),
        Some(_) => Err(QueueError::CorruptRow("preview_rebuild_job.failure_class")),
    }
}

#[allow(clippy::too_many_lines)]
fn map_rebuild_row(row: &sqlx::postgres::PgRow) -> Result<PreviewRebuildRecord, QueueError> {
    let state_raw: String = row
        .try_get("state")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.state"))?;
    let state = PreviewRebuildState::parse(&state_raw)
        .ok_or(QueueError::CorruptRow("preview_rebuild_job.state"))?;
    let trigger_raw: String = row
        .try_get("trigger")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.trigger"))?;
    let trigger = parse_trigger(&trigger_raw)?;
    let adapter_raw: String = row
        .try_get("adapter")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.adapter"))?;
    let adapter = parse_adapter(&adapter_raw)?;
    let original_json: Json<Value> = row
        .try_get("original_artifacts")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.original_artifacts"))?;
    let original_artifacts: Vec<PreviewArtifactRef> = serde_json::from_value(original_json.0)
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.original_artifacts"))?;
    let rebuilt_json: Json<Value> = row
        .try_get("rebuilt_artifacts")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.rebuilt_artifacts"))?;
    let rebuilt_artifacts: Vec<PreviewArtifactRef> = serde_json::from_value(rebuilt_json.0)
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.rebuilt_artifacts"))?;
    let provenance_json: Json<Value> = row
        .try_get("provenance")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.provenance"))?;
    let Value::Object(provenance) = provenance_json.0 else {
        return Err(QueueError::CorruptRow("preview_rebuild_job.provenance"));
    };
    let history_json: Json<Value> = row
        .try_get("attempt_history")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.attempt_history"))?;
    let Value::Array(attempt_history) = history_json.0 else {
        return Err(QueueError::CorruptRow(
            "preview_rebuild_job.attempt_history",
        ));
    };
    let attempt_raw: i32 = row
        .try_get("attempt")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.attempt"))?;
    let max_raw: i32 = row
        .try_get("max_attempts")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.max_attempts"))?;
    let failure_class_raw: Option<String> = row
        .try_get("failure_class")
        .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.failure_class"))?;
    Ok(PreviewRebuildRecord {
        id: row
            .try_get("id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.id"))?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.project_id"))?,
        study_id: row
            .try_get("study_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.study_id"))?,
        variant_id: row
            .try_get("variant_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.variant_id"))?,
        round_id: row
            .try_get("round_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.round_id"))?,
        design_render_job_id: row
            .try_get("design_render_job_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.design_job"))?,
        command_id: row
            .try_get("command_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.command"))?,
        state,
        trigger,
        attempt: u32::try_from(attempt_raw).unwrap_or(0),
        max_attempts: u32::try_from(max_raw).unwrap_or(1),
        retryable: row
            .try_get("retryable")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.retryable"))?,
        idempotency_key: row
            .try_get("idempotency_key")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.idempotency_key"))?,
        request_hash: row
            .try_get("request_hash")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.request_hash"))?,
        actor_account_id: row
            .try_get("actor_account_id")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.actor"))?,
        adapter,
        source_commit: row
            .try_get("source_commit")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.source_commit"))?,
        source_ref: row
            .try_get("source_ref")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.source_ref"))?,
        original_artifacts,
        rebuilt_artifacts,
        content_hash_equivalent: row
            .try_get("content_hash_equivalent")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.hash_equivalent"))?,
        provenance,
        attempt_history,
        failure_class: parse_failure_class(failure_class_raw.as_deref())?,
        failure_code: row
            .try_get("failure_code")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.failure_code"))?,
        failure_message: row
            .try_get("failure_message")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.failure_message"))?,
        next_attempt_at: row
            .try_get("next_attempt_at")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.next_attempt_at"))?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.created_by"))?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.created_at"))?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.updated_at"))?,
        started_at: row
            .try_get("started_at")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.started_at"))?,
        finished_at: row
            .try_get("finished_at")
            .map_err(|_| QueueError::CorruptRow("preview_rebuild_job.finished_at"))?,
    })
}

fn map_rebuild_row_api(row: &sqlx::postgres::PgRow) -> ApiResult<PreviewRebuildRecord> {
    map_rebuild_row(row).map_err(|_| {
        tracing::error!("stored preview rebuild row is malformed");
        ApiError::internal_error()
    })
}

fn option_timestamp(
    value: Option<OffsetDateTime>,
) -> ApiResult<Option<atrium_contracts::time::Timestamp>> {
    value.map(timestamp_from_datetime).transpose()
}

/// Maps a persisted rebuild row to its additive wire view.
pub(crate) fn rebuild_job_view(record: &PreviewRebuildRecord) -> ApiResult<PreviewRebuildJobView> {
    Ok(PreviewRebuildJobView {
        id: PreviewRebuildJobId::from_uuid(record.id),
        project_id: ProjectId::from_uuid(record.project_id),
        study_id: DesignStudyId::from_uuid(record.study_id),
        variant_id: DesignVariantId::from_uuid(record.variant_id),
        round_id: record.round_id.map(DesignRoundId::from_uuid),
        state: record.state,
        trigger: record.trigger,
        attempt: record.attempt,
        max_attempts: record.max_attempts,
        retryable: record.retryable,
        design_render_job_id: record
            .design_render_job_id
            .map(DesignRenderJobId::from_uuid),
        command_id: record.command_id.map(CommandId::from_uuid),
        idempotency_key: record.idempotency_key.clone(),
        adapter: record.adapter,
        source_commit: record.source_commit.clone(),
        source_ref: record.source_ref.clone(),
        original_artifacts: record.original_artifacts.clone(),
        rebuilt_artifacts: record.rebuilt_artifacts.clone(),
        content_hash_equivalent: record.content_hash_equivalent,
        failure_code: record.failure_code.clone(),
        failure_class: record.failure_class,
        failure_message: record.failure_message.clone(),
        next_attempt_at: option_timestamp(record.next_attempt_at)?,
        provenance: record.provenance.clone(),
        created_by: record.created_by.map(AccountId::from_uuid),
        created_at: timestamp_from_datetime(record.created_at)?,
        updated_at: timestamp_from_datetime(record.updated_at)?,
        started_at: option_timestamp(record.started_at)?,
        finished_at: option_timestamp(record.finished_at)?,
    })
}

/// Loads the newest rebuild job view for a variant.
pub(crate) async fn latest_job_view(
    pool: &sqlx::PgPool,
    variant_id: Uuid,
) -> ApiResult<Option<PreviewRebuildJobView>> {
    let sql = format!(
        "SELECT {REBUILD_SELECT} FROM preview_rebuild_jobs \
         WHERE variant_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(variant_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref()
        .map(map_rebuild_row_api)
        .transpose()?
        .as_ref()
        .map(rebuild_job_view)
        .transpose()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn unix_millis(now: OffsetDateTime) -> i64 {
    i64::try_from(now.unix_timestamp_nanos() / 1_000_000).unwrap_or(0)
}

fn rebuild_request_hash(
    project_id: Uuid,
    variant_id: Uuid,
    account_id: Uuid,
    trigger: PreviewRebuildTrigger,
    request: &PreviewRebuildRequest,
) -> ApiResult<String> {
    let value = json!({
        "scope": "preview.rebuild.v1",
        "project_id": project_id,
        "variant_id": variant_id,
        "account_id": account_id,
        "trigger": trigger.as_str(),
        "expected_revision": request.expected_revision,
        "reason": request.reason,
    });
    let bytes = serde_json::to_vec(&value).map_err(|_| ApiError::internal_error())?;
    Ok(sha256_hex(&bytes))
}

async fn lock_project_status(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Option<String>> {
    let status: Option<String> =
        sqlx::query_scalar("SELECT status FROM projects WHERE id = $1 FOR SHARE")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    Ok(status)
}

async fn lock_variant_context_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    variant_id: Uuid,
) -> ApiResult<Option<VariantPreviewContext>> {
    let sql = format!(
        "SELECT {VARIANT_CONTEXT_SELECT} FROM design_variants v \
         JOIN design_studies s ON s.id = v.study_id \
         WHERE v.id = $1 AND s.project_id = $2 FOR UPDATE OF v, s"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(variant_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_variant_context).transpose()
}

async fn load_variant_context_for_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    variant_id: Uuid,
) -> ApiResult<Option<VariantPreviewContext>> {
    let sql = format!(
        "SELECT {VARIANT_CONTEXT_SELECT} FROM design_variants v \
         JOIN design_studies s ON s.id = v.study_id WHERE v.id = $1 FOR UPDATE OF v"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(variant_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_variant_context).transpose()
}

async fn load_original_render_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    ctx: &VariantPreviewContext,
) -> ApiResult<Option<RenderJobRecord>> {
    if let Some(job_id) = ctx.render_job_id {
        let sql = format!(
            "SELECT {JOB_SELECT} FROM design_render_jobs \
             WHERE id = $1 AND project_id = $2 AND study_id = $3"
        );
        if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(job_id)
            .bind(ctx.project_id)
            .bind(ctx.study_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        {
            return Ok(Some(map_job_row(&row)?));
        }
    }
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs \
         WHERE project_id = $1 AND study_id = $2 AND round_id = $3 AND state = 'succeeded' \
         ORDER BY created_at DESC, id DESC LIMIT 1"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(ctx.project_id)
        .bind(ctx.study_id)
        .bind(ctx.round_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_job_row).transpose()
}

async fn round_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    ctx: &VariantPreviewContext,
) -> ApiResult<(RendererAdapter, Option<String>, Option<String>)> {
    let row = sqlx::query(
        "SELECT adapter, source_commit, source_ref FROM design_rounds \
         WHERE id = $1 AND study_id = $2",
    )
    .bind(ctx.round_id)
    .bind(ctx.study_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok((RendererAdapter::StaticHtml, None, None));
    };
    let adapter_raw: String = row
        .try_get("adapter")
        .map_err(|_| ApiError::internal_error())?;
    let adapter: RendererAdapter = serde_json::from_value(Value::String(adapter_raw))
        .map_err(|_| ApiError::internal_error())?;
    Ok((
        adapter,
        row.try_get("source_commit")
            .map_err(|_| ApiError::internal_error())?,
        row.try_get("source_ref")
            .map_err(|_| ApiError::internal_error())?,
    ))
}

async fn original_artifact_refs_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    ctx: &VariantPreviewContext,
) -> ApiResult<Vec<PreviewArtifactRef>> {
    let mut refs = Vec::new();
    for (role, id) in variant_artifact_ids(ctx) {
        let row = sqlx::query(
            "SELECT sha256, mime, size_bytes FROM artifacts \
             WHERE id = $1 AND project_id = $2",
        )
        .bind(id)
        .bind(ctx.project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let (sha256, mime, size_bytes) = match row {
            Some(row) => {
                let sha_raw: String = row
                    .try_get("sha256")
                    .map_err(|_| ApiError::internal_error())?;
                let size_raw: i64 = row
                    .try_get("size_bytes")
                    .map_err(|_| ApiError::internal_error())?;
                (
                    Sha256Hash::parse(&sha_raw).ok(),
                    row.try_get("mime").ok(),
                    u64::try_from(size_raw).ok(),
                )
            }
            None => (None, None, None),
        };
        refs.push(PreviewArtifactRef {
            role,
            artifact_id: ArtifactId::from_uuid(id),
            sha256,
            mime,
            size_bytes,
        });
    }
    Ok(refs)
}

fn limits_within_server_caps(limits: &RenderLimits) -> bool {
    limits.wall_timeout_ms <= SERVER_RENDER_CAPS.wall_timeout_ms
        && limits.cpu_seconds <= SERVER_RENDER_CAPS.cpu_seconds
        && limits.memory_bytes <= SERVER_RENDER_CAPS.memory_bytes
        && limits.address_space_bytes <= SERVER_RENDER_CAPS.address_space_bytes
        && limits.max_artifacts <= SERVER_RENDER_CAPS.max_artifacts
        && limits.max_artifact_bytes <= SERVER_RENDER_CAPS.max_artifact_bytes
        && limits.max_total_artifact_bytes <= SERVER_RENDER_CAPS.max_total_artifact_bytes
        && limits.max_output_bytes <= SERVER_RENDER_CAPS.max_output_bytes
}

async fn adapter_worker_available_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    adapter: &str,
) -> ApiResult<bool> {
    let rows = sqlx::query(
        "SELECT capabilities FROM workers w WHERE w.revoked_at IS NULL AND NOT w.stale_build
        AND EXISTS (SELECT 1 FROM agent_tokens t JOIN agent_token_projects tp ON tp.token_id=t.id
          WHERE t.worker_id=w.id AND tp.project_id=$1 AND t.revoked_at IS NULL
            AND (t.expires_at IS NULL OR t.expires_at > now())
            AND ('worker:claim'=ANY(t.scopes) OR 'worker:*'=ANY(t.scopes))
            AND NOT EXISTS (SELECT 1 FROM agent_token_teams tt WHERE tt.token_id=t.id))",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for row in rows {
        let capabilities: Json<Value> = row
            .try_get("capabilities")
            .map_err(|_| ApiError::internal_error())?;
        let capabilities = capabilities.0;
        let has_kind = capabilities
            .get("command_kinds")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items
                    .iter()
                    .any(|item| item.as_str() == Some("design.render"))
            });
        let has_renderer = capabilities
            .get("renderers")
            .and_then(Value::as_array)
            .is_some_and(|items| {
                items.iter().any(|item| {
                    item.get("name").and_then(Value::as_str) == Some(adapter)
                        && item["protocol_versions"]
                            .as_array()
                            .is_some_and(|versions| {
                                versions.iter().any(|v| {
                                    v == atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION
                                })
                            })
                })
            });
        if has_kind && has_renderer {
            return Ok(true);
        }
    }
    Ok(false)
}

#[allow(clippy::too_many_arguments)]
async fn append_rebuild_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    project_id: Uuid,
    task_id: Option<Uuid>,
    worker_id: Option<Uuid>,
    actor: QueueActor,
    payload: Value,
    resource_kind: &str,
    resource_id: Uuid,
    resource_revision: Option<u64>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let event = NewEvent::new(event_type, Some(project_id), actor, payload, now)
        .with_links(task_id, None, worker_id)
        .with_resource(resource_kind, resource_id.to_string(), resource_revision);
    append_event_in_tx(tx, &event).await.map(|_| ())
}

#[allow(clippy::too_many_arguments)]
async fn record_rebuild_event_audit_api(
    tx: &mut Transaction<'_, Postgres>,
    context: Option<&RequestContext>,
    audit_actor: AuditActor,
    queue_actor: QueueActor,
    action: &str,
    project_id: Uuid,
    task_id: Option<Uuid>,
    worker_id: Option<Uuid>,
    resource_kind: &str,
    resource_id: Uuid,
    payload: Value,
    outcome: AuditOutcome,
    now: OffsetDateTime,
) -> ApiResult<()> {
    append_rebuild_event_in_tx(
        tx,
        action,
        project_id,
        task_id,
        worker_id,
        queue_actor,
        payload.clone(),
        resource_kind,
        resource_id,
        None,
        now,
    )
    .await
    .map_err(map_queue_error)?;
    let record = AuditRecord::custom(audit_actor, action)
        .with_outcome(outcome)
        .with_project_id(project_id)
        .with_target_ref(resource_kind, resource_id)
        .with_metadata(payload);
    if let Some(context) = context {
        record_audit_in_tx(tx, context, record).await?;
    } else {
        AuditRepository::record_in_tx(tx, &record)
            .await
            .map_err(|_| ApiError::internal_error())?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn mark_unrecoverable_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    record: &PreviewRebuildRecord,
    ctx: &VariantPreviewContext,
    code: &str,
    class_label: &str,
    message: &str,
    context: Option<&RequestContext>,
    audit_actor: AuditActor,
    queue_actor: QueueActor,
    now: OffsetDateTime,
) -> ApiResult<PreviewRebuildRecord> {
    let bounded = sanitize_design_text(message, 1000);
    let mut history = record.attempt_history.clone();
    history.push(json!({
        "attempt": record.attempt,
        "state": "unrecoverable",
        "failure_code": code,
        "failure_class": class_label,
        "retryable": false,
        "at_ms": unix_millis(now),
    }));
    let sql = format!(
        "UPDATE preview_rebuild_jobs SET state = 'unrecoverable', failure_class = $1, \
         failure_code = $2, failure_message = $3, retryable = false, next_attempt_at = NULL, \
         attempt_history = $4, finished_at = $5, updated_at = $5 \
         WHERE id = $6 RETURNING {REBUILD_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(class_label)
        .bind(code)
        .bind(&bounded)
        .bind(Json(Value::Array(history)))
        .bind(now)
        .bind(record.id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let updated = map_rebuild_row_api(&row)?;
    let payload = json!({
        "rebuild_job_id": record.id,
        "variant_id": record.variant_id,
        "study_id": record.study_id,
        "state": "unrecoverable",
        "failure_code": code,
        "failure_class": class_label,
        "retryable": false,
        "attempt": record.attempt,
        "max_attempts": record.max_attempts,
    });
    record_rebuild_event_audit_api(
        tx,
        context,
        audit_actor,
        queue_actor,
        "preview.rebuild.failed",
        record.project_id,
        ctx.task_id,
        None,
        "preview_rebuild_job",
        record.id,
        payload,
        AuditOutcome::Failure,
        now,
    )
    .await?;
    Ok(updated)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn dispatch_rebuild_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    record: &PreviewRebuildRecord,
    ctx: &VariantPreviewContext,
    original_job: Option<&RenderJobRecord>,
    created_by: Uuid,
    context: Option<&RequestContext>,
    audit_actor: AuditActor,
    queue_actor: QueueActor,
    now: OffsetDateTime,
) -> ApiResult<PreviewRebuildRecord> {
    if record.state != PreviewRebuildState::Queued {
        return Ok(record.clone());
    }
    let Some(job) = original_job else {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "source_unavailable",
            "infrastructure",
            "Original render plan is unavailable; the preview cannot be rebuilt.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    };
    if job.source_commit.is_none() && job.source_ref.is_none() {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "source_unavailable",
            "infrastructure",
            "Original render source commit/ref is unavailable.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    }
    let adapter = job.adapter;
    if !adapter_worker_available_in_tx(tx, record.project_id, adapter_name(adapter)).await? {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "renderer_unavailable",
            "infrastructure",
            "No active renderer worker advertises the required adapter.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    }
    let Ok(viewport) = serde_json::from_value::<Viewport>(ctx.viewport.clone()) else {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "config_invalid",
            "configuration",
            "Stored variant viewport metadata is invalid.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    };
    if !limits_within_server_caps(&job.limits) {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "config_invalid",
            "configuration",
            "Original render limits exceed server caps.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    }
    let output_prefix = if job.output_prefix.trim().is_empty() {
        format!("design/rebuild/{}", ctx.variant_id)
    } else {
        job.output_prefix.clone()
    };
    let request_id = Uuid::now_v7();
    let payload = DesignRenderCommandPayload {
        request_id: Some(RenderRequestId::from_uuid(request_id)),
        adapter,
        source_commit: job.source_commit.clone(),
        source_ref: job.source_ref.clone(),
        adapter_config: job.adapter_config.clone(),
        variants: vec![RenderVariantRequest {
            id: ctx.variant_key.clone(),
            name: ctx.name.clone(),
            viewport,
            route: ctx.route.clone(),
            theme: ctx.theme.clone(),
        }],
        limits: job.limits.clone(),
        output_prefix: output_prefix.clone(),
    };
    if payload.validate().is_err() {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "config_invalid",
            "configuration",
            "Original render plan configuration is no longer valid.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    }
    let active_study_job: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM design_render_jobs \
         WHERE study_id = $1 AND state IN ('queued', 'running'))",
    )
    .bind(ctx.study_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if active_study_job {
        // Another study render/rebuild holds the single active study slot; stay queued and let a
        // later request/completion dispatch this job.
        return Ok(record.clone());
    }
    let next_attempt = record.attempt.saturating_add(1);
    if next_attempt > record.max_attempts {
        return mark_unrecoverable_in_tx(
            tx,
            record,
            ctx,
            "attempts_exhausted",
            "infrastructure",
            "Rebuild attempt cap reached.",
            context,
            audit_actor,
            queue_actor,
            now,
        )
        .await;
    }
    let design_job_id = Uuid::now_v7();
    let command_id = Uuid::now_v7();
    let payload_value = serde_json::to_value(&payload).map_err(|_| ApiError::internal_error())?;
    let mut plan_payload = payload.clone();
    plan_payload.request_id = None;
    let plan_value = serde_json::to_value(&plan_payload).map_err(|_| ApiError::internal_error())?;
    let plan_hash =
        sha256_hex(&serde_json::to_vec(&plan_value).map_err(|_| ApiError::internal_error())?);
    let command_key = format!("preview.rebuild:{}:attempt:{next_attempt}", record.id);
    let variants_json =
        serde_json::to_value(&payload.variants).map_err(|_| ApiError::internal_error())?;
    let limits_json =
        serde_json::to_value(&payload.limits).map_err(|_| ApiError::internal_error())?;
    let insert_job_sql = "INSERT INTO design_render_jobs \
         (id, project_id, study_id, round_id, task_id, idempotency_key, plan_hash, request_id, \
          study_revision, adapter, adapter_config, source_commit, source_ref, variants, limits, \
          output_prefix, state, attempt, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, \
                 'queued', 0, $17, $18, $18)";
    let insert_result = sqlx::query(insert_job_sql)
        .bind(design_job_id)
        .bind(ctx.project_id)
        .bind(ctx.study_id)
        .bind(ctx.round_id)
        .bind(ctx.task_id)
        .bind(&command_key)
        .bind(&plan_hash)
        .bind(request_id)
        .bind(i64::try_from(ctx.study_revision).unwrap_or(i64::MAX))
        .bind(adapter_name(adapter))
        .bind(Json(Value::Object(payload.adapter_config.clone())))
        .bind(payload.source_commit.as_deref())
        .bind(payload.source_ref.as_deref())
        .bind(Json(variants_json))
        .bind(Json(limits_json))
        .bind(&output_prefix)
        .bind(created_by)
        .bind(now)
        .execute(tx.as_mut())
        .await;
    if let Err(error) = insert_result {
        if crate::queue::error::is_unique_violation(&error) {
            return Err(conflict_error(
                "A study render job is already active; retry the rebuild shortly.",
            ));
        }
        return Err(database_error(&error));
    }
    let insert_command_sql = "INSERT INTO worker_commands \
         (id, project_id, task_id, run_id, kind, status, idempotency_key, payload, priority, created_at, updated_at) \
         VALUES ($1, $2, $3, NULL, 'design.render', 'queued', $4, $5, 0, $6, $6)";
    if let Err(error) = sqlx::query(insert_command_sql)
        .bind(command_id)
        .bind(ctx.project_id)
        .bind(ctx.task_id)
        .bind(&command_key)
        .bind(Json(payload_value))
        .bind(now)
        .execute(tx.as_mut())
        .await
    {
        if crate::queue::error::is_unique_violation(&error) {
            return Err(conflict_error(
                "Rebuild command already exists for this attempt.",
            ));
        }
        return Err(database_error(&error));
    }
    sqlx::query("UPDATE design_render_jobs SET command_id = $1 WHERE id = $2")
        .bind(command_id)
        .bind(design_job_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let update_sql = format!(
        "UPDATE preview_rebuild_jobs SET state = 'queued', design_render_job_id = $1, \
         command_id = $2, attempt = $3, adapter = $4, source_commit = $5, source_ref = $6, \
         failure_class = NULL, failure_code = NULL, failure_message = NULL, retryable = false, \
         next_attempt_at = NULL, started_at = COALESCE(started_at, $7), finished_at = NULL, \
         updated_at = $7 WHERE id = $8 RETURNING {REBUILD_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(design_job_id)
        .bind(command_id)
        .bind(i32::try_from(next_attempt).unwrap_or(i32::MAX))
        .bind(adapter_name(adapter))
        .bind(payload.source_commit.as_deref())
        .bind(payload.source_ref.as_deref())
        .bind(now)
        .bind(record.id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let updated = map_rebuild_row_api(&row)?;
    let payload_event = json!({
        "rebuild_job_id": record.id,
        "variant_id": record.variant_id,
        "study_id": record.study_id,
        "design_render_job_id": design_job_id,
        "command_id": command_id,
        "attempt": next_attempt,
        "adapter": adapter_name(adapter),
    });
    record_rebuild_event_audit_api(
        tx,
        context,
        audit_actor,
        queue_actor,
        "preview.rebuild.dispatched",
        record.project_id,
        ctx.task_id,
        None,
        "preview_rebuild_job",
        record.id,
        payload_event,
        AuditOutcome::Success,
        now,
    )
    .await?;
    Ok(updated)
}

async fn record_requested_event_audit(
    tx: &mut Transaction<'_, Postgres>,
    context: &RequestContext,
    actor: &Actor<'_>,
    record: &PreviewRebuildRecord,
    task_id: Option<Uuid>,
    requeued: bool,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let payload = json!({
        "rebuild_job_id": record.id,
        "variant_id": record.variant_id,
        "study_id": record.study_id,
        "trigger": record.trigger.as_str(),
        "state": record.state.as_str(),
        "attempt": record.attempt,
        "max_attempts": record.max_attempts,
        "requeued": requeued,
    });
    record_rebuild_event_audit_api(
        tx,
        Some(context),
        actor.audit_actor(),
        actor.queue_actor(),
        "preview.rebuild.requested",
        record.project_id,
        task_id,
        None,
        "preview_rebuild_job",
        record.id,
        payload,
        AuditOutcome::Success,
        now,
    )
    .await
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn request_rebuild_internal(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    variant_id: Uuid,
    trigger: PreviewRebuildTrigger,
    request: &PreviewRebuildRequest,
    idempotency_key: Option<&str>,
    if_match: Option<u64>,
) -> ApiResult<PreviewRebuildResponse> {
    request.validate().map_err(body_validation_failed)?;
    if let Some(key) = idempotency_key
        && (key.trim().is_empty() || key.len() > 300)
    {
        return Err(body_validation_failed(vec![
            atrium_contracts::validation::ValidationIssue::header(
                "/Idempotency-Key",
                "too_long",
                "Idempotency-Key must be 1..=300 characters.",
            ),
        ]));
    }
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let Some(status) = lock_project_status(&mut tx, project_id).await? else {
        return Err(ApiError::not_found());
    };
    if status == "archived" {
        return Err(archived_error());
    }
    let ctx = lock_variant_context_in_tx(&mut tx, project_id, variant_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let request_hash =
        rebuild_request_hash(project_id, variant_id, actor.account_id, trigger, request)?;
    if let Some(key) = idempotency_key {
        let sql = format!(
            "SELECT {REBUILD_SELECT} FROM preview_rebuild_jobs \
             WHERE idempotency_key = $1 FOR UPDATE"
        );
        if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(key)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        {
            let existing = map_rebuild_row_api(&row)?;
            if existing.project_id != project_id
                || existing.variant_id != variant_id
                || existing.actor_account_id != Some(actor.account_id)
                || existing.request_hash != request_hash
                || existing.trigger != trigger
            {
                return Err(ApiError::new(
                    ErrorCode::IdempotencyConflict,
                    "Idempotency key was reused with a different rebuild request.",
                ));
            }
            let job = rebuild_job_view(&existing)?;
            tx.commit().await.map_err(|error| database_error(&error))?;
            return Ok(PreviewRebuildResponse {
                job,
                replayed: true,
            });
        }
    }
    check_expected_revision(request.expected_revision, if_match, ctx.study_revision)?;
    let variant_eligible = matches!(ctx.state.as_str(), "ready" | "approved");
    let study_eligible = matches!(ctx.study_state.as_str(), "variants_ready" | "approved");
    if !variant_eligible || !study_eligible {
        return Err(conflict_error(
            "Variant cannot be rebuilt in its current state.",
        ));
    }

    // A single active rebuild per variant (partial unique index backstop).
    let active_sql = format!(
        "SELECT {REBUILD_SELECT} FROM preview_rebuild_jobs \
         WHERE variant_id = $1 AND state IN ('queued', 'running') \
         ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(active_sql))
        .bind(variant_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
    {
        let existing = map_rebuild_row_api(&row)?;
        let existing = if existing.design_render_job_id.is_none() {
            let original_job = load_original_render_job_in_tx(&mut tx, &ctx).await?;
            dispatch_rebuild_job_in_tx(
                &mut tx,
                &existing,
                &ctx,
                original_job.as_ref(),
                existing.created_by.unwrap_or(actor.account_id),
                Some(context),
                actor.audit_actor(),
                actor.queue_actor(),
                now,
            )
            .await?
        } else {
            existing
        };
        let job = rebuild_job_view(&existing)?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        return Ok(PreviewRebuildResponse {
            job,
            replayed: true,
        });
    }

    // Reuse a failed retryable job (bounded attempt cap) or return terminal history.
    let latest_sql = format!(
        "SELECT {REBUILD_SELECT} FROM preview_rebuild_jobs \
         WHERE variant_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1 FOR UPDATE"
    );
    if let Some(row) = sqlx::query(sqlx::AssertSqlSafe(latest_sql))
        .bind(variant_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
    {
        let latest = map_rebuild_row_api(&row)?;
        match latest.state {
            PreviewRebuildState::Failed
                if latest.retryable && latest.attempt < latest.max_attempts =>
            {
                let backoff_active = trigger != PreviewRebuildTrigger::Manual
                    && latest
                        .next_attempt_at
                        .is_some_and(|next_attempt| next_attempt > now);
                if backoff_active {
                    let job = rebuild_job_view(&latest)?;
                    tx.commit().await.map_err(|error| database_error(&error))?;
                    return Ok(PreviewRebuildResponse {
                        job,
                        replayed: true,
                    });
                }
                let sql = format!(
                    "UPDATE preview_rebuild_jobs SET state = 'queued', trigger = $1, \
                     actor_account_id = $2, failure_class = NULL, failure_code = NULL, \
                     failure_message = NULL, retryable = false, next_attempt_at = NULL, \
                     finished_at = NULL, updated_at = $3 WHERE id = $4 RETURNING {REBUILD_SELECT}"
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(trigger.as_str())
                    .bind(actor.account_id)
                    .bind(now)
                    .bind(latest.id)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(|error| database_error(&error))?;
                let requeued = map_rebuild_row_api(&row)?;
                record_requested_event_audit(
                    &mut tx,
                    context,
                    actor,
                    &requeued,
                    ctx.task_id,
                    true,
                    now,
                )
                .await?;
                let original_job = load_original_render_job_in_tx(&mut tx, &ctx).await?;
                let dispatched = dispatch_rebuild_job_in_tx(
                    &mut tx,
                    &requeued,
                    &ctx,
                    original_job.as_ref(),
                    requeued.created_by.unwrap_or(actor.account_id),
                    Some(context),
                    actor.audit_actor(),
                    actor.queue_actor(),
                    now,
                )
                .await?;
                let job = rebuild_job_view(&dispatched)?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return Ok(PreviewRebuildResponse {
                    job,
                    replayed: false,
                });
            }
            PreviewRebuildState::Unrecoverable
            | PreviewRebuildState::Cancelled
            | PreviewRebuildState::Failed => {
                let job = rebuild_job_view(&latest)?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return Ok(PreviewRebuildResponse {
                    job,
                    replayed: true,
                });
            }
            PreviewRebuildState::Succeeded => {
                let gap = inspect_variant_gap(state, &ctx, now).await?;
                if !gap.missing {
                    let job = rebuild_job_view(&latest)?;
                    tx.commit().await.map_err(|error| database_error(&error))?;
                    return Ok(PreviewRebuildResponse {
                        job,
                        replayed: true,
                    });
                }
            }
            PreviewRebuildState::Queued | PreviewRebuildState::Running => {
                let job = rebuild_job_view(&latest)?;
                tx.commit().await.map_err(|error| database_error(&error))?;
                return Ok(PreviewRebuildResponse {
                    job,
                    replayed: true,
                });
            }
        }
    }

    let original_job = load_original_render_job_in_tx(&mut tx, &ctx).await?;
    let (round_adapter, round_source_commit, round_source_ref) =
        round_snapshot_in_tx(&mut tx, &ctx).await?;
    let adapter = original_job
        .as_ref()
        .map_or(round_adapter, |job| job.adapter);
    let source_commit = original_job
        .as_ref()
        .and_then(|job| job.source_commit.clone())
        .or(round_source_commit);
    let source_ref = original_job
        .as_ref()
        .and_then(|job| job.source_ref.clone())
        .or(round_source_ref);
    let original_artifacts = original_artifact_refs_in_tx(&mut tx, &ctx).await?;
    let job_id = Uuid::now_v7();
    let key = idempotency_key.map(str::to_owned);
    let original_json =
        serde_json::to_value(&original_artifacts).map_err(|_| ApiError::internal_error())?;
    let insert_sql = format!(
        "INSERT INTO preview_rebuild_jobs \
         (id, project_id, study_id, variant_id, round_id, state, trigger, attempt, max_attempts, \
          retryable, idempotency_key, request_hash, actor_account_id, adapter, source_commit, \
          source_ref, original_artifacts, created_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'queued', $6, 0, $7, false, $8, $9, $10, $11, $12, $13, \
                 $14, $15, $16, $16) RETURNING {REBUILD_SELECT}"
    );
    let insert_result = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(job_id)
        .bind(project_id)
        .bind(ctx.study_id)
        .bind(variant_id)
        .bind(ctx.round_id)
        .bind(trigger.as_str())
        .bind(i32::try_from(PREVIEW_REBUILD_MAX_ATTEMPTS).unwrap_or(i32::MAX))
        .bind(key.as_deref())
        .bind(&request_hash)
        .bind(actor.account_id)
        .bind(adapter_name(adapter))
        .bind(source_commit.as_deref())
        .bind(source_ref.as_deref())
        .bind(Json(original_json))
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await;
    let record = match insert_result {
        Ok(row) => map_rebuild_row_api(&row)?,
        Err(error) if crate::queue::error::is_unique_violation(&error) => {
            return Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "Rebuild request conflicts with an existing request.",
            ));
        }
        Err(error) => return Err(database_error(&error)),
    };
    record_requested_event_audit(&mut tx, context, actor, &record, ctx.task_id, false, now).await?;
    let dispatched = dispatch_rebuild_job_in_tx(
        &mut tx,
        &record,
        &ctx,
        original_job.as_ref(),
        actor.account_id,
        Some(context),
        actor.audit_actor(),
        actor.queue_actor(),
        now,
    )
    .await?;
    let job = rebuild_job_view(&dispatched)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(PreviewRebuildResponse {
        job,
        replayed: false,
    })
}

/// Handles `POST /api/v1/projects/{project_id}/design/variants/{variant_id}/rebuild`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn request_manual_rebuild(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    variant_id: Uuid,
    request: &PreviewRebuildRequest,
    idempotency_key: Option<&str>,
    if_match: Option<u64>,
) -> ApiResult<PreviewRebuildResponse> {
    request_rebuild_internal(
        state,
        actor,
        context,
        project_id,
        variant_id,
        PreviewRebuildTrigger::Manual,
        request,
        idempotency_key,
        if_match,
    )
    .await
}

async fn record_missing_detected(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    ctx: &VariantPreviewContext,
    primary_state: PreviewArtifactState,
    missing_count: usize,
) -> ApiResult<()> {
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let payload = json!({
        "variant_id": ctx.variant_id,
        "study_id": ctx.study_id,
        "state": primary_state.as_str(),
        "missing_artifacts": missing_count,
        "trigger": "recovery_scan",
    });
    record_rebuild_event_audit_api(
        &mut tx,
        Some(context),
        actor.audit_actor(),
        actor.queue_actor(),
        "preview.artifact.missing_detected",
        project_id,
        ctx.task_id,
        None,
        "design_variant",
        ctx.variant_id,
        payload,
        AuditOutcome::Failure,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))
}

/// Scans a project for missing variant artifacts and pending rebuild handoffs, enqueuing rebuilds.
#[allow(clippy::too_many_lines)]
pub(crate) async fn scan_project_recovery(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
) -> ApiResult<PreviewRecoveryReport> {
    let now = state.auth().now();
    {
        let mut conn = state
            .pool()
            .acquire()
            .await
            .map_err(|error| database_error(&error))?;
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(|error| database_error(&error))?;
        let Some(status) = status else {
            return Err(ApiError::not_found());
        };
        if status == "archived" {
            return Err(archived_error());
        }
    }
    let variant_rows = sqlx::query(
        "SELECT v.id FROM design_variants v \
         JOIN design_studies s ON s.id = v.study_id \
         WHERE s.project_id = $1 AND v.state IN ('ready', 'approved') \
           AND s.state IN ('variants_ready', 'approved') \
         ORDER BY s.created_at ASC, v.position ASC, v.id ASC LIMIT $2",
    )
    .bind(project_id)
    .bind(MAX_RECOVERY_SCAN_VARIANTS)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let handoff_rows = sqlx::query(
        "SELECT variant_id FROM design_handoffs \
         WHERE project_id = $1 AND pending_rebuild = true \
         ORDER BY created_at ASC, id ASC LIMIT $2",
    )
    .bind(project_id)
    .bind(MAX_RECOVERY_SCAN_VARIANTS)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let pending_handoffs = handoff_rows.len();
    let mut handoff_variants = BTreeSet::new();
    for row in &handoff_rows {
        let variant_id: Uuid = row
            .try_get("variant_id")
            .map_err(|_| ApiError::internal_error())?;
        handoff_variants.insert(variant_id);
    }
    let mut targets: BTreeMap<Uuid, PreviewRebuildTrigger> = BTreeMap::new();
    let mut scanned_variants = 0_u32;
    let mut missing_variants = 0_u32;
    for row in &variant_rows {
        let variant_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        scanned_variants = scanned_variants.saturating_add(1);
        let Some(ctx) = load_variant_preview_context(state.pool(), variant_id).await? else {
            continue;
        };
        let gap = inspect_variant_gap(state, &ctx, now).await?;
        if gap.missing {
            missing_variants = missing_variants.saturating_add(1);
            let missing_count = gap
                .artifacts
                .iter()
                .filter(|(_, _, state)| !state.is_available())
                .count();
            record_missing_detected(
                state,
                actor,
                context,
                project_id,
                &ctx,
                gap.primary_state,
                missing_count,
            )
            .await?;
            let trigger = if handoff_variants.contains(&variant_id) {
                PreviewRebuildTrigger::HandoffPendingRebuild
            } else {
                PreviewRebuildTrigger::RecoveryScan
            };
            targets.insert(variant_id, trigger);
        }
    }
    for variant_id in handoff_variants {
        if let Some(trigger) = targets.get_mut(&variant_id) {
            *trigger = PreviewRebuildTrigger::HandoffPendingRebuild;
        } else {
            // Handoff pending_rebuild even if the variant gap check did not flag it (for example
            // an earlier handoff snapshot referred to a missing role). Still request recovery.
            if let Some(ctx) = load_variant_preview_context(state.pool(), variant_id).await? {
                let gap = inspect_variant_gap(state, &ctx, now).await?;
                record_missing_detected(
                    state,
                    actor,
                    context,
                    project_id,
                    &ctx,
                    gap.primary_state,
                    gap.artifacts
                        .iter()
                        .filter(|(_, _, s)| !s.is_available())
                        .count(),
                )
                .await?;
            }
            targets.insert(variant_id, PreviewRebuildTrigger::HandoffPendingRebuild);
        }
    }
    let mut jobs = Vec::new();
    let request = PreviewRebuildRequest::default();
    for (variant_id, trigger) in targets {
        let response = request_rebuild_internal(
            state, actor, context, project_id, variant_id, trigger, &request, None, None,
        )
        .await?;
        jobs.push(response.job);
    }
    Ok(PreviewRecoveryReport {
        scanned_variants,
        missing_variants,
        pending_handoffs: u32::try_from(pending_handoffs).unwrap_or(u32::MAX),
        jobs,
    })
}

/// Locks the preview rebuild row linked to a design render job for the worker completion hook.
pub(crate) async fn lock_preview_rebuild_for_design_job(
    tx: &mut Transaction<'_, Postgres>,
    design_job_id: Uuid,
) -> Result<Option<PreviewRebuildRecord>, QueueError> {
    let sql = format!(
        "SELECT {REBUILD_SELECT} FROM preview_rebuild_jobs \
         WHERE design_render_job_id = $1 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(design_job_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(map_rebuild_row).transpose()
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn record_rebuild_failure_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &RenderJobRecord,
    rebuild: &PreviewRebuildRecord,
    raw_code: &str,
    proposed: Option<&str>,
    retryable: bool,
    message: &str,
    cancelled: bool,
    worker_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<PreviewRebuildRecord, QueueError> {
    let attempt = rebuild.attempt.max(1);
    let first = classify_render_failure(
        raw_code,
        proposed,
        retryable,
        0,
        rebuild.max_attempts,
        0,
        rebuild.max_attempts,
    );
    let infra_after = if first.class.is_infrastructure() {
        attempt
    } else {
        0
    };
    let task_after = if first.class.is_infrastructure() {
        0
    } else {
        attempt
    };
    let review = classify_render_failure(
        &first.error_code,
        Some(if first.class.is_infrastructure() {
            "infrastructure"
        } else {
            "task"
        }),
        retryable,
        infra_after,
        rebuild.max_attempts,
        task_after,
        rebuild.max_attempts,
    );
    let bounded_message = sanitize_design_text(message, 1000);
    let final_state = if cancelled {
        PreviewRebuildState::Cancelled
    } else if review.retry_allowed && attempt < rebuild.max_attempts {
        PreviewRebuildState::Failed
    } else {
        PreviewRebuildState::Unrecoverable
    };
    let failure_class_label = if cancelled {
        "infrastructure"
    } else {
        review.class.as_str()
    };
    let failure_code = if cancelled {
        "cancelled"
    } else {
        &review.error_code
    };
    let retry_allowed = !cancelled && final_state == PreviewRebuildState::Failed;
    let next_attempt_at = retry_allowed
        .then(|| now + Duration::seconds(REBUILD_BACKOFF_BASE_SECONDS * i64::from(attempt.max(1))));
    let finished_at = if final_state == PreviewRebuildState::Failed {
        None
    } else {
        Some(now)
    };
    // Update the rebuild-specific design_render_jobs row without touching study/round/variants.
    sqlx::query(
        "UPDATE design_render_jobs SET state = $1, failure_class = $2, failure_code = $3, \
         failure_message = $4, retryable = $5, infrastructure_attempts = $6, task_attempts = $7, \
         finished_at = $8, updated_at = $8 WHERE id = $9",
    )
    .bind(if cancelled { "cancelled" } else { "failed" })
    .bind(failure_class_label)
    .bind(failure_code)
    .bind(&bounded_message)
    .bind(retry_allowed)
    .bind(
        i32::try_from(if review.class.is_infrastructure() {
            attempt
        } else {
            job.infrastructure_attempts
        })
        .unwrap_or(i32::MAX),
    )
    .bind(
        i32::try_from(if review.class.is_infrastructure() {
            job.task_attempts
        } else {
            attempt
        })
        .unwrap_or(i32::MAX),
    )
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await?;
    let mut history = rebuild.attempt_history.clone();
    history.push(json!({
        "attempt": attempt,
        "state": final_state.as_str(),
        "failure_code": failure_code,
        "failure_class": failure_class_label,
        "retryable": retry_allowed,
        "at_ms": unix_millis(now),
    }));
    let sql = format!(
        "UPDATE preview_rebuild_jobs SET state = $1, failure_class = $2, failure_code = $3, \
         failure_message = $4, retryable = $5, next_attempt_at = $6, attempt_history = $7, \
         finished_at = $8, updated_at = $9 WHERE id = $10 RETURNING {REBUILD_SELECT}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(final_state.as_str())
        .bind(failure_class_label)
        .bind(failure_code)
        .bind(&bounded_message)
        .bind(retry_allowed)
        .bind(next_attempt_at)
        .bind(Json(Value::Array(history)))
        .bind(finished_at)
        .bind(now)
        .bind(rebuild.id)
        .fetch_one(tx.as_mut())
        .await?;
    let updated = map_rebuild_row(&row)?;
    let actor = worker_id.map_or(QueueActor::System, QueueActor::Worker);
    let audit_actor = worker_id.map_or_else(AuditActor::system, AuditActor::worker);
    let payload = json!({
        "rebuild_job_id": rebuild.id,
        "variant_id": rebuild.variant_id,
        "study_id": rebuild.study_id,
        "design_render_job_id": job.id,
        "state": final_state.as_str(),
        "failure_code": failure_code,
        "failure_class": failure_class_label,
        "retryable": retry_allowed,
        "attempt": attempt,
        "max_attempts": rebuild.max_attempts,
    });
    append_rebuild_event_in_tx(
        tx,
        "preview.rebuild.failed",
        rebuild.project_id,
        job.task_id,
        worker_id,
        actor,
        payload.clone(),
        "preview_rebuild_job",
        rebuild.id,
        None,
        now,
    )
    .await?;
    let record = AuditRecord::custom(audit_actor, "preview.rebuild.failed")
        .with_outcome(AuditOutcome::Failure)
        .with_project_id(rebuild.project_id)
        .with_target_ref("preview_rebuild_job", rebuild.id)
        .with_metadata(payload);
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map_err(|_| QueueError::Internal("preview rebuild failure audit"))?;
    Ok(updated)
}

fn render_request_for_job(job: &RenderJobRecord) -> RenderRequest {
    let source_commit = job
        .source_commit
        .clone()
        .or_else(|| job.source_ref.clone())
        .unwrap_or_default();
    RenderRequest {
        protocol_version: RENDERER_PROTOCOL_VERSION,
        request_id: RenderRequestId::from_uuid(job.request_id),
        action: RenderAction::Render,
        adapter: job.adapter,
        adapter_config: job.adapter_config.clone(),
        project: RenderProject {
            project_id: ProjectId::from_uuid(job.project_id),
            source_dir: ".".to_owned(),
            source_commit,
        },
        output_dir: "out".to_owned(),
        variants: job.variants.clone(),
        limits: job.limits.clone(),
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

/// Completes a rebuild `design.render` command inside the already-locked worker transaction.
#[allow(clippy::too_many_lines)]
pub(crate) async fn complete_rebuild_command_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    request: &CompleteCommandRequest,
    stored_result: Value,
    job: &RenderJobRecord,
    rebuild: &PreviewRebuildRecord,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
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
                        "Malformed render error.".to_owned(),
                    ),
                }
            }
            None => (
                "cancelled".to_owned(),
                Some("infrastructure"),
                false,
                "Render was cancelled.".to_owned(),
            ),
        };
        record_rebuild_failure_in_tx(
            tx,
            job,
            rebuild,
            &code,
            proposed,
            retryable,
            &message,
            cancelled,
            Some(request.worker_id),
            now,
        )
        .await?;
        return finish_completion(
            tx,
            request,
            stored_result,
            request.status.command_status(),
            now,
        )
        .await;
    }

    let result_value = request.result.clone().ok_or(QueueError::Validation(
        "Succeeded results require a result payload.",
    ))?;
    let render_result: DesignRenderResult = serde_json::from_value(result_value)
        .map_err(|_| QueueError::Validation("Malformed design.render result payload."))?;
    let render_request = render_request_for_job(job);
    if render_result
        .manifest
        .validate_against(&render_request)
        .is_err()
    {
        record_rebuild_failure_in_tx(
            tx,
            job,
            rebuild,
            "manifest_invalid",
            Some("infrastructure"),
            true,
            "Render manifest failed validation.",
            false,
            Some(request.worker_id),
            now,
        )
        .await?;
        return finish_completion(
            tx,
            request,
            stored_result,
            request.status.command_status(),
            now,
        )
        .await;
    }
    let manifest = &render_result.manifest;
    for artifact in &render_result.artifacts {
        if artifact.validate().is_err() {
            return Err(QueueError::Validation(
                "Render result contains an invalid artifact reference.",
            ));
        }
        let Some(manifest_artifact) = manifest
            .artifacts
            .iter()
            .find(|candidate| candidate.path == artifact.path)
        else {
            record_rebuild_failure_in_tx(
                tx,
                job,
                rebuild,
                "manifest_invalid",
                Some("infrastructure"),
                true,
                "Render result declared an artifact not present in the manifest.",
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            return finish_completion(
                tx,
                request,
                stored_result,
                request.status.command_status(),
                now,
            )
            .await;
        };
        if manifest_artifact.sha256 != artifact.sha256
            || manifest_artifact.size_bytes != artifact.size_bytes
            || !manifest_artifact.mime.eq_ignore_ascii_case(&artifact.mime)
        {
            record_rebuild_failure_in_tx(
                tx,
                job,
                rebuild,
                "hash_mismatch",
                Some("infrastructure"),
                true,
                "Render result artifact hash/size does not match the manifest.",
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            return finish_completion(
                tx,
                request,
                stored_result,
                request.status.command_status(),
                now,
            )
            .await;
        }
    }
    let mut resolved: BTreeMap<String, crate::design::artifacts::ArtifactRecord> = BTreeMap::new();
    for artifact in &manifest.artifacts {
        let mime = artifact.mime.to_ascii_lowercase();
        let found = find_project_artifact_for_manifest(
            tx,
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
            record_rebuild_failure_in_tx(
                tx,
                job,
                rebuild,
                "artifact_io_failed",
                Some("infrastructure"),
                true,
                "Render artifacts are missing from the project artifact store.",
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            return finish_completion(
                tx,
                request,
                stored_result,
                request.status.command_status(),
                now,
            )
            .await;
        }
    }
    let Some(ctx) = load_variant_context_for_job_in_tx(tx, rebuild.variant_id)
        .await
        .map_err(|_| QueueError::Internal("rebuild variant load failed"))?
    else {
        return Err(QueueError::Conflict("Preview rebuild variant is missing."));
    };
    if !matches!(ctx.state.as_str(), "ready" | "approved") {
        record_rebuild_failure_in_tx(
            tx,
            job,
            rebuild,
            "variant_state_changed",
            Some("task"),
            false,
            "Variant is no longer eligible for rebuild.",
            false,
            Some(request.worker_id),
            now,
        )
        .await?;
        return finish_completion(
            tx,
            request,
            stored_result,
            request.status.command_status(),
            now,
        )
        .await;
    }
    let Some(manifest_variant) = manifest
        .variants
        .iter()
        .find(|variant| variant.id == ctx.variant_key)
    else {
        record_rebuild_failure_in_tx(
            tx,
            job,
            rebuild,
            "manifest_invalid",
            Some("infrastructure"),
            true,
            "Render manifest did not include the requested variant.",
            false,
            Some(request.worker_id),
            now,
        )
        .await?;
        return finish_completion(
            tx,
            request,
            stored_result,
            request.status.command_status(),
            now,
        )
        .await;
    };
    let preview_record = resolved
        .get(&manifest_variant.preview_path)
        .ok_or(QueueError::Internal("preview resolution"))?;
    let screenshot_path = manifest_variant.screenshot_path.as_deref();
    let screenshot_record = match screenshot_path {
        Some(path) => Some(
            resolved
                .get(path)
                .ok_or(QueueError::Internal("screenshot resolution"))?,
        ),
        None => None,
    };
    let mut variant_artifacts: Vec<Value> = Vec::new();
    let mut rebuilt_artifacts: Vec<PreviewArtifactRef> = Vec::new();
    let mut seen_refs = BTreeSet::new();
    for path in &manifest_variant.artifact_paths {
        let Some(artifact_entry) = manifest
            .artifacts
            .iter()
            .find(|candidate| &candidate.path == path)
        else {
            continue;
        };
        let Some(record) = resolved.get(path) else {
            continue;
        };
        let (role_label, role) = if path == &manifest_variant.preview_path {
            ("preview", PreviewArtifactRole::Preview)
        } else if screenshot_path == Some(path.as_str()) {
            ("screenshot", PreviewArtifactRole::Screenshot)
        } else {
            ("asset", PreviewArtifactRole::Asset)
        };
        variant_artifacts.push(json!({
            "role": role_label,
            "path": path,
            "artifact_id": ArtifactId::from_uuid(record.id).to_string(),
            "sha256": record.sha256,
            "mime": record.mime,
            "size_bytes": record.size_bytes,
            "kind": record.kind,
            "manifest_kind": render_artifact_kind_label(artifact_entry.kind),
        }));
        if seen_refs.insert((role, record.id)) {
            rebuilt_artifacts.push(preview_ref_from_design_artifact(role, record));
        }
    }
    if !seen_refs.contains(&(PreviewArtifactRole::Preview, preview_record.id)) {
        variant_artifacts.push(json!({
            "role": "preview",
            "path": manifest_variant.preview_path,
            "artifact_id": ArtifactId::from_uuid(preview_record.id).to_string(),
            "sha256": preview_record.sha256,
            "mime": preview_record.mime,
            "size_bytes": preview_record.size_bytes,
            "kind": preview_record.kind,
            "manifest_kind": "preview_html",
        }));
        rebuilt_artifacts.push(preview_ref_from_design_artifact(
            PreviewArtifactRole::Preview,
            preview_record,
        ));
    }
    let content_hash_equivalent = {
        let mut all_comparable = !rebuilt_artifacts.is_empty();
        let mut all_equal = true;
        for rebuilt in &rebuilt_artifacts {
            match rebuild
                .original_artifacts
                .iter()
                .find(|original| original.role == rebuilt.role)
            {
                Some(original) => match (&original.sha256, &rebuilt.sha256) {
                    (Some(original_sha), Some(rebuilt_sha)) => {
                        if original_sha != rebuilt_sha {
                            all_equal = false;
                        }
                    }
                    _ => all_comparable = false,
                },
                None => all_comparable = false,
            }
        }
        all_comparable && all_equal
    };
    let hash_matches: Vec<Value> = rebuilt_artifacts
        .iter()
        .map(|rebuilt| {
            let original = rebuild
                .original_artifacts
                .iter()
                .find(|original| original.role == rebuilt.role);
            let equal = original
                .and_then(|value| value.sha256.as_ref())
                .zip(rebuilt.sha256.as_ref())
                .is_some_and(|(left, right)| left == right);
            json!({
                "role": rebuilt.role.as_str(),
                "original_artifact_id": original.map(|value| value.artifact_id.to_string()),
                "original_sha256": original.and_then(|value| value.sha256.as_ref()).map(Sha256Hash::to_string),
                "rebuilt_artifact_id": rebuilt.artifact_id.to_string(),
                "rebuilt_sha256": rebuilt.sha256.as_ref().map(Sha256Hash::to_string),
                "equal": equal,
            })
        })
        .collect();
    let old_preview_id = ctx.preview_artifact_id;
    let old_screenshot_id = ctx.screenshot_artifact_id;
    let provenance_value = json!({
        "rebuild_job_id": rebuild.id.to_string(),
        "design_render_job_id": job.id.to_string(),
        "command_id": job.command_id.map(|id| id.to_string()),
        "adapter": adapter_name(manifest.adapter.name),
        "adapter_version": manifest.adapter.version,
        "source_commit": job.source_commit,
        "source_ref": job.source_ref,
        "rebuilt_at_ms": unix_millis(now),
        "content_hash_equivalent": content_hash_equivalent,
        "hash_matches": hash_matches,
        "rebuilt_from": {
            "preview_artifact_id": old_preview_id.map(|id| id.to_string()),
            "screenshot_artifact_id": old_screenshot_id.map(|id| id.to_string()),
            "original_artifacts": rebuild.original_artifacts,
        },
    });
    let Value::Object(provenance) = provenance_value.clone() else {
        return Err(QueueError::Internal("provenance encoding"));
    };
    let mut metadata = ctx.metadata.clone();
    metadata.insert(
        "artifacts".to_owned(),
        Value::Array(variant_artifacts.clone()),
    );
    metadata.insert(
        "rebuilt_from".to_owned(),
        json!({
            "preview_artifact_id": old_preview_id.map(|id| id.to_string()),
            "screenshot_artifact_id": old_screenshot_id.map(|id| id.to_string()),
            "rebuild_job_id": rebuild.id.to_string(),
            "original_artifacts": rebuild.original_artifacts,
            "content_hash_equivalent": content_hash_equivalent,
        }),
    );
    metadata.insert("rebuild_provenance".to_owned(), provenance_value.clone());
    let manifest_value =
        serde_json::to_value(manifest).map_err(|_| QueueError::Internal("manifest encoding"))?;
    let new_preview_id = preview_record.id;
    let new_screenshot_id = screenshot_record
        .map(|record| record.id)
        .or(old_screenshot_id);
    let variant_row = sqlx::query(
        "UPDATE design_variants SET manifest = $1, preview_artifact_id = $2, \
         screenshot_artifact_id = $3, renderer_version = $4, metadata = $5, \
         revision = revision + 1, updated_at = $6 \
         WHERE id = $7 AND study_id = $8 RETURNING revision",
    )
    .bind(Json(manifest_value.clone()))
    .bind(new_preview_id)
    .bind(new_screenshot_id)
    .bind(&manifest.adapter.version)
    .bind(Json(Value::Object(metadata)))
    .bind(now)
    .bind(ctx.variant_id)
    .bind(ctx.study_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(variant_row) = variant_row else {
        return Err(QueueError::Conflict("Preview rebuild variant is missing."));
    };
    let variant_revision_raw: i64 = variant_row.try_get("revision")?;
    let variant_revision = u64::try_from(variant_revision_raw).ok();

    // Update implementation handoff references that were marked pending_rebuild.
    let handoff_rows = sqlx::query(
        "SELECT id FROM design_handoffs \
         WHERE project_id = $1 AND variant_id = $2 FOR UPDATE",
    )
    .bind(ctx.project_id)
    .bind(ctx.variant_id)
    .fetch_all(tx.as_mut())
    .await?;
    let mut handoff_ids = Vec::new();
    let mut handoff_pending_any = false;
    let rebuilt_roles: Vec<String> = rebuilt_artifacts
        .iter()
        .map(|artifact| artifact.role.as_str().to_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    for row in &handoff_rows {
        let handoff_id: Uuid = row.try_get("id")?;
        handoff_ids.push(handoff_id);
        if !rebuilt_roles.is_empty() {
            sqlx::query(
                "DELETE FROM design_handoff_references \
                 WHERE handoff_id = $1 AND role = ANY($2)",
            )
            .bind(handoff_id)
            .bind(&rebuilt_roles)
            .execute(tx.as_mut())
            .await?;
        }
        let mut ordinal = 0_i32;
        for artifact in &rebuilt_artifacts {
            let role = artifact.role.as_str();
            if !matches!(role, "preview" | "screenshot" | "manifest" | "asset") {
                continue;
            }
            sqlx::query(
                "INSERT INTO design_handoff_references \
                 (handoff_id, artifact_id, role, ordinal) VALUES ($1, $2, $3, $4) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(handoff_id)
            .bind(artifact.artifact_id.as_uuid())
            .bind(role)
            .bind(ordinal)
            .execute(tx.as_mut())
            .await?;
            ordinal = ordinal.saturating_add(1);
        }
        let pending: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS(SELECT 1 FROM design_handoff_references WHERE handoff_id = $1) \
             OR EXISTS(SELECT 1 FROM design_handoff_references r \
                       JOIN artifacts a ON a.id = r.artifact_id \
                       WHERE r.handoff_id = $1 \
                         AND (a.deleted_at IS NOT NULL OR a.purged_at IS NOT NULL))",
        )
        .bind(handoff_id)
        .fetch_one(tx.as_mut())
        .await?;
        handoff_pending_any |= pending;
        sqlx::query("UPDATE design_handoffs SET pending_rebuild = $1 WHERE id = $2")
            .bind(pending)
            .bind(handoff_id)
            .execute(tx.as_mut())
            .await?;
    }

    let mut history = rebuild.attempt_history.clone();
    history.push(json!({
        "attempt": rebuild.attempt,
        "state": "succeeded",
        "content_hash_equivalent": content_hash_equivalent,
        "rebuilt_artifact_count": rebuilt_artifacts.len(),
        "at_ms": unix_millis(now),
    }));
    let rebuilt_json = serde_json::to_value(&rebuilt_artifacts)
        .map_err(|_| QueueError::Internal("rebuilt artifact encoding"))?;
    let update_rebuild_sql = format!(
        "UPDATE preview_rebuild_jobs SET state = 'succeeded', rebuilt_artifacts = $1, \
         content_hash_equivalent = $2, provenance = $3, attempt_history = $4, \
         failure_class = NULL, failure_code = NULL, failure_message = NULL, retryable = false, \
         next_attempt_at = NULL, finished_at = $5, updated_at = $5 WHERE id = $6 \
         RETURNING {REBUILD_SELECT}"
    );
    let updated_row = sqlx::query(sqlx::AssertSqlSafe(update_rebuild_sql))
        .bind(Json(rebuilt_json))
        .bind(content_hash_equivalent)
        .bind(Json(Value::Object(provenance)))
        .bind(Json(Value::Array(history)))
        .bind(now)
        .bind(rebuild.id)
        .fetch_one(tx.as_mut())
        .await?;
    let _updated = map_rebuild_row(&updated_row)?;

    let mut warnings = manifest.warnings.clone();
    warnings.extend(render_result.warnings.clone());
    let adapter_versions: Vec<Value> = serde_json::to_value(&render_result.adapter_versions)
        .map_err(|_| QueueError::Internal("adapter versions encoding"))?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let artifact_refs: Vec<Value> = variant_artifacts
        .iter()
        .filter_map(|value| {
            let mut summary = value.as_object()?.clone();
            summary.insert(
                "variant_id".to_owned(),
                Value::String(ctx.variant_key.clone()),
            );
            Some(Value::Object(summary))
        })
        .collect();
    sqlx::query(
        "UPDATE design_render_jobs SET state = 'succeeded', result_manifest = $1, \
         warnings = $2, adapter_versions = $3, artifact_refs = $4, failure_class = NULL, \
         failure_code = NULL, failure_message = NULL, retryable = false, \
         finished_at = $5, updated_at = $5 WHERE id = $6",
    )
    .bind(Json(manifest_value))
    .bind(Json(
        serde_json::to_value(&warnings).map_err(|_| QueueError::Internal("warnings encoding"))?,
    ))
    .bind(Json(Value::Array(adapter_versions)))
    .bind(Json(Value::Array(artifact_refs)))
    .bind(now)
    .bind(job.id)
    .execute(tx.as_mut())
    .await?;
    let success_payload = json!({
        "rebuild_job_id": rebuild.id,
        "variant_id": ctx.variant_id,
        "study_id": ctx.study_id,
        "design_render_job_id": job.id,
        "command_id": job.command_id,
        "adapter": adapter_name(manifest.adapter.name),
        "adapter_version": manifest.adapter.version,
        "attempt": rebuild.attempt,
        "content_hash_equivalent": content_hash_equivalent,
        "rebuilt_artifacts": rebuilt_artifacts,
        "original_artifacts": rebuild.original_artifacts,
        "handoff_ids": handoff_ids,
        "handoff_pending_rebuild": handoff_pending_any,
        "variant_revision": variant_revision,
    });
    append_rebuild_event_in_tx(
        tx,
        "preview.rebuild.succeeded",
        ctx.project_id,
        ctx.task_id,
        Some(request.worker_id),
        QueueActor::Worker(request.worker_id),
        success_payload.clone(),
        "design_variant",
        ctx.variant_id,
        variant_revision,
        now,
    )
    .await?;
    let audit = AuditRecord::custom(
        AuditActor::worker(request.worker_id),
        "preview.rebuild.succeeded",
    )
    .with_outcome(AuditOutcome::Success)
    .with_project_id(ctx.project_id)
    .with_target_ref("preview_rebuild_job", rebuild.id)
    .with_metadata(success_payload);
    AuditRepository::record_in_tx(tx, &audit)
        .await
        .map_err(|_| QueueError::Internal("preview rebuild success audit"))?;

    finish_completion(
        tx,
        request,
        stored_result,
        request.status.command_status(),
        now,
    )
    .await
}

/// Recovers an expired rebuild `design.render` lease as an infrastructure failure without
/// mutating design study/round/variant/decision state.
pub(crate) async fn recover_expired_rebuild_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    job: &RenderJobRecord,
    rebuild: &PreviewRebuildRecord,
    stored_result: Value,
    worker_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    sqlx::query(
        "UPDATE worker_commands SET status = 'failed', result = $1, finished_at = $2, \
         updated_at = $2, lease_token_hash = NULL \
         WHERE id = $3 AND status IN ('claimed', 'running')",
    )
    .bind(Json(stored_result))
    .bind(now)
    .bind(command_id)
    .execute(tx.as_mut())
    .await?;
    record_rebuild_failure_in_tx(
        tx,
        job,
        rebuild,
        "lease_expired",
        Some("infrastructure"),
        true,
        "Render lease expired on the worker.",
        false,
        worker_id,
        now,
    )
    .await?;
    Ok(())
}
