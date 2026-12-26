//! Worker-protocol seams for `design.render` commands (P4-06).
//!
//! The durable P2 queue only models the two-phase `run_task`/`merge_run` command kinds, while
//! `worker_commands.kind` (0010/0012) already allows the additive `design.render` kind. This module
//! owns the design-render claim, lease renewal, streamed event ingestion, idempotent result
//! completion and expired-lease recovery for `design.render` commands without mutating the shared
//! queue/runs modules. Worker routes call these helpers only for `design.render` rows.

use std::collections::BTreeMap;

use atrium_contracts::design::DesignRenderJobEventPayload;
use atrium_contracts::design::{DesignRenderJobId, DesignRoundId};
use atrium_contracts::events::DesignVariantReadyPayload;
use atrium_contracts::ids::{
    ArtifactId, CommandId, DesignStudyId, DesignVariantId, ProjectId, RenderRequestId,
};
use atrium_contracts::renderer::{
    RENDERER_PROTOCOL_VERSION, RenderAction, RenderProject, RenderRequest, RendererAdapter,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{CommandError, DesignRenderCommandPayload, DesignRenderResult};
use atrium_core::design::{
    DesignRenderJobState, MAX_RENDER_INFRA_ATTEMPTS, MAX_RENDER_TASK_ATTEMPTS,
    classify_render_failure, sanitize_design_text,
};
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{generate_session_token, hash_secret, verify_hashed_secret};
use crate::design::artifacts::{ArtifactRecord, find_project_artifact_for_manifest};
use crate::design::model::{JOB_SELECT, STUDY_SELECT, VARIANT_SELECT, map_job_row, map_study_row};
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

/// Claimed `design.render` command ready to be turned into a wire command envelope.
pub(crate) struct ClaimedDesignRender {
    pub command_id: Uuid,
    pub project_id: Uuid,
    pub task_id: Option<Uuid>,
    pub idempotency_key: String,
    pub attempt: u32,
    pub lease_id: Uuid,
    pub lease_token: String,
    pub lease_expires_at: OffsetDateTime,
    pub issued_at: OffsetDateTime,
    pub payload: DesignRenderCommandPayload,
}

#[derive(Debug, Clone)]
struct CommandLeaseRow {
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
) -> Result<Option<(CommandLeaseRow, String, String)>, QueueError> {
    let row = sqlx::query(
        "SELECT id, project_id, task_id, kind, status, worker_id, lease_id, \
         command_lease_deadline(lease_expires_at, lease_renewed_at, $2) AS lease_expires_at, \
         lease_token_hash, attempt, result, finished_at, idempotency_key, payload \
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
    let payload: Json<Value> = row.try_get("payload")?;
    let attempt_raw: i32 = row.try_get("attempt")?;
    let result: Option<Json<Value>> = row.try_get("result")?;
    Ok(Some((
        CommandLeaseRow {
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
            idempotency_key: idempotency_key.clone(),
        },
        kind,
        serde_json::to_string(&payload.0).unwrap_or_default(),
    )))
}

async fn lock_study(
    tx: &mut Transaction<'_, Postgres>,
    study_id: Uuid,
) -> Result<Option<crate::design::model::StudyRecord>, QueueError> {
    let sql = format!("SELECT {STUDY_SELECT} FROM design_studies WHERE id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study_id)
        .fetch_optional(tx.as_mut())
        .await?;
    match row {
        Some(row) => map_study_row(&row)
            .map(Some)
            .map_err(|_| QueueError::CorruptRow("design_study")),
        None => Ok(None),
    }
}

async fn load_job_by_command(
    tx: &mut Transaction<'_, Postgres>,
    command_id: Uuid,
) -> Result<Option<crate::design::model::RenderJobRecord>, QueueError> {
    let sql =
        format!("SELECT {JOB_SELECT} FROM design_render_jobs WHERE command_id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref()
        .map(map_job_row)
        .transpose()
        .map_err(|_| QueueError::CorruptRow("design_render_job"))
}

fn lease_is_valid(
    row: &CommandLeaseRow,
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

/// Claims the next queued `design.render` command when it outranks regular queue work.
///
/// Returns `Ok(None)` when the next eligible command is a regular `run_task`/`merge_run` command
/// (or nothing is queued), allowing the shared queue claim path to handle it unchanged.
#[allow(clippy::too_many_lines)]
pub(crate) async fn claim_design_render_if_next(
    state: &AppState,
    worker_id: Uuid,
    allowed_project_ids: &[Uuid],
    kind_whitelist: &[String],
    available_slots: u32,
    now: OffsetDateTime,
) -> Result<Option<ClaimedDesignRender>, QueueError> {
    if available_slots == 0
        || allowed_project_ids.is_empty()
        || !kind_whitelist.iter().any(|kind| kind == "design.render")
    {
        return Ok(None);
    }
    let mut tx = state.pool().begin().await?;
    let worker_row = sqlx::query(
        "SELECT id, capacity_slots, capacity_override, revoked_at, stale_build, capabilities FROM workers \
         WHERE id = $1 FOR UPDATE",
    )
    .bind(worker_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(worker_row) = worker_row else {
        return Err(QueueError::NotFound("worker"));
    };
    let revoked_at: Option<OffsetDateTime> = worker_row.try_get("revoked_at")?;
    if revoked_at.is_some() {
        return Err(QueueError::WorkerRevoked);
    }
    if worker_row.try_get::<bool, _>("stale_build")? {
        tx.rollback().await?;
        return Ok(None);
    }
    let capabilities: Value = worker_row.try_get("capabilities")?;
    let capacity_slots: i32 = worker_row.try_get("capacity_slots")?;
    let capacity_override: Option<i32> = worker_row.try_get("capacity_override")?;
    let capacity_limit = crate::queue::effective_capacity_limit(
        u32::try_from(capacity_slots).unwrap_or(0),
        capacity_override.and_then(|value| u32::try_from(value).ok()),
    );
    if capacity_limit == 0 {
        tx.rollback().await?;
        return Ok(None);
    }
    let active_leases: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM worker_commands \
         WHERE worker_id = $1 AND status IN ('claimed', 'running') \
           AND command_lease_deadline(lease_expires_at, lease_renewed_at, $3) > $2",
    )
    .bind(worker_id)
    .bind(now)
    .bind(DEFAULT_LEASE_TTL)
    .fetch_one(tx.as_mut())
    .await?;
    if active_leases >= i64::from(capacity_limit) {
        tx.rollback().await?;
        return Ok(None);
    }
    let candidate_sql = concat!(
        "SELECT c.id, c.kind FROM worker_commands c ",
        "WHERE c.status = 'queued' ",
        "AND c.project_id = ANY($1) ",
        "AND c.kind = ANY($2) ",
        // Filter before LIMIT so an incompatible adapter cannot block another job.
        "AND (c.kind <> 'design.render' OR ($3::jsonb->'renderers') @> ",
        "jsonb_build_array(jsonb_build_object('name',c.payload->>'adapter',",
        "'protocol_versions',jsonb_build_array($4::bigint)))) ",
        "AND EXISTS (SELECT 1 FROM projects p WHERE p.id = c.project_id AND p.status = 'active') ",
        "AND NOT EXISTS (SELECT 1 FROM project_loops pl WHERE pl.project_id = c.project_id ",
        " AND (pl.state <> 'active' OR pl.only_task_id IS NOT NULL OR pl.only_generation_job_id IS NOT NULL ",
        " OR pl.deadline_at <= $5)) ",
        "ORDER BY c.priority DESC, c.created_at ASC, c.id ASC ",
        "FOR UPDATE OF c SKIP LOCKED LIMIT 1"
    );
    let candidate = sqlx::query(sqlx::AssertSqlSafe(candidate_sql))
        .bind(allowed_project_ids)
        .bind(kind_whitelist)
        .bind(capabilities)
        .bind(i64::from(
            atrium_contracts::renderer::RENDERER_PROTOCOL_VERSION,
        ))
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(candidate) = candidate else {
        tx.rollback().await?;
        return Ok(None);
    };
    let command_id: Uuid = candidate.try_get("id")?;
    let candidate_kind: String = candidate.try_get("kind")?;
    if candidate_kind != "design.render" {
        tx.rollback().await?;
        return Ok(None);
    }
    let (row, kind, payload_text) = lock_command_row(&mut tx, command_id)
        .await?
        .ok_or_else(|| QueueError::Internal("command reload"))?;
    if kind != "design.render"
        || row.status != "queued"
        || !crate::queue::tx::loop_permits_claim_in_tx(&mut tx, row.project_id, None, now).await?
    {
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
    if job.state != DesignRenderJobState::Queued {
        tx.rollback().await?;
        return Ok(None);
    }
    let payload_value: Value = serde_json::from_str(&payload_text).unwrap_or(Value::Null);
    let payload: DesignRenderCommandPayload = serde_json::from_value(payload_value.clone())
        .map_err(|_| QueueError::CorruptRow("design.render payload"))?;
    let lease_id = Uuid::now_v7();
    let lease_token = generate_session_token()?;
    let lease_token_hash = hash_secret(&lease_token);
    let lease_expires_at = now
        .checked_add(DEFAULT_LEASE_TTL)
        .ok_or(QueueError::Internal("lease expiry"))?;
    let updated = sqlx::query(
        "UPDATE worker_commands SET status = 'running', worker_id = $1, lease_id = $2, \
         lease_token_hash = $3, lease_expires_at = $4, claimed_at = $5, started_at = $5, \
         attempt = attempt + 1, updated_at = $5 \
         WHERE id = $6 AND status = 'queued'",
    )
    .bind(worker_id)
    .bind(lease_id)
    .bind(&lease_token_hash)
    .bind(lease_expires_at)
    .bind(now)
    .bind(command_id)
    .execute(tx.as_mut())
    .await?;
    if updated.rows_affected() != 1 {
        return Err(QueueError::Conflict(
            "Design render command could not be claimed.",
        ));
    }
    let attempt = row.attempt.saturating_add(1);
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
    tx.commit().await?;
    Ok(Some(ClaimedDesignRender {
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

/// Recovers expired `design.render` leases as infrastructure failures (no task attempt consumed).
#[allow(clippy::too_many_lines)]
pub(crate) async fn recover_expired_design_render_jobs(
    pool: &PgPool,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    loop {
        let mut tx = pool.begin().await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM worker_commands \
             WHERE kind = 'design.render' AND status IN ('claimed', 'running') \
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
            let Some((row, kind, _payload)) = lock_command_row(&mut tx, command_id).await? else {
                continue;
            };
            if kind != "design.render" {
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
                    "message": "Render lease expired on the worker.",
                    "details": {},
                },
                "usage": null,
                "artifacts": [],
            });
            let stored = normalize_json_value(&stored, MAX_RESULT_BYTES)?;
            if let Some(rebuild) =
                crate::preview::rebuild::lock_preview_rebuild_for_design_job(&mut tx, job.id)
                    .await?
            {
                crate::preview::rebuild::recover_expired_rebuild_in_tx(
                    &mut tx,
                    command_id,
                    &job,
                    &rebuild,
                    stored,
                    row.worker_id,
                    now,
                )
                .await?;
                continue;
            }
            sqlx::query(
                "UPDATE worker_commands SET status = 'failed', result = $1, finished_at = $2, \
                 updated_at = $2, lease_token_hash = NULL \
                 WHERE id = $3 AND status IN ('claimed', 'running')",
            )
            .bind(Json(stored))
            .bind(now)
            .bind(command_id)
            .execute(tx.as_mut())
            .await?;
            if let Some(study) = lock_study(&mut tx, job.study_id).await? {
                let infra_attempts = job.infrastructure_attempts.saturating_add(1);
                let review = classify_render_failure(
                    "lease_expired",
                    Some("infrastructure"),
                    true,
                    infra_attempts,
                    MAX_RENDER_INFRA_ATTEMPTS,
                    job.task_attempts,
                    MAX_RENDER_TASK_ATTEMPTS,
                );
                let message = sanitize_design_text("Render lease expired on the worker.", 1000);
                sqlx::query(
                    "UPDATE design_render_jobs SET state = 'failed', failure_class = $1, \
                     failure_code = $2, failure_message = $3, retryable = $4, \
                     infrastructure_attempts = $5, finished_at = $6, updated_at = $6 \
                     WHERE id = $7",
                )
                .bind(review.class.as_str())
                .bind(&review.error_code)
                .bind(&message)
                .bind(review.retry_allowed)
                .bind(i32::try_from(infra_attempts).unwrap_or(i32::MAX))
                .bind(now)
                .bind(job.id)
                .execute(tx.as_mut())
                .await?;
                sqlx::query(
                    "UPDATE design_rounds SET state = 'failed', updated_at = $1 WHERE id = $2",
                )
                .bind(now)
                .bind(job.round_id)
                .execute(tx.as_mut())
                .await?;
                sqlx::query(
                    "UPDATE design_studies SET state = 'brief_approved', status = 'brief_ready', \
                     revision = revision + 1, updated_at = $1 WHERE id = $2",
                )
                .bind(now)
                .bind(study.id)
                .execute(tx.as_mut())
                .await?;
                let event = NewEvent::new(
                    "design.round_failed",
                    Some(job.project_id),
                    QueueActor::System,
                    json!({
                        "job_id": job.id,
                        "study_id": job.study_id,
                        "round_id": job.round_id,
                        "state": "failed",
                        "failure_code": review.error_code,
                        "failure_class": review.class.as_str(),
                        "retryable": review.retry_allowed,
                    }),
                    now,
                )
                .with_links(study.task_id, None, None)
                .with_resource("design_render_job", job.id.to_string(), None);
                append_event_in_tx(&mut tx, &event).await?;
                record_queue_audit_in_tx(
                    &mut tx,
                    QueueActor::System,
                    "design.render.failed",
                    Some(job.project_id),
                    "design_render_job",
                    job.id,
                    json!({
                        "job_id": job.id,
                        "study_id": job.study_id,
                        "round_id": job.round_id,
                        "failure_code": review.error_code,
                        "failure_class": review.class.as_str(),
                        "retryable": review.retry_allowed,
                        "infrastructure_attempts": infra_attempts,
                    }),
                )
                .await?;
            }
        }
        tx.commit().await?;
    }
    Ok(())
}

/// Renews an active `design.render` lease with the same validation as the shared queue.
pub(crate) async fn renew_design_render_lease(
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
    if kind != "design.render" || !lease_is_valid(&row, worker_id, lease_id, lease_token, now) {
        return Err(QueueError::LeaseLost);
    }
    let result = sqlx::query(
        "UPDATE worker_commands SET lease_expires_at = $1, updated_at = $2 \
         WHERE id = $3 AND kind = 'design.render' AND status IN ('claimed', 'running') \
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
    tx.commit().await?;
    Ok(LeaseRenewal {
        command_id,
        lease_id,
        expires_at,
    })
}

/// Appends a deduplicated worker event batch for an active `design.render` lease.
#[allow(clippy::too_many_lines)]
pub(crate) async fn append_design_render_events(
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
    if kind != "design.render"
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
        sqlx::query_scalar("SELECT id FROM design_render_jobs WHERE command_id = $1")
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
            Some(job_id) => ("design_render_job".to_owned(), job_id.to_string()),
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

fn render_request_for_job(job: &crate::design::model::RenderJobRecord) -> RenderRequest {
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

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub(super) async fn fail_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &crate::design::model::RenderJobRecord,
    study: &crate::design::model::StudyRecord,
    raw_code: &str,
    proposed_classification: Option<&str>,
    retryable: bool,
    message: &str,
    cancelled: bool,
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
    let infra_attempts = if !cancelled && first.class.is_infrastructure() {
        job.infrastructure_attempts.saturating_add(1)
    } else {
        job.infrastructure_attempts
    };
    let task_attempts = if cancelled || first.class.is_infrastructure() {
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
    let retry_allowed = !cancelled && review.retry_allowed;
    sqlx::query(
        "UPDATE design_render_jobs SET state = $1, failure_class = $2, failure_code = $3, \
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

/// Completes a `design.render` command idempotently and ingests variants/artifacts metadata.
#[allow(clippy::too_many_lines, clippy::nonminimal_bool)]
pub(crate) async fn complete_design_render_command(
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
    let Some((row, kind, _payload)) = lock_command_row(&mut tx, request.command_id).await? else {
        return Err(QueueError::LeaseLost);
    };
    if kind != "design.render" {
        return Err(QueueError::Conflict(
            "Command is not a design.render command.",
        ));
    }
    let row_status = parse_command_status(&row.status)?;
    if row_status.is_terminal() {
        let Some(recorded_result) = row.result.clone() else {
            return Err(QueueError::LeaseLost);
        };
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
    if !lease_is_valid(
        &row,
        request.worker_id,
        request.lease_id,
        &request.lease_token,
        now,
    ) {
        return Err(QueueError::LeaseLost);
    }
    let Some(job) = load_job_by_command(&mut tx, request.command_id).await? else {
        return Err(QueueError::Conflict(
            "Render job is missing for this command.",
        ));
    };
    let Some(study) = lock_study(&mut tx, job.study_id).await? else {
        return Err(QueueError::Conflict("Render study is missing."));
    };
    if let Some(rebuild) =
        crate::preview::rebuild::lock_preview_rebuild_for_design_job(&mut tx, job.id).await?
    {
        let outcome = crate::preview::rebuild::complete_rebuild_command_in_tx(
            &mut tx,
            request,
            stored_result,
            &job,
            &rebuild,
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
            &mut tx,
            &job,
            &study,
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
        let render_result: DesignRenderResult = serde_json::from_value(result_value)
            .map_err(|_| QueueError::Validation("Malformed design.render result payload."))?;
        let render_request = render_request_for_job(&job);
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
                    &mut tx,
                    &job,
                    &study,
                    "manifest_invalid",
                    Some("infrastructure"),
                    true,
                    "Render result declared an artifact not present in the manifest.",
                    false,
                    Some(request.worker_id),
                    now,
                )
                .await?;
                let outcome = finish_completion(
                    &mut tx,
                    request,
                    stored_result,
                    command_target_status(request.status),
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
                fail_job_in_tx(
                    &mut tx,
                    &job,
                    &study,
                    "hash_mismatch",
                    Some("infrastructure"),
                    true,
                    "Render result artifact hash/size does not match the manifest.",
                    false,
                    Some(request.worker_id),
                    now,
                )
                .await?;
                let outcome = finish_completion(
                    &mut tx,
                    request,
                    stored_result,
                    command_target_status(request.status),
                    now,
                )
                .await?;
                tx.commit().await?;
                return Ok(outcome);
            }
        }

        // Resolve all manifest artifacts in the shared artifact store for this project.
        let mut resolved: BTreeMap<String, ArtifactRecord> = BTreeMap::new();
        let mut missing_artifact = false;
        for artifact in &manifest.artifacts {
            let sha = artifact.sha256.as_str();
            let mime = artifact.mime.to_ascii_lowercase();
            let found = find_project_artifact_for_manifest(
                &mut tx,
                job.project_id,
                sha,
                artifact.size_bytes,
                &mime,
            )
            .await
            .map_err(|_| QueueError::Internal("artifact lookup failed"))?;
            if let Some(record) = found {
                resolved.insert(artifact.path.clone(), record);
            } else {
                // If the worker reported an artifact ref but it was not stored, or the
                // manifest declared output is absent, treat as infrastructure artifact IO.
                missing_artifact = true;
            }
        }
        if missing_artifact {
            fail_job_in_tx(
                &mut tx,
                &job,
                &study,
                "artifact_io_failed",
                Some("infrastructure"),
                true,
                "Render artifacts are missing from the project artifact store.",
                false,
                Some(request.worker_id),
                now,
            )
            .await?;
            let outcome = finish_completion(
                &mut tx,
                request,
                stored_result,
                command_target_status(request.status),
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
            let requested = job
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
        let _ = &study;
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
            append_event_in_tx(&mut tx, &event).await?;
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
        append_event_in_tx(&mut tx, &round_event).await?;
        record_queue_audit_in_tx(
            &mut tx,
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
        let outcome = finish_completion(
            &mut tx,
            request,
            stored_result,
            command_target_status(request.status),
            now,
        )
        .await?;
        tx.commit().await?;
        return Ok(outcome);
    }

    let outcome = finish_completion(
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
