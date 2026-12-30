//! Worker-protocol seams for `design.render` commands (P4-06).
//!
//! Render claims, result ingestion and recovery share credential checks,
//! renewals, event ordering and result replay with other queue commands.

use atrium_contracts::design::DesignRenderJobEventPayload;
use atrium_contracts::design::{DesignRenderJobId, DesignRoundId};
use atrium_contracts::events::DesignVariantReadyPayload;
use atrium_contracts::ids::{
    ArtifactId, CommandId, DesignStudyId, DesignVariantId, LeaseId, ProjectId, RenderRequestId,
    TaskId,
};
use atrium_contracts::renderer::{
    RENDERER_PROTOCOL_VERSION, RenderAction, RenderProject, RenderRequest, RendererAdapter,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{
    CommandEnvelope, CommandError, CommandPayload, DesignRenderResult, WORKER_PROTOCOL_VERSION,
};
use atrium_core::design::{
    MAX_RENDER_INFRA_ATTEMPTS, MAX_RENDER_TASK_ATTEMPTS, classify_render_failure,
    sanitize_design_text,
};
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{generate_session_token, hash_secret};
use crate::design::artifacts::{Inspection, resolve_manifest};
use crate::design::model::VARIANT_SELECT;
use crate::queue::claim::{ClaimAttempt, ClaimScan, ClaimTarget, WorkerSlot};
use crate::queue::delivery::{CommandLeaseRow, Kind};
use crate::queue::error::QueueError;
use crate::queue::model::{MAX_RESULT_BYTES, normalize_json_value, unix_millis};
use crate::queue::{
    CommandCompletionStatus, CommandStatus, CompleteCommandRequest, CompletionOutcome,
    DEFAULT_LEASE_TTL, NewEvent, QueueActor, append_event_in_tx,
    record_audit_in_tx as record_queue_audit_in_tx,
};
use crate::tokens::grant::{Check, Credential};

mod binding;
mod guard;
use binding::load_job_by_command;
pub(super) use binding::owned_render_command;
use guard::Target;
pub(super) use guard::manual_current;

/// Validate the complete wire response while a failed conversion can still
/// roll back the command, job, funding and audit.
pub(super) fn envelope(
    row: CommandLeaseRow,
    attempt: u32,
    lease_id: Uuid,
    lease_token: String,
    issued_at: OffsetDateTime,
    expires_at: OffsetDateTime,
    payload: CommandPayload,
) -> Result<CommandEnvelope, QueueError> {
    let timestamp = |value| {
        crate::api::http::timestamp_from_datetime(value)
            .map_err(|_| QueueError::Internal("invalid Design lease time"))
    };
    let command = CommandEnvelope {
        protocol_version: WORKER_PROTOCOL_VERSION,
        command_id: CommandId::from_uuid(row.id),
        idempotency_key: row.idempotency_key,
        attempt,
        kind: payload.kind(),
        lease_id: LeaseId::from_uuid(lease_id),
        lease_token,
        project_id: ProjectId::from_uuid(row.project_id),
        task_id: row.task_id.map(TaskId::from_uuid),
        run_id: None,
        issued_at: timestamp(issued_at)?,
        expires_at: timestamp(expires_at)?,
        payload,
    };
    command
        .validate()
        .map_err(|_| QueueError::Internal("invalid Design claim envelope"))?;
    Ok(command)
}

pub(super) async fn lock_study(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
) -> Result<Option<crate::design::model::StudyRecord>, QueueError> {
    let project_id: Option<Uuid> =
        sqlx::query_scalar("SELECT project_id FROM design_studies WHERE id=$1 FOR UPDATE")
            .bind(study_id)
            .fetch_optional(tx.as_mut())
            .await?;
    let Some(project_id) = project_id else {
        return Ok(None);
    };
    super::service::load_study(tx.as_mut(), project_id, study_id).await
}

pub(crate) async fn active_job(
    tx: &mut Transaction<'_, Postgres>,
    command: &CommandLeaseRow,
) -> Result<Uuid, QueueError> {
    let job = load_job_by_command(tx, command)
        .await?
        .ok_or(QueueError::LeaseLost)?;
    let rebuild = crate::preview::rebuild::lock_preview_rebuild_for_design_job(tx, &job).await?;
    if !guard::matches_command(command, &job, rebuild.as_ref()) {
        return Err(QueueError::LeaseLost);
    }
    Ok(job.id)
}

/// Both Design command kinds take the same worker lock as ordinary task claims.
/// Recheck the advertised kind and the live slot limit while holding that lock.
pub(super) async fn lock_design_worker(
    tx: &mut Transaction<'_, Postgres>,
    worker_id: Uuid,
    kind: &str,
    state: &AppState,
) -> Result<Option<WorkerSlot>, QueueError> {
    let Some(slot) = WorkerSlot::lock(
        tx,
        worker_id,
        state.auth().now(),
        &crate::queue::QueueConfig::for_server(state),
    )
    .await?
    .filter(|slot| !slot.stale_build && slot.supports(kind)) else {
        return Ok(None);
    };
    Ok(super::availability::build_permits_claim(
        tx,
        state.config().expected_platform(),
        worker_id,
        kind,
    )
    .await?
    .then_some(slot))
}

/// Claims the next queued `design.render` command when it outranks regular queue work.
/// Generation already had a separate chance to claim a compatible command.
pub(crate) async fn claim_design_render_if_next(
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
        || !kind_whitelist.iter().any(|kind| kind == "design.render")
    {
        return Ok(None);
    }
    ClaimScan::run(allowed_project_ids, |mut scan| async move {
        let result = claim_render_once(
            state,
            credential,
            allowed_project_ids,
            kind_whitelist,
            now,
            &mut scan,
        )
        .await;
        (scan, result)
    })
    .await
}

#[allow(clippy::too_many_lines)]
async fn claim_render_once(
    state: &AppState,
    credential: &Credential,
    allowed_project_ids: &[Uuid],
    kind_whitelist: &[String],
    now: OffsetDateTime,
    scan: &mut ClaimScan,
) -> Result<ClaimAttempt<CommandEnvelope>, QueueError> {
    let worker_id = credential.worker;
    let mut tx = state.pool().begin().await?;
    let Some(slot) = lock_design_worker(&mut tx, worker_id, "design.render", state).await? else {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    };
    let candidate_sql = concat!(
        "SELECT c.id, c.kind FROM worker_commands c ",
        "JOIN projects p ON p.id=c.project_id AND p.status='active' AND p.deleted_at IS NULL ",
        "LEFT JOIN design_render_jobs j ON j.command_id=c.id AND c.kind='design.render' ",
        "AND j.project_id=c.project_id AND j.state='queued' AND c.payload->>'request_id'=j.request_id::text ",
        "WHERE c.status = 'queued' ",
        "AND c.project_id = ANY($1) ",
        "AND c.kind = ANY($2) AND c.kind <> 'design.generate' ",
        // Filter before LIMIT so an incompatible adapter cannot block another job.
        "AND (c.kind <> 'design.render' OR j.id IS NULL OR ($3::jsonb->'renderers') @> ",
        "jsonb_build_array(jsonb_build_object('name',j.adapter,",
        "'protocol_versions',jsonb_build_array($4::bigint)))) ",
        "AND c.id <> ALL($6::uuid[]) ",
        "AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=c.project_id AND ps.enabled ",
        " AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$5)) ",
        "AND NOT EXISTS (SELECT 1 FROM project_loops pl WHERE pl.project_id = c.project_id ",
        " AND (pl.state <> 'active' OR pl.only_task_id IS NOT NULL OR pl.only_generation_job_id IS NOT NULL ",
        " OR pl.deadline_at <= $5)) ",
        "ORDER BY c.priority DESC, c.created_at ASC, c.id ASC ",
        "FOR UPDATE OF c SKIP LOCKED FOR SHARE OF p SKIP LOCKED LIMIT 1"
    );
    let candidate = sqlx::query(sqlx::AssertSqlSafe(candidate_sql))
        .bind(allowed_project_ids)
        .bind(kind_whitelist)
        .bind(&slot.capabilities)
        .bind(i64::from(
            atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION,
        ))
        .bind(now)
        .bind(scan.examined())
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(candidate) = candidate else {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    };
    let command_id: Uuid = candidate.try_get("id")?;
    let candidate_kind: String = candidate.try_get("kind")?;
    if candidate_kind != "design.render" {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Empty);
    }
    scan.selected(&mut tx, command_id).await?;
    let row = CommandLeaseRow::lock(&mut tx, command_id, DEFAULT_LEASE_TTL).await?;
    if row.kind != Kind::Render
        || row.status != CommandStatus::Queued
        || !ClaimTarget::Render
            .authorized(&mut tx, credential, row.project_id, Check::Observe)
            .await?
        || !crate::queue::tx::loop_permits_claim_in_tx(
            &mut tx,
            row.project_id,
            None,
            credential.now(),
        )
        .await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    let Some(job) = load_job_by_command(&mut tx, &row).await? else {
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
    let study = lock_study(&mut tx, job.study_id)
        .await?
        .ok_or(QueueError::CorruptRow("design_study"))?;
    let mut inspection = Inspection::locked(Some(state.artifact_store()));
    match guard::validate(&mut tx, &row, &job, &study, &mut inspection, now).await? {
        Target::Rejected(_) => {
            sqlx::query(
                "UPDATE worker_commands SET status='cancelled',finished_at=$2,updated_at=$2
                WHERE id=$1 AND status='queued'",
            )
            .bind(command_id)
            .bind(now)
            .execute(tx.as_mut())
            .await?;
            if crate::queue::evidence::Guard::all_available(inspection.admission.as_slice(), || {
                credential.now()
            })
            .await?
            {
                tx.commit().await?;
            } else {
                tx.rollback().await?;
            }
            return Ok(ClaimAttempt::Stale);
        }
        Target::Rebuild(rebuild) => {
            sqlx::query(
                "UPDATE preview_rebuild_jobs SET state='running',updated_at=$2 WHERE id=$1",
            )
            .bind(rebuild.id)
            .bind(now)
            .execute(tx.as_mut())
            .await?;
        }
        Target::Manual => {}
    }
    let payload = job
        .payload
        .ok_or(QueueError::CorruptRow("design.render payload"))?;
    let lease_id = Uuid::now_v7();
    let lease_token = generate_session_token()?;
    let lease_token_hash = hash_secret(&lease_token);
    let lease_expires_at = now
        .checked_add(DEFAULT_LEASE_TTL)
        .ok_or(QueueError::Internal("lease expiry"))?;
    // A retry gets a fresh command row, but its queued job already carries
    // the next attempt number. The first claim starts at one.
    let attempt = job.attempt.max(1);
    let updated = sqlx::query(
        "UPDATE worker_commands SET status = 'running', worker_id = $1, lease_id = $2, \
         lease_token_hash = $3, lease_expires_at = $4, claimed_at = $5, started_at = $5, \
         attempt = $7, updated_at = $5 \
         WHERE id = $6 AND status = 'queued'",
    )
    .bind(worker_id)
    .bind(lease_id)
    .bind(&lease_token_hash)
    .bind(lease_expires_at)
    .bind(now)
    .bind(command_id)
    .bind(i32::try_from(attempt).unwrap_or(i32::MAX))
    .execute(tx.as_mut())
    .await?;
    if updated.rows_affected() != 1 {
        return Err(QueueError::Conflict(
            "Design render command could not be claimed.",
        ));
    }
    sqlx::query(
        "UPDATE design_render_jobs SET state = 'running', attempt = $1, started_at = $2, \
         updated_at = $2 WHERE id = $3 AND state = 'queued'",
    )
    .bind(i32::try_from(attempt).unwrap_or(i32::MAX))
    .bind(now)
    .bind(job.id)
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
            "kind": "design.render",
            "attempt": attempt,
            "design_render_job_id": job.id,
            "study_id": job.study_id,
            "round_id": job.round_id,
        }),
    )
    .await?;
    let event = NewEvent::new(
        "design.round_render_started",
        Some(job.project_id),
        QueueActor::Worker(worker_id),
        json!({
            "job_id": job.id,
            "study_id": job.study_id,
            "round_id": job.round_id,
            "command_id": command_id,
            "worker_id": worker_id,
            "attempt": attempt,
        }),
        now,
    )
    .with_links(row.task_id, None, Some(worker_id))
    .with_resource("design_render_job", job.id.to_string(), None);
    append_event_in_tx(&mut tx, &event).await?;
    let command = envelope(
        row,
        attempt,
        lease_id,
        lease_token,
        now,
        lease_expires_at,
        CommandPayload::DesignRender(payload),
    )?;
    if !inspection.available().await?
        || !ClaimTarget::Render
            .permitted(
                &mut tx,
                &slot,
                Some(credential),
                job.project_id,
                now,
                inspection.limit(lease_expires_at),
            )
            .await?
    {
        tx.rollback().await?;
        return Ok(ClaimAttempt::Stale);
    }
    tx.commit().await?;
    Ok(ClaimAttempt::Claimed(Box::new(command)))
}

/// The queue locked the expired command. Reconcile this render and
/// its rebuild or study within the command's recovery savepoint.
pub(crate) async fn expire_render_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
    store: Option<&crate::artifacts::ArtifactStore>,
    now: OffsetDateTime,
) -> Result<Vec<crate::queue::evidence::Guard>, QueueError> {
    let row = CommandLeaseRow::lock(tx, command_id, DEFAULT_LEASE_TTL).await?;
    let Some(job) = load_job_by_command(tx, &row).await? else {
        sqlx::query(
            "UPDATE worker_commands SET status = 'failed', finished_at = $1, updated_at = $1, \
                     lease_token_hash = NULL WHERE id = $2 AND status IN ('claimed', 'running')",
        )
        .bind(now)
        .bind(command_id)
        .execute(tx.as_mut())
        .await?;
        return Ok(Vec::new());
    };
    let stored = json!({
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
            "message": "Render lease expired on the worker.",
            "details": {},
        },
        "usage": null,
        "artifacts": [],
    });
    let stored = normalize_json_value(&stored, MAX_RESULT_BYTES)?;
    let study = lock_study(tx, job.study_id)
        .await?
        .ok_or(QueueError::CorruptRow("design_study"))?;
    let mut inspection = Inspection::locked(store);
    let status = match guard::validate(tx, &row, &job, &study, &mut inspection, now).await? {
        Target::Rejected(status) => status,
        Target::Rebuild(rebuild) => {
            crate::preview::rebuild::record_rebuild_failure_in_tx(
                tx,
                &mut inspection,
                &job,
                &rebuild,
                "lease_expired",
                Some("infrastructure"),
                true,
                "Render lease expired on the worker.",
                false,
                row.worker_id,
                now,
            )
            .await?;
            CommandStatus::Failed
        }
        Target::Manual => {
            fail_job_in_tx(
                tx,
                &job,
                &study,
                "lease_expired",
                Some("infrastructure"),
                true,
                "Render lease expired on the worker.",
                Failure::Execution,
                None,
                now,
            )
            .await?;
            CommandStatus::Failed
        }
    };
    sqlx::query(
        "UPDATE worker_commands SET status = $4, result = $1, finished_at = $2, \
                 updated_at = $2, lease_token_hash = NULL \
                 WHERE id = $3 AND status IN ('claimed', 'running')",
    )
    .bind(Json(stored))
    .bind(now)
    .bind(command_id)
    .bind(status.as_str())
    .execute(tx.as_mut())
    .await?;
    Ok(inspection.into_guards().collect())
}

pub(crate) fn render_artifact_kind_label(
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

pub(crate) fn render_request_for_job(
    job: &crate::design::model::RenderJobRecord,
) -> Result<RenderRequest, QueueError> {
    let plan = job
        .payload
        .as_ref()
        .ok_or(QueueError::CorruptRow("design.render plan"))?;
    let source_commit = job
        .source_commit
        .clone()
        .or_else(|| job.source_ref.clone())
        .unwrap_or_default();
    Ok(RenderRequest {
        protocol_version: RENDERER_PROTOCOL_VERSION,
        request_id: RenderRequestId::from_uuid(job.request_id),
        action: RenderAction::Render,
        adapter: job.adapter,
        adapter_config: plan.adapter_config.clone(),
        project: RenderProject {
            project_id: ProjectId::from_uuid(job.project_id),
            source_dir: ".".to_owned(),
            source_commit,
        },
        output_dir: "out".to_owned(),
        variants: plan.variants.clone(),
        limits: plan.limits.clone(),
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Failure {
    Execution,
    Cancelled,
    Superseded,
    InvalidPlan,
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(super) async fn fail_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &crate::design::model::RenderJobRecord,
    study: &crate::design::model::StudyRecord,
    raw_code: &str,
    proposed_classification: Option<&str>,
    retryable: bool,
    message: &str,
    failure: Failure,
    actor_worker: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let first = classify_render_failure(
        raw_code,
        proposed_classification,
        retryable,
        0,
        MAX_RENDER_INFRA_ATTEMPTS,
        0,
        MAX_RENDER_TASK_ATTEMPTS,
    );
    let cancelled = matches!(failure, Failure::Cancelled | Failure::Superseded);
    let infra_attempts = if failure == Failure::Execution && first.class.is_infrastructure() {
        job.infrastructure_attempts.saturating_add(1)
    } else {
        job.infrastructure_attempts
    };
    let task_attempts = if failure != Failure::Execution || first.class.is_infrastructure() {
        job.task_attempts
    } else {
        job.task_attempts.saturating_add(1)
    };
    let review = classify_render_failure(
        &first.error_code,
        Some(if first.class.is_infrastructure() {
            "infrastructure"
        } else {
            "task"
        }),
        retryable,
        infra_attempts,
        MAX_RENDER_INFRA_ATTEMPTS,
        task_attempts,
        MAX_RENDER_TASK_ATTEMPTS,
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
        &review.error_code
    };
    let failure_message = if message.trim().is_empty() {
        if cancelled {
            "Render was cancelled.".to_owned()
        } else {
            "Render failed.".to_owned()
        }
    } else {
        bounded
    };
    let retry_allowed = failure == Failure::Execution && review.retry_allowed;
    sqlx::query(
        "UPDATE design_render_jobs SET state = $1, failure_class = $2, failure_code = $3, \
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
    if failure != Failure::Superseded {
        sqlx::query(
        "UPDATE design_rounds SET state = 'failed', updated_at = $1 WHERE id = $2 AND study_id = $3",
    )
    .bind(now)
    .bind(job.round_id)
    .bind(job.study_id)
    .execute(tx.as_mut())
    .await?;
        sqlx::query(
            "UPDATE design_studies SET state = 'brief_approved', status = 'brief_ready', \
         selected_variant_id = NULL, revision = revision + 1, updated_at = $1 WHERE id = $2",
        )
        .bind(now)
        .bind(job.study_id)
        .execute(tx.as_mut())
        .await?;
        sqlx::query("DELETE FROM design_variants WHERE round_id = $1 AND state = 'pending'")
            .bind(job.round_id)
            .execute(tx.as_mut())
            .await?;
    }
    let actor = actor_worker.map_or(QueueActor::System, QueueActor::Worker);
    let event_payload = serde_json::to_value(DesignRenderJobEventPayload {
        job_id: DesignRenderJobId::from_uuid(job.id),
        study_id: DesignStudyId::from_uuid(job.study_id),
        round_id: DesignRoundId::from_uuid(job.round_id),
        command_id: job.command_id.map(CommandId::from_uuid),
        state: if cancelled {
            atrium_contracts::design::DesignRenderJobState::Cancelled
        } else {
            atrium_contracts::design::DesignRenderJobState::Failed
        },
        failure_code: Some(failure_code.to_owned()),
        failure_class: Some(failure_class.to_owned()),
    })
    .map_err(|_| QueueError::Internal("render event encoding"))?;
    let event = NewEvent::new(
        "design.round_failed",
        Some(job.project_id),
        actor,
        event_payload,
        now,
    )
    .with_links(job.task_id, None, actor_worker)
    .with_resource("design_render_job", job.id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    record_queue_audit_in_tx(
        tx,
        actor,
        if cancelled {
            "design.render.cancelled"
        } else {
            "design.render.failed"
        },
        Some(job.project_id),
        "design_render_job",
        job.id,
        json!({
            "job_id": job.id,
            "study_id": job.study_id,
            "round_id": job.round_id,
            "command_id": job.command_id,
            "failure_code": failure_code,
            "failure_class": failure_class,
            "retryable": retry_allowed,
            "infrastructure_attempts": infra_attempts,
            "task_attempts": task_attempts,
            "study_state": study.state.as_str(),
        }),
    )
    .await?;
    Ok(())
}

/// Apply a proven render result inside the queue's delivery savepoint.
#[allow(clippy::too_many_lines, clippy::nonminimal_bool)]
pub(crate) async fn complete_render_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    inspection: &mut Inspection<'_>,
    row: &CommandLeaseRow,
    request: &CompleteCommandRequest,
    stored_result: Value,
    now: OffsetDateTime,
) -> Result<CompletionOutcome, QueueError> {
    let job = load_job_by_command(tx, row)
        .await?
        .ok_or(QueueError::LeaseLost)?;
    let Some(study) = lock_study(tx, job.study_id).await? else {
        return Err(QueueError::Conflict("Render study is missing."));
    };
    match guard::validate(tx, row, &job, &study, inspection, now).await? {
        Target::Rejected(status) => {
            return finish_completion(tx, request, stored_result, status, now).await;
        }
        Target::Rebuild(rebuild) => {
            return crate::preview::rebuild::complete_rebuild_command_in_tx(
                tx,
                inspection,
                request,
                stored_result,
                &job,
                &rebuild,
                now,
            )
            .await;
        }
        Target::Manual => {}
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
        fail_job_in_tx(
            tx,
            &job,
            &study,
            &code,
            proposed,
            retryable,
            &message,
            if cancelled {
                Failure::Cancelled
            } else {
                Failure::Execution
            },
            Some(request.worker_id),
            now,
        )
        .await?;
    } else {
        let result_value = request.result.clone().ok_or(QueueError::Validation(
            "Succeeded results require a result payload.",
        ))?;
        let render_result: DesignRenderResult = serde_json::from_value(result_value)
            .map_err(|_| QueueError::Validation("Malformed design.render result payload."))?;
        let render_request = render_request_for_job(&job)?;
        if render_result
            .manifest
            .validate_against(&render_request)
            .is_err()
        {
            return Err(QueueError::Validation("Render manifest failed validation."));
        }
        let manifest = &render_result.manifest;
        let manifest_value = serde_json::to_value(manifest)
            .map_err(|_| QueueError::Internal("manifest encoding"))?;
        let manifest_bytes = serde_json::to_vec(&manifest_value)
            .map_err(|_| QueueError::Internal("manifest encoding"))?;
        if manifest_bytes.len() > 131_072 {
            return Err(QueueError::Validation(
                "Render manifest exceeds metadata size cap.",
            ));
        }
        // Validate declared worker artifacts against manifest entries and relative paths.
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
                fail_job_in_tx(
                    tx,
                    &job,
                    &study,
                    "manifest_invalid",
                    Some("infrastructure"),
                    true,
                    "Render result declared an artifact not present in the manifest.",
                    Failure::Execution,
                    Some(request.worker_id),
                    now,
                )
                .await?;
                return finish_completion(tx, request, stored_result, CommandStatus::Failed, now)
                    .await;
            };
            if manifest_artifact.sha256 != artifact.sha256
                || manifest_artifact.size_bytes != artifact.size_bytes
                || !manifest_artifact.mime.eq_ignore_ascii_case(&artifact.mime)
            {
                fail_job_in_tx(
                    tx,
                    &job,
                    &study,
                    "hash_mismatch",
                    Some("infrastructure"),
                    true,
                    "Render result artifact hash/size does not match the manifest.",
                    Failure::Execution,
                    Some(request.worker_id),
                    now,
                )
                .await?;
                return finish_completion(tx, request, stored_result, CommandStatus::Failed, now)
                    .await;
            }
        }

        let Some(resolved) =
            resolve_manifest(tx, inspection, job.project_id, request, manifest, now).await?
        else {
            fail_job_in_tx(
                tx,
                &job,
                &study,
                "artifact_io_failed",
                Some("infrastructure"),
                true,
                "Render artifacts are missing from the project artifact store.",
                Failure::Execution,
                Some(request.worker_id),
                now,
            )
            .await?;
            return finish_completion(tx, request, stored_result, CommandStatus::Failed, now).await;
        };

        let adapter_version = manifest.adapter.version.clone();
        let mut all_artifact_refs: Vec<Value> = Vec::new();
        let mut variants_created: Vec<(Uuid, String)> = Vec::new();
        for (position, manifest_variant) in manifest.variants.iter().enumerate() {
            let requested = render_request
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
                        "artifact_id": ArtifactId::from_uuid(record.id).to_string(),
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
                serde_json::to_value(&render_result.adapter_versions)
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
            let variant_id = Uuid::now_v7();
            let insert_variant = format!(
                "INSERT INTO design_variants \
                 (id, study_id, round_id, render_job_id, variant_key, name, viewport, route, theme, \
                  position, status, state, manifest, renderer_adapter, renderer_version, \
                  preview_artifact_id, screenshot_artifact_id, warnings, metadata, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'ready', 'ready', $11, $12, $13, \
                         $14, $15, $16, $17, $18, $18) \
                 RETURNING {VARIANT_SELECT}"
            );
            let adapter_name = match manifest.adapter.name {
                RendererAdapter::StaticHtml => "static-html",
                RendererAdapter::PlaywrightWeb => "playwright-web",
                RendererAdapter::BlazorStatic => "blazor-static",
            };
            sqlx::query(sqlx::AssertSqlSafe(insert_variant))
                .bind(variant_id)
                .bind(job.study_id)
                .bind(job.round_id)
                .bind(job.id)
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
                .bind(adapter_name)
                .bind(&adapter_version)
                .bind(preview.id)
                .bind(screenshot.map(|record| record.id))
                .bind(Json(
                    serde_json::to_value(&manifest_variant.warnings)
                        .map_err(|_| QueueError::Internal("warnings encoding"))?,
                ))
                .bind(Json(Value::Object(metadata)))
                .bind(now)
                .fetch_one(tx.as_mut())
                .await?;
            variants_created.push((variant_id, manifest_variant.name.clone()));
        }
        let mut warnings = manifest.warnings.clone();
        warnings.extend(render_result.warnings.clone());
        let adapter_versions: Vec<Value> = serde_json::to_value(&render_result.adapter_versions)
            .map_err(|_| QueueError::Internal("adapter versions encoding"))?
            .as_array()
            .cloned()
            .unwrap_or_default();
        sqlx::query(
            "UPDATE design_render_jobs SET state = 'succeeded', result_manifest = $1, \
             warnings = $2, adapter_versions = $3, artifact_refs = $4, failure_class = NULL, \
             failure_code = NULL, failure_message = NULL, retryable = false, \
             finished_at = $5, updated_at = $5 WHERE id = $6",
        )
        .bind(Json(manifest_value))
        .bind(Json(
            serde_json::to_value(&warnings)
                .map_err(|_| QueueError::Internal("warnings encoding"))?,
        ))
        .bind(Json(Value::Array(adapter_versions)))
        .bind(Json(Value::Array(all_artifact_refs.clone())))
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
        sqlx::query(
            "UPDATE design_studies SET state = 'variants_ready', status = 'awaiting_decision', \
             revision = revision + 1, updated_at = $1 WHERE id = $2",
        )
        .bind(now)
        .bind(job.study_id)
        .execute(tx.as_mut())
        .await?;
        super::notifications::decision_pending(tx, &study, job.round_id, now).await?;
        for (variant_id, name) in &variants_created {
            let payload = serde_json::to_value(DesignVariantReadyPayload {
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
        let round_event = NewEvent::new(
            "design.round_ready",
            Some(job.project_id),
            QueueActor::Worker(request.worker_id),
            json!({
                "job_id": job.id,
                "study_id": job.study_id,
                "round_id": job.round_id,
                "state": "succeeded",
                "variant_count": variants_created.len(),
                "adapter": match manifest.adapter.name {
                    RendererAdapter::StaticHtml => "static-html",
                    RendererAdapter::PlaywrightWeb => "playwright-web",
                    RendererAdapter::BlazorStatic => "blazor-static",
                },
                "adapter_version": adapter_version,
            }),
            now,
        )
        .with_links(job.task_id, None, Some(request.worker_id))
        .with_resource("design_render_job", job.id.to_string(), None);
        append_event_in_tx(tx, &round_event).await?;
        record_queue_audit_in_tx(
            tx,
            QueueActor::Worker(request.worker_id),
            "design.render.completed",
            Some(job.project_id),
            "design_render_job",
            job.id,
            json!({
                "job_id": job.id,
                "study_id": job.study_id,
                "round_id": job.round_id,
                "variant_count": variants_created.len(),
                "artifact_count": resolved.len(),
                "adapter": match manifest.adapter.name {
                    RendererAdapter::StaticHtml => "static-html",
                    RendererAdapter::PlaywrightWeb => "playwright-web",
                    RendererAdapter::BlazorStatic => "blazor-static",
                },
                "adapter_version": adapter_version,
                "warnings_count": warnings.len(),
            }),
        )
        .await?;
        let _ = &request.artifacts;
        return finish_completion(tx, request, stored_result, CommandStatus::Completed, now).await;
    }

    finish_completion(
        tx,
        request,
        stored_result,
        request.status.command_status(),
        now,
    )
    .await
}

pub(crate) async fn finish_completion(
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
    .bind(Json(&stored_result))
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
