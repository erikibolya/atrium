//! `/api/v1/worker/*` protocol handlers: register, heartbeat, claim, lease heartbeat, event batch
//! ingestion and idempotent result submission.

use std::collections::BTreeSet;

use atrium_contracts::ids::{CommandId, LeaseId};
use atrium_contracts::validation::ValidationIssue;
use atrium_contracts::worker::{
    ClaimRequest, ClaimResponse, CommandKind, CommandResultPayload, CommandResultRequest,
    CommandResultResponse, CommandResultStatus, HeartbeatRequest, HeartbeatResponse,
    LeaseExtendRequest, LeaseExtendResponse, RegisterRequest, RegisterResponse,
    WORKER_PROTOCOL_VERSION, WorkerDesiredState, WorkerEventBatchRequest, WorkerEventBatchResponse,
    WorkerRuntimeStatus,
};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use sqlx::Row;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{datetime_from_timestamp, parse_path_uuid, timestamp_from_datetime};
use crate::audit::redact_log_message;
use crate::auth::{Principal, RequestContext};
use crate::design::worker as design_worker;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::error::QueueError;
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{
    AppendWorkerEventsRequest, CommandCompletionStatus, CommandKind as QueueCommandKind,
    CompleteCommandRequest, MAX_PAYLOAD_BYTES, QueueActor, QueueService, ReleaseLeaseRequest,
    RenewLeaseRequest, WorkerEventInput, WorkerStatus,
};
use crate::worker_api::http::{
    MAX_WORKER_CONTROL_BODY_BYTES, MAX_WORKER_LARGE_BODY_BYTES, check_command_teams,
    ensure_bound_worker, forbidden_error, internal_error, json_ok_response, json_response,
    lease_lost_error, protocol_unsupported_error, read_json_body, require_agent_principal,
    require_bound_worker, require_protocol_header, validate_contract, validation_failed_error,
};
use crate::worker_api::payload::{
    build_command_envelope, build_design_generate_envelope, build_design_render_envelope,
    build_is_stale, worker_event_payload,
};
use crate::worker_api::{DEFAULT_CLAIM_WAIT_MAX_MS, DEFAULT_HEARTBEAT_INTERVAL_MS, lease_ttl_ms};

const WORKER_SELECT_COLUMNS: &str = concat!(
    "id, worker_key, name, version, build_commit, opencode_version, platform, arch, ",
    "protocol_version, capabilities, toolchains, capability_tags, capacity_slots, ",
    "capacity_override, build_capacity_slots, build_capacity_override, ",
    "recommended_capacity_slots, status, last_heartbeat_at, registered_at, updated_at, ",
    "revoked_at, stale_build"
);

#[derive(Debug, Clone)]
struct WorkerRow {
    id: Uuid,
    worker_key: String,
    name: String,
    version: String,
    build_commit: String,
    platform: String,
    arch: Option<String>,
    protocol_version: i32,
    capabilities: Value,
    capacity_slots: i32,
    capacity_override: Option<i32>,
    build_capacity_slots: i32,
    build_capacity_override: Option<i32>,
    recommended_capacity_slots: Option<i32>,
    status: WorkerStatus,
    revoked_at: Option<OffsetDateTime>,
    stale_build: bool,
}

fn map_worker_row(row: &sqlx::postgres::PgRow) -> ApiResult<WorkerRow> {
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let status = WorkerStatus::parse(&status_raw).ok_or_else(ApiError::internal_error)?;
    let capabilities: Json<Value> = row
        .try_get("capabilities")
        .map_err(|_| ApiError::internal_error())?;
    Ok(WorkerRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        worker_key: row
            .try_get("worker_key")
            .map_err(|_| ApiError::internal_error())?,
        name: row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?,
        version: row
            .try_get("version")
            .map_err(|_| ApiError::internal_error())?,
        build_commit: row
            .try_get("build_commit")
            .map_err(|_| ApiError::internal_error())?,
        platform: row
            .try_get("platform")
            .map_err(|_| ApiError::internal_error())?,
        arch: row
            .try_get("arch")
            .map_err(|_| ApiError::internal_error())?,
        protocol_version: row
            .try_get("protocol_version")
            .map_err(|_| ApiError::internal_error())?,
        capabilities: capabilities.0,
        capacity_slots: row
            .try_get("capacity_slots")
            .map_err(|_| ApiError::internal_error())?,
        capacity_override: row
            .try_get("capacity_override")
            .map_err(|_| ApiError::internal_error())?,
        build_capacity_slots: row
            .try_get("build_capacity_slots")
            .map_err(|_| ApiError::internal_error())?,
        build_capacity_override: row
            .try_get("build_capacity_override")
            .map_err(|_| ApiError::internal_error())?,
        recommended_capacity_slots: row
            .try_get("recommended_capacity_slots")
            .map_err(|_| ApiError::internal_error())?,
        status,
        revoked_at: row
            .try_get("revoked_at")
            .map_err(|_| ApiError::internal_error())?,
        stale_build: row
            .try_get("stale_build")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn runtime_status(status: WorkerRuntimeStatus) -> WorkerStatus {
    match status {
        WorkerRuntimeStatus::Idle => WorkerStatus::Idle,
        WorkerRuntimeStatus::Busy => WorkerStatus::Busy,
        WorkerRuntimeStatus::Draining => WorkerStatus::Draining,
        WorkerRuntimeStatus::Updating => WorkerStatus::Updating,
        WorkerRuntimeStatus::Degraded => WorkerStatus::Degraded,
    }
}

fn desired_state_for(
    status: WorkerStatus,
    revoked: bool,
    deploy_draining: bool,
) -> WorkerDesiredState {
    if revoked || deploy_draining {
        return WorkerDesiredState::Drain;
    }
    match status {
        WorkerStatus::Draining => WorkerDesiredState::Drain,
        WorkerStatus::Updating => WorkerDesiredState::Update,
        WorkerStatus::Idle
        | WorkerStatus::Busy
        | WorkerStatus::Degraded
        | WorkerStatus::Offline => WorkerDesiredState::Run,
    }
}

fn sanitize_json_value(value: &Value, max_bytes: usize) -> ApiResult<Value> {
    let redacted = atrium_core::redaction::RedactionConfig::default().redact_json_value(value);
    let serialized = serde_json::to_vec(&redacted)
        .map_err(|error| internal_error("worker capability serialization failed", &error))?;
    if serialized.len() > max_bytes {
        return Err(
            ApiError::new(ErrorCode::PayloadTooLarge, "Request payload is too large.")
                .with_details(json!({ "max_bytes": max_bytes as u64 })),
        );
    }
    Ok(redacted)
}

fn worker_error_response(error: QueueError) -> ApiError {
    error.into()
}

async fn ensure_worker_not_revoked(state: &AppState, worker_id: Uuid) -> ApiResult<()> {
    let row: Option<Option<OffsetDateTime>> =
        sqlx::query_scalar("SELECT revoked_at FROM workers WHERE id = $1")
            .bind(worker_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| internal_error("worker revocation lookup failed", &error))?;
    match row {
        None => Err(ApiError::not_found()),
        Some(Some(_)) => Err(forbidden_error("Worker registration is revoked.")),
        Some(None) => Ok(()),
    }
}

async fn load_worker_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    worker_id: Uuid,
) -> ApiResult<Option<WorkerRow>> {
    let sql = format!("SELECT {WORKER_SELECT_COLUMNS} FROM workers WHERE id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(worker_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| internal_error("worker lookup failed", &error))?;
    row.as_ref().map(map_worker_row).transpose()
}

async fn load_worker_by_key_for_update(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    worker_key: &str,
) -> ApiResult<Option<WorkerRow>> {
    let sql =
        format!("SELECT {WORKER_SELECT_COLUMNS} FROM workers WHERE worker_key = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(worker_key)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| internal_error("worker key lookup failed", &error))?;
    row.as_ref().map(map_worker_row).transpose()
}

async fn append_worker_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event_type: &'static str,
    worker_id: Uuid,
    payload: Value,
    audit_action: &'static str,
    metadata: Value,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let actor = QueueActor::Worker(worker_id);
    let event = NewEvent::new(event_type, None, actor, payload, now)
        .with_links(None, None, Some(worker_id))
        .with_resource("worker", worker_id.to_string(), None);
    append_event_in_tx(tx, &event)
        .await
        .map_err(worker_error_response)?;
    record_audit_in_tx(tx, actor, audit_action, None, "worker", worker_id, metadata)
        .await
        .map_err(worker_error_response)?;
    Ok(())
}

fn resolve_worker_key(
    body: &RegisterRequest,
    existing_key: Option<&str>,
    agent_token_id: atrium_contracts::ids::AgentTokenId,
) -> ApiResult<String> {
    if let Some(key) = body.worker_key.as_deref() {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Err(validation_failed_error(vec![ValidationIssue::body(
                "/worker_key",
                "required",
                "Worker key must not be blank.",
            )]));
        }
        if trimmed.chars().any(char::is_control) {
            return Err(validation_failed_error(vec![ValidationIssue::body(
                "/worker_key",
                "invalid_format",
                "Worker key must not contain control characters.",
            )]));
        }
        return Ok(trimmed.to_owned());
    }
    if let Some(key) = existing_key {
        return Ok(key.to_owned());
    }
    Ok(format!("token:{}", agent_token_id.as_uuid()))
}

fn optional_capacity_i32(value: Option<u32>) -> ApiResult<Option<i32>> {
    value
        .map(|slots| {
            i32::try_from(slots)
                .map_err(|_| internal_error("worker capacity overflowed", &"capacity"))
        })
        .transpose()
}

fn derive_register_capability_tags(body: &RegisterRequest) -> Vec<String> {
    let mut explicit = body.capacity.labels.clone();
    explicit.extend(body.capabilities.labels.iter().cloned());
    let toolchains: Vec<String> = body
        .capabilities
        .toolchains
        .iter()
        .map(|toolchain| toolchain.name.clone())
        .collect();
    let renderers: Vec<String> = body
        .capabilities
        .renderers
        .iter()
        .map(|renderer| {
            serde_json::to_value(renderer.name)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "unknown".to_owned())
        })
        .collect();
    atrium_contracts::capabilities::derive_worker_capability_tags(
        &explicit,
        &toolchains,
        &renderers,
        Some(&body.os),
        Some(&body.arch),
    )
}

fn derive_capability_tags_for_refresh(
    capabilities: &atrium_contracts::worker::WorkerCapabilities,
    platform: &str,
    arch: Option<&str>,
) -> Vec<String> {
    let toolchains: Vec<String> = capabilities
        .toolchains
        .iter()
        .map(|toolchain| toolchain.name.clone())
        .collect();
    let renderers: Vec<String> = capabilities
        .renderers
        .iter()
        .map(|renderer| {
            serde_json::to_value(renderer.name)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "unknown".to_owned())
        })
        .collect();
    atrium_contracts::capabilities::derive_worker_capability_tags(
        &capabilities.labels,
        &toolchains,
        &renderers,
        Some(platform),
        arch,
    )
}

#[allow(clippy::too_many_arguments)]
async fn write_worker_registration(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    worker_id: Uuid,
    body: &RegisterRequest,
    capabilities: &Value,
    toolchains: &Value,
    capability_tags: &[String],
    stale_build: bool,
    now: OffsetDateTime,
) -> ApiResult<WorkerRow> {
    let capacity_slots = i32::try_from(body.capacity.slots)
        .map_err(|_| internal_error("worker capacity overflowed", &"capacity"))?;
    let recommended_capacity_slots = optional_capacity_i32(body.capacity.recommended_slots)?;
    let build_capacity_slots = optional_capacity_i32(body.capacity.build_capacity_slots)?;
    let sql = format!(
        "UPDATE workers SET name = $2, version = $3, build_commit = $4, opencode_version = $5, \
         platform = $6, arch = $7, protocol_version = $8, capabilities = $9, toolchains = $10, \
         capability_tags = $16, capacity_slots = $11, recommended_capacity_slots = COALESCE($12, recommended_capacity_slots, $11), \
         build_capacity_slots = COALESCE($13, build_capacity_slots), status = 'idle', \
         last_heartbeat_at = $14, stale_build = $15, \
         updated_at = $14 WHERE id = $1 RETURNING {WORKER_SELECT_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(worker_id)
        .bind(body.name.trim())
        .bind(body.version.trim())
        .bind(body.build_commit.trim())
        .bind(body.capabilities.opencode.version.trim())
        .bind(body.os.trim())
        .bind(body.arch.trim())
        .bind(i32::try_from(WORKER_PROTOCOL_VERSION).unwrap_or(1))
        .bind(Json(capabilities.clone()))
        .bind(Json(toolchains.clone()))
        .bind(capacity_slots)
        .bind(recommended_capacity_slots)
        .bind(build_capacity_slots)
        .bind(now)
        .bind(stale_build)
        .bind(capability_tags)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| internal_error("worker registration update failed", &error))?;
    map_worker_row(&row)
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn register(
    State(state): State<AppState>,
    principal: Principal,
    _context: RequestContext,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let agent_token_id = require_agent_principal(&principal)?;
    require_protocol_header(request.headers())?;
    let body: RegisterRequest = read_json_body(request, MAX_WORKER_CONTROL_BODY_BYTES).await?;
    if body.protocol_version != WORKER_PROTOCOL_VERSION {
        return Err(protocol_unsupported_error());
    }
    validate_contract(&body)?;
    let now = state.auth().now();
    let capabilities_value = serde_json::to_value(&body.capabilities)
        .map_err(|error| internal_error("worker capability encoding failed", &error))?;
    let capabilities = sanitize_json_value(&capabilities_value, MAX_PAYLOAD_BYTES)?;
    let toolchains_value = serde_json::to_value(&body.capabilities.toolchains)
        .map_err(|error| internal_error("worker toolchain encoding failed", &error))?;
    let toolchains = sanitize_json_value(&toolchains_value, MAX_PAYLOAD_BYTES)?;
    let capability_tags = derive_register_capability_tags(&body);
    let expected_commit = state.config().expected_commit().map(str::to_owned);
    let stale_build = build_is_stale(&body.build_commit, expected_commit.as_deref());

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| internal_error("worker registration transaction failed", &error))?;
    let token_binding_row: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT worker_id FROM agent_tokens WHERE id = $1 FOR UPDATE")
            .bind(agent_token_id.as_uuid())
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| internal_error("agent token binding lookup failed", &error))?;
    let Some(token_bound_worker) = token_binding_row else {
        return Err(ApiError::new(
            ErrorCode::InvalidToken,
            "Invalid or expired token.",
        ));
    };

    let (worker, previous_status, previous_stale) = if let Some(bound_id) = token_bound_worker {
        if let Some(requested) = body.worker_id
            && requested.as_uuid() != bound_id
        {
            return Err(forbidden_error(
                "Agent token is bound to a different worker.",
            ));
        }
        let worker = load_worker_for_update(&mut tx, bound_id)
            .await?
            .ok_or_else(ApiError::not_found)?;
        if worker.revoked_at.is_some() {
            return Err(forbidden_error("Worker registration is revoked."));
        }
        if let Some(key) = body.worker_key.as_deref()
            && key.trim() != worker.worker_key
        {
            return Err(ApiError::new(
                ErrorCode::Conflict,
                "Worker key does not match the registered worker.",
            ));
        }
        let previous_status = Some(worker.status);
        let previous_stale = worker.stale_build;
        let updated = write_worker_registration(
            &mut tx,
            bound_id,
            &body,
            &capabilities,
            &toolchains,
            &capability_tags,
            stale_build,
            now,
        )
        .await?;
        (updated, previous_status, previous_stale)
    } else {
        let worker_key = resolve_worker_key(&body, None, agent_token_id)?;
        if let Some(existing) = load_worker_by_key_for_update(&mut tx, &worker_key).await? {
            if existing.revoked_at.is_some() {
                return Err(forbidden_error("Worker registration is revoked."));
            }
            if let Some(requested) = body.worker_id
                && requested.as_uuid() != existing.id
            {
                return Err(forbidden_error(
                    "Worker id does not match the existing worker key.",
                ));
            }
            let other_binding: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM agent_tokens WHERE worker_id = $1 AND id <> $2 LIMIT 1",
            )
            .bind(existing.id)
            .bind(agent_token_id.as_uuid())
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| internal_error("worker token binding lookup failed", &error))?;
            if other_binding.is_some() {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Worker is registered to a different agent token.",
                ));
            }
            let bound = sqlx::query(
                "UPDATE agent_tokens SET worker_id = $1, updated_at = $2 \
                 WHERE id = $3 AND worker_id IS NULL",
            )
            .bind(existing.id)
            .bind(now)
            .bind(agent_token_id.as_uuid())
            .execute(tx.as_mut())
            .await
            .map_err(|error| internal_error("agent token binding update failed", &error))?;
            if bound.rows_affected() != 1 {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Agent token is already bound to another worker.",
                ));
            }
            let previous_status = Some(existing.status);
            let previous_stale = existing.stale_build;
            let updated = write_worker_registration(
                &mut tx,
                existing.id,
                &body,
                &capabilities,
                &toolchains,
                &capability_tags,
                stale_build,
                now,
            )
            .await?;
            (updated, previous_status, previous_stale)
        } else {
            if let Some(requested) = body.worker_id {
                let _ = requested;
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Unknown worker_id for an unbound agent token.",
                ));
            }
            let worker_id = Uuid::now_v7();
            let capacity_slots = i32::try_from(body.capacity.slots)
                .map_err(|_| internal_error("worker capacity overflowed", &"capacity"))?;
            let recommended_capacity_slots =
                optional_capacity_i32(body.capacity.recommended_slots)?;
            let build_capacity_slots =
                optional_capacity_i32(body.capacity.build_capacity_slots)?.unwrap_or(2);
            let insert_sql = format!(
                "INSERT INTO workers (id, worker_key, name, version, build_commit, \
                 opencode_version, platform, arch, protocol_version, capabilities, toolchains, \
                 capability_tags, capacity_slots, recommended_capacity_slots, build_capacity_slots, \
                 status, last_heartbeat_at, registered_at, updated_at, stale_build) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 'idle', $16, $16, $16, $17) \
                 RETURNING {WORKER_SELECT_COLUMNS}"
            );
            let insert_result = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
                .bind(worker_id)
                .bind(&worker_key)
                .bind(body.name.trim())
                .bind(body.version.trim())
                .bind(body.build_commit.trim())
                .bind(body.capabilities.opencode.version.trim())
                .bind(body.os.trim())
                .bind(body.arch.trim())
                .bind(i32::try_from(WORKER_PROTOCOL_VERSION).unwrap_or(1))
                .bind(Json(capabilities.clone()))
                .bind(Json(toolchains.clone()))
                .bind(&capability_tags)
                .bind(capacity_slots)
                .bind(recommended_capacity_slots)
                .bind(build_capacity_slots)
                .bind(now)
                .bind(stale_build)
                .fetch_one(tx.as_mut())
                .await;
            let worker = match insert_result {
                Ok(row) => map_worker_row(&row)?,
                Err(error) => {
                    if let Some(database_error) = error.as_database_error()
                        && database_error.code().as_deref() == Some("23505")
                    {
                        return Err(ApiError::new(
                            ErrorCode::Conflict,
                            "Worker key is already registered.",
                        ));
                    }
                    return Err(internal_error("worker registration insert failed", &error));
                }
            };
            let bound = sqlx::query(
                "UPDATE agent_tokens SET worker_id = $1, updated_at = $2 \
                 WHERE id = $3 AND worker_id IS NULL",
            )
            .bind(worker.id)
            .bind(now)
            .bind(agent_token_id.as_uuid())
            .execute(tx.as_mut())
            .await
            .map_err(|error| internal_error("agent token binding update failed", &error))?;
            if bound.rows_affected() != 1 {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Agent token is already bound to another worker.",
                ));
            }
            (worker, None, false)
        }
    };

    let registered_payload = worker_event_payload(
        worker.id,
        &worker.name,
        &worker.version,
        &worker.build_commit,
        worker.status.as_str(),
        Some(worker.stale_build),
    );
    append_worker_event(
        &mut tx,
        "worker.registered",
        worker.id,
        registered_payload,
        "worker.registered",
        json!({
            "name": worker.name,
            "version": worker.version,
            "build_commit": worker.build_commit,
            "platform": worker.platform,
            "arch": worker.arch,
            "protocol_version": worker.protocol_version,
            "capacity_slots": worker.capacity_slots,
            "recommended_capacity_slots": worker
                .recommended_capacity_slots
                .unwrap_or(worker.capacity_slots),
            "build_capacity_slots": worker.build_capacity_slots,
            "capacity_override": worker.capacity_override,
            "build_capacity_override": worker.build_capacity_override,
            "stale_build": worker.stale_build,
        }),
        now,
    )
    .await?;
    if previous_status.is_some_and(|status| status != worker.status) {
        let payload = worker_event_payload(
            worker.id,
            &worker.name,
            &worker.version,
            &worker.build_commit,
            worker.status.as_str(),
            None,
        );
        append_worker_event(
            &mut tx,
            "worker.status_changed",
            worker.id,
            payload,
            "worker.status_changed",
            json!({
                "status": worker.status.as_str(),
                "previous_status": previous_status.map(WorkerStatus::as_str),
            }),
            now,
        )
        .await?;
    }
    if worker.stale_build && !previous_stale {
        let payload = worker_event_payload(
            worker.id,
            &worker.name,
            &worker.version,
            &worker.build_commit,
            worker.status.as_str(),
            Some(true),
        );
        append_worker_event(
            &mut tx,
            "worker.stale_build",
            worker.id,
            payload,
            "worker.stale_build",
            json!({
                "build_commit": worker.build_commit,
                "stale_build": true,
            }),
            now,
        )
        .await?;
    }
    let deploy_draining = crate::supervisor::deploy_draining_in_tx(&mut tx)
        .await
        .map_err(|error| internal_error("worker deploy drain lookup failed", &error))?;
    tx.commit()
        .await
        .map_err(|error| internal_error("worker registration commit failed", &error))?;
    crate::supervisor::wake(crate::supervisor::WakeReason::WorkerCapacity);

    let response = RegisterResponse {
        worker_id: atrium_contracts::ids::WorkerId::from_uuid(worker.id),
        protocol_version: WORKER_PROTOCOL_VERSION,
        server_time: timestamp_from_datetime(now)?,
        heartbeat_interval_ms: DEFAULT_HEARTBEAT_INTERVAL_MS,
        lease_ttl_ms: lease_ttl_ms(),
        claim_wait_max_ms: DEFAULT_CLAIM_WAIT_MAX_MS,
        desired_state: desired_state_for(worker.status, false, deploy_draining),
        stale_build: worker.stale_build,
        capacity_override: worker
            .capacity_override
            .and_then(|value| u32::try_from(value).ok()),
        build_capacity_override: worker
            .build_capacity_override
            .and_then(|value| u32::try_from(value).ok()),
    };
    Ok(json_response(StatusCode::OK, &response))
}

async fn load_worker(state: &AppState, worker_id: Uuid) -> ApiResult<WorkerRow> {
    let sql = format!("SELECT {WORKER_SELECT_COLUMNS} FROM workers WHERE id = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(worker_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| internal_error("worker lookup failed", &error))?;
    match row {
        Some(row) => map_worker_row(&row),
        None => Err(ApiError::not_found()),
    }
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn heartbeat(
    State(state): State<AppState>,
    principal: Principal,
    _context: RequestContext,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let bound_worker = require_bound_worker(&principal)?;
    require_protocol_header(request.headers())?;
    let body: HeartbeatRequest = read_json_body(request, MAX_WORKER_CONTROL_BODY_BYTES).await?;
    validate_contract(&body)?;
    ensure_bound_worker(bound_worker, body.worker_id)?;
    let worker_id = bound_worker.as_uuid();
    let now = state.auth().now();
    let expected_commit = state.config().expected_commit().map(str::to_owned);
    let stale_build = build_is_stale(&body.build_commit, expected_commit.as_deref());
    let new_status = runtime_status(body.status);

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| internal_error("worker heartbeat transaction failed", &error))?;
    let worker = load_worker_for_update(&mut tx, worker_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if worker.revoked_at.is_some() {
        let active_command_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM worker_commands WHERE worker_id = $1 \
             AND status IN ('claimed', 'running') ORDER BY id",
        )
        .bind(worker_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| internal_error("worker active lease lookup failed", &error))?;
        tx.commit()
            .await
            .map_err(|error| internal_error("worker heartbeat rollback failed", &error))?;
        let response = HeartbeatResponse {
            server_time: timestamp_from_datetime(now)?,
            desired_state: WorkerDesiredState::Drain,
            lease_ttl_ms: lease_ttl_ms(),
            heartbeat_interval_ms: DEFAULT_HEARTBEAT_INTERVAL_MS,
            claim_wait_max_ms: DEFAULT_CLAIM_WAIT_MAX_MS,
            cancel_requested: active_command_ids
                .into_iter()
                .map(CommandId::from_uuid)
                .collect(),
            protocol_version: WORKER_PROTOCOL_VERSION,
            stale_build: worker.stale_build,
            revoked: true,
            capacity_override: worker
                .capacity_override
                .and_then(|value| u32::try_from(value).ok()),
            build_capacity_override: worker
                .build_capacity_override
                .and_then(|value| u32::try_from(value).ok()),
        };
        return Ok(json_response(StatusCode::OK, &response));
    }

    let refreshed_capabilities = match &body.capabilities {
        Some(capabilities) => {
            let value = serde_json::to_value(capabilities)
                .map_err(|error| internal_error("worker capability encoding failed", &error))?;
            let sanitized = sanitize_json_value(&value, MAX_PAYLOAD_BYTES)?;
            let toolchains_value = serde_json::to_value(&capabilities.toolchains)
                .map_err(|error| internal_error("worker toolchain encoding failed", &error))?;
            Some((
                sanitized,
                sanitize_json_value(&toolchains_value, MAX_PAYLOAD_BYTES)?,
                capabilities.opencode.version.trim().to_owned(),
                derive_capability_tags_for_refresh(
                    capabilities,
                    &worker.platform,
                    worker.arch.as_deref(),
                ),
            ))
        }
        None => None,
    };
    let capacity_slots = i32::try_from(body.load.capacity_slots)
        .map_err(|_| internal_error("worker capacity overflowed", &"capacity"))?;
    let recommended_capacity_slots = optional_capacity_i32(body.load.recommended_capacity_slots)?;
    let build_capacity_slots = optional_capacity_i32(body.load.build_capacity_slots)?;
    // Unlike the static capability set, the probe describes just this heartbeat.
    // No managed runtime between commands means no live status (or old session ids).
    let live = body
        .opencode_live
        .as_ref()
        .map(|live| {
            let value = serde_json::to_value(live)
                .map_err(|error| internal_error("worker live probe encoding failed", &error))?;
            sanitize_json_value(&value, MAX_PAYLOAD_BYTES).map(Json)
        })
        .transpose()?;
    let disk = body.disk.map(Json);
    let update_sql = format!(
        "UPDATE workers SET status = $2, version = COALESCE(NULLIF($3, ''), version), \
         build_commit = COALESCE(NULLIF($4, ''), build_commit), \
         capabilities = (COALESCE($5, capabilities) - 'opencode_live' - 'disk') \
           || CASE WHEN $14::jsonb IS NULL THEN '{{}}'::jsonb ELSE jsonb_build_object('opencode_live', $14::jsonb) END \
           || CASE WHEN $15::jsonb IS NULL THEN '{{}}'::jsonb ELSE jsonb_build_object('disk', $15::jsonb) END, \
         toolchains = COALESCE($6, toolchains), \
         opencode_version = COALESCE($7, opencode_version), \
         capability_tags = COALESCE($13, capability_tags), \
         capacity_slots = $10, \
         recommended_capacity_slots = COALESCE($11, recommended_capacity_slots, $10), \
         build_capacity_slots = COALESCE($12, build_capacity_slots), \
         last_heartbeat_at = $8, stale_build = $9, updated_at = $8 \
         WHERE id = $1 AND revoked_at IS NULL \
         RETURNING {WORKER_SELECT_COLUMNS}"
    );
    let capabilities_arg = refreshed_capabilities
        .as_ref()
        .map(|(c, _, _, _)| Json(c.clone()));
    let toolchains_arg = refreshed_capabilities
        .as_ref()
        .map(|(_, t, _, _)| Json(t.clone()));
    let opencode_arg = refreshed_capabilities
        .as_ref()
        .map(|(_, _, version, _)| version.clone());
    let capability_tags_arg = refreshed_capabilities
        .as_ref()
        .map(|(_, _, _, tags)| tags.clone());
    let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(worker_id)
        .bind(new_status.as_str())
        .bind(body.version.trim())
        .bind(body.build_commit.trim())
        .bind(capabilities_arg)
        .bind(toolchains_arg)
        .bind(opencode_arg)
        .bind(now)
        .bind(stale_build)
        .bind(capacity_slots)
        .bind(recommended_capacity_slots)
        .bind(build_capacity_slots)
        .bind(capability_tags_arg)
        .bind(live)
        .bind(disk)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| internal_error("worker heartbeat update failed", &error))?
        .ok_or_else(|| forbidden_error("Worker registration is revoked."))?;
    let updated = map_worker_row(&row)?;

    if updated.status != worker.status {
        let payload = worker_event_payload(
            updated.id,
            &updated.name,
            &updated.version,
            &updated.build_commit,
            updated.status.as_str(),
            None,
        );
        append_worker_event(
            &mut tx,
            "worker.status_changed",
            updated.id,
            payload,
            "worker.status_changed",
            json!({
                "from_status": worker.status.as_str(),
                "to_status": updated.status.as_str(),
                "used_slots": body.load.used_slots,
                "capacity_slots": updated.capacity_slots,
                "recommended_capacity_slots": updated
                    .recommended_capacity_slots
                    .unwrap_or(updated.capacity_slots),
                "build_capacity_slots": updated.build_capacity_slots,
                "capabilities_digest": body.capabilities_digest,
            }),
            now,
        )
        .await?;
    }
    if updated.stale_build && !worker.stale_build {
        let payload = worker_event_payload(
            updated.id,
            &updated.name,
            &updated.version,
            &updated.build_commit,
            updated.status.as_str(),
            Some(true),
        );
        append_worker_event(
            &mut tx,
            "worker.stale_build",
            updated.id,
            payload,
            "worker.stale_build",
            json!({
                "build_commit": updated.build_commit,
                "stale_build": true,
            }),
            now,
        )
        .await?;
    }

    let mut cancel_requested = Vec::new();
    let projects: Vec<_> = principal.project_ids.iter().map(|p| p.as_uuid()).collect();
    let teams = principal.allowed_team_ids();
    for lease in &body.active_leases {
        let active: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM worker_commands c
             WHERE c.id=$1 AND c.worker_id=$2 AND c.lease_id=$3 AND c.status IN ('claimed','running')
               AND command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,$7) > $4
               AND c.project_id=ANY($6)
               AND ($5::uuid[] IS NULL OR (c.kind IN ('run_task','merge_run') AND EXISTS(
                   SELECT 1 FROM tasks t JOIN runs r ON r.task_id=t.id AND r.id=c.run_id
                   WHERE t.id=c.task_id AND t.project_id=c.project_id AND t.deleted_at IS NULL
                     AND t.team_id=ANY($5) AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $5)))
               AND (c.kind <> 'capture.chat' OR $8))",
        )
        .bind(lease.command_id.as_uuid())
        .bind(worker_id)
        .bind(lease.lease_id.as_uuid())
        .bind(now)
        .bind(teams.as_deref())
        .bind(&projects)
        .bind(crate::queue::DEFAULT_LEASE_TTL)
        .bind(super::conversation::may_execute(&principal))
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| internal_error("worker lease lookup failed", &error))?;
        if !active {
            cancel_requested.push(lease.command_id);
        }
    }
    let deploy_draining = crate::supervisor::deploy_draining_in_tx(&mut tx)
        .await
        .map_err(|error| internal_error("worker deploy drain lookup failed", &error))?;
    tx.commit()
        .await
        .map_err(|error| internal_error("worker heartbeat commit failed", &error))?;
    crate::supervisor::wake(crate::supervisor::WakeReason::WorkerCapacity);

    let response = HeartbeatResponse {
        server_time: timestamp_from_datetime(now)?,
        desired_state: desired_state_for(updated.status, false, deploy_draining),
        lease_ttl_ms: lease_ttl_ms(),
        heartbeat_interval_ms: DEFAULT_HEARTBEAT_INTERVAL_MS,
        claim_wait_max_ms: DEFAULT_CLAIM_WAIT_MAX_MS,
        cancel_requested,
        protocol_version: WORKER_PROTOCOL_VERSION,
        stale_build: updated.stale_build,
        revoked: false,
        capacity_override: updated
            .capacity_override
            .and_then(|value| u32::try_from(value).ok()),
        build_capacity_override: updated
            .build_capacity_override
            .and_then(|value| u32::try_from(value).ok()),
    };
    Ok(json_response(StatusCode::OK, &response))
}

fn advertised_command_kinds(capabilities: &Value) -> Option<BTreeSet<String>> {
    let kinds = capabilities.get("command_kinds")?.as_array()?;
    let set: BTreeSet<String> = kinds
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    (!set.is_empty()).then_some(set)
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn claim(
    State(state): State<AppState>,
    principal: Principal,
    _context: RequestContext,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let bound_worker = require_bound_worker(&principal)?;
    require_protocol_header(request.headers())?;
    let body: ClaimRequest = read_json_body(request, MAX_WORKER_CONTROL_BODY_BYTES).await?;
    validate_contract(&body)?;
    ensure_bound_worker(bound_worker, body.worker_id)?;
    let worker_id = bound_worker.as_uuid();
    ensure_worker_not_revoked(&state, worker_id).await?;
    let deploy_draining = crate::supervisor::deploy_drain_active(state.pool())
        .await
        .map_err(|error| internal_error("worker deploy drain lookup failed", &error))?;
    if deploy_draining {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let worker = load_worker(&state, worker_id).await?;
    let advertised = advertised_command_kinds(&worker.capabilities);
    let mut supported_kinds = Vec::new();
    let mut kind_whitelist = Vec::new();
    let mut design_supported = false;
    let mut generate_supported = false;
    let mut seen = BTreeSet::new();
    for kind in &body.supported_kinds {
        if matches!(kind, CommandKind::DesignRender) {
            let advertised_ok = advertised
                .as_ref()
                .is_none_or(|advertised| advertised.contains("design.render"));
            if advertised_ok {
                design_supported = true;
            }
            continue;
        }
        if matches!(kind, CommandKind::DesignGenerate) {
            let advertised_ok = advertised
                .as_ref()
                .is_none_or(|advertised| advertised.contains("design.generate"));
            if advertised_ok {
                generate_supported = true;
            }
            continue;
        }
        let (wire, queue_kind) = match kind {
            CommandKind::RunTask => ("run_task", QueueCommandKind::RunTask),
            CommandKind::MergeRun => ("merge_run", QueueCommandKind::MergeRun),
            CommandKind::Opencode
            | CommandKind::Command
            | CommandKind::Git
            | CommandKind::WorkerUpdate => continue,
            CommandKind::DesignRender | CommandKind::DesignGenerate => unreachable!(),
        };
        if advertised
            .as_ref()
            .is_some_and(|advertised| !advertised.contains(wire))
        {
            continue;
        }
        if seen.insert(wire) {
            supported_kinds.push(queue_kind);
            kind_whitelist.push(wire.to_owned());
        }
    }
    // Both design command kinds are project-wide, including mixed task/design claims.
    design_supported &= principal.team_ids.is_empty();
    generate_supported &= principal.team_ids.is_empty();
    if design_supported {
        kind_whitelist.push("design.render".to_owned());
    }
    if generate_supported {
        kind_whitelist.push("design.generate".to_owned());
    }
    let allowed_project_ids: Vec<Uuid> = principal
        .project_ids
        .iter()
        .map(|project_id| project_id.as_uuid())
        .collect();
    let allowed_team_ids = principal.allowed_team_ids();
    let now = state.auth().now();
    // Run the same sweep as the supervisor once, before any kind can consume a slot.
    let service = QueueService::with_config(
        state.pool().clone(),
        crate::queue::QueueConfig {
            recover_expired_before_claim: false,
            ..Default::default()
        },
    );
    service
        .recover_expired(now)
        .await
        .map_err(worker_error_response)?;
    // Deterministic AI generation commands take precedence over legacy explicit render jobs so a
    // worker advertising both kinds always executes queued/retried generation for new studies.
    if generate_supported && !allowed_project_ids.is_empty() {
        match crate::design::generation::claim_design_generate_if_next(
            &state,
            worker_id,
            &allowed_project_ids,
            allowed_team_ids.as_deref(),
            &kind_whitelist,
            body.available_slots,
            now,
        )
        .await
        {
            Ok(Some(claimed)) => {
                crate::supervisor::wake(crate::supervisor::WakeReason::WorkerCapacity);
                let envelope = build_design_generate_envelope(&claimed)?;
                return Ok(json_response(
                    StatusCode::OK,
                    &ClaimResponse { command: envelope },
                ));
            }
            Ok(None) => {}
            Err(error) => return Err(worker_error_response(error)),
        }
    }
    if design_supported && !allowed_project_ids.is_empty() {
        match design_worker::claim_design_render_if_next(
            &state,
            worker_id,
            &allowed_project_ids,
            &kind_whitelist,
            body.available_slots,
            now,
        )
        .await
        {
            Ok(Some(claimed)) => {
                crate::supervisor::wake(crate::supervisor::WakeReason::WorkerCapacity);
                let envelope = build_design_render_envelope(&claimed)?;
                return Ok(json_response(
                    StatusCode::OK,
                    &ClaimResponse { command: envelope },
                ));
            }
            Ok(None) => {}
            Err(error) => return Err(worker_error_response(error)),
        }
    }
    if supported_kinds.is_empty() {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let claimed = match service
        .claim_next_with_team_allowlist(
            &crate::queue::ClaimContext {
                worker_id,
                allowed_project_ids,
                supported_kinds,
                available_slots: body.available_slots,
                now,
            },
            allowed_team_ids.as_deref(),
        )
        .await
    {
        Ok(Some(claimed)) => claimed,
        Ok(None) => return Ok(StatusCode::NO_CONTENT.into_response()),
        Err(error) => {
            let mapped = worker_error_response(error);
            return Err(mapped);
        }
    };
    crate::supervisor::wake(crate::supervisor::WakeReason::WorkerCapacity);
    match build_command_envelope(&state, &service, &claimed, allowed_team_ids.as_deref(), now).await
    {
        Ok(envelope) => {
            let response = ClaimResponse { command: envelope };
            Ok(json_response(StatusCode::OK, &response))
        }
        Err(error) => {
            let release = ReleaseLeaseRequest {
                command_id: claimed.command.id,
                worker_id,
                lease_id: claimed.lease_id,
                lease_token: claimed.lease_token.clone(),
                now,
            };
            if let Err(release_error) = service.release_lease(&release).await {
                tracing::warn!(
                    error = %redact_log_message(&release_error.to_string()),
                    "failed to release lease after worker payload build error"
                );
            }
            Err(error)
        }
    }
}

#[derive(Debug, Default, serde::Deserialize)]
pub(crate) struct LeaseHeartbeatQuery {
    /// Optional model phase checkpoint (`agent` or `reviewer`).
    phase: Option<String>,
}

pub(crate) async fn lease_heartbeat(
    State(state): State<AppState>,
    principal: Principal,
    Path(lease_id_raw): Path<String>,
    Query(query): Query<LeaseHeartbeatQuery>,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let bound_worker = require_bound_worker(&principal)?;
    require_protocol_header(request.headers())?;
    let lease_id = parse_path_uuid(&lease_id_raw)?;
    let body: LeaseExtendRequest = read_json_body(request, MAX_WORKER_CONTROL_BODY_BYTES).await?;
    validate_contract(&body)?;
    if let Some(phase) = query.phase.as_deref()
        && !matches!(phase, "agent" | "reviewer")
    {
        return Err(validation_failed_error(vec![ValidationIssue::body(
            "/phase",
            "unknown_phase",
            "Phase must be agent or reviewer.",
        )]));
    }
    ensure_bound_worker(bound_worker, body.worker_id)?;
    let worker_id = bound_worker.as_uuid();
    ensure_worker_not_revoked(&state, worker_id).await?;
    let (command_id, command_kind, project): (Uuid, String, Uuid) = sqlx::query_as(
        "SELECT id, kind, project_id FROM worker_commands WHERE lease_id = $1 AND worker_id = $2 \
         ORDER BY updated_at DESC, id DESC LIMIT 1",
    )
    .bind(lease_id)
    .bind(worker_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| internal_error("lease command lookup failed", &error))?
    .ok_or_else(lease_lost_error)?;
    check_command_scope(&principal, &command_kind, project)?;
    check_command_teams(state.pool(), &principal, command_id).await?;
    let service = QueueService::new(state.pool().clone());
    let now = state.auth().now();
    if command_kind == "design.render" {
        let renewal = design_worker::renew_design_render_lease(
            &state,
            command_id,
            worker_id,
            lease_id,
            &body.lease_token,
            Some(body.extend_ms),
            now,
        )
        .await
        .map_err(worker_error_response)?;
        let response = LeaseExtendResponse {
            lease_id: LeaseId::from_uuid(renewal.lease_id),
            expires_at: timestamp_from_datetime(renewal.expires_at)?,
        };
        return Ok(json_response(StatusCode::OK, &response));
    }
    if command_kind == "design.generate" {
        let renewal = crate::design::generation::renew_design_generation_lease(
            &state,
            command_id,
            worker_id,
            lease_id,
            &body.lease_token,
            Some(body.extend_ms),
            now,
        )
        .await
        .map_err(worker_error_response)?;
        let response = LeaseExtendResponse {
            lease_id: LeaseId::from_uuid(renewal.lease_id),
            expires_at: timestamp_from_datetime(renewal.expires_at)?,
        };
        return Ok(json_response(StatusCode::OK, &response));
    }
    let renewal = service
        .renew_lease_with_phase(
            &RenewLeaseRequest {
                command_id,
                worker_id,
                lease_id,
                lease_token: body.lease_token,
                extend_ms: Some(body.extend_ms),
                now,
            },
            query.phase.as_deref(),
        )
        .await
        .map_err(worker_error_response)?;
    let response = LeaseExtendResponse {
        lease_id: LeaseId::from_uuid(renewal.lease_id),
        expires_at: timestamp_from_datetime(renewal.expires_at)?,
    };
    Ok(json_response(StatusCode::OK, &response))
}

fn check_command_scope(principal: &Principal, kind: &str, project: Uuid) -> ApiResult<()> {
    // Capture turns have a fixed deadline and a dedicated private result endpoint.
    // They never accept lease extensions, public events or generic command results.
    if kind == "capture.chat" {
        return Err(ApiError::not_found());
    }
    if !principal
        .project_ids
        .iter()
        .any(|id| id.as_uuid() == project)
        || (matches!(kind, "design.generate" | "design.render") && !principal.team_ids.is_empty())
    {
        return Err(ApiError::not_found());
    }
    Ok(())
}

async fn scoped_command_kind(
    state: &AppState,
    principal: &Principal,
    id: Uuid,
) -> ApiResult<Option<String>> {
    let row: Option<(String, Uuid)> =
        sqlx::query_as("SELECT kind, project_id FROM worker_commands WHERE id=$1")
            .bind(id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| internal_error("command kind lookup failed", &error))?;
    if let Some((kind, project)) = row {
        check_command_scope(principal, &kind, project)?;
        check_command_teams(state.pool(), principal, id).await?;
        return Ok(Some(kind));
    }
    Ok(None)
}

pub(crate) async fn command_events(
    State(state): State<AppState>,
    principal: Principal,
    Path(command_id_raw): Path<String>,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let bound_worker = require_bound_worker(&principal)?;
    require_protocol_header(request.headers())?;
    let command_id = parse_path_uuid(&command_id_raw)?;
    let body: WorkerEventBatchRequest =
        read_json_body(request, MAX_WORKER_LARGE_BODY_BYTES).await?;
    validate_contract(&body)?;
    ensure_bound_worker(bound_worker, body.worker_id)?;
    let worker_id = bound_worker.as_uuid();
    ensure_worker_not_revoked(&state, worker_id).await?;
    let mut events = Vec::with_capacity(body.events.len());
    for event in &body.events {
        events.push(WorkerEventInput {
            worker_seq: event.worker_seq,
            event_type: event.event_type.as_str().to_owned(),
            occurred_at: datetime_from_timestamp(event.occurred_at)?,
            payload: event.payload.clone(),
        });
    }
    let command_kind = scoped_command_kind(&state, &principal, command_id).await?;
    let service = QueueService::new(state.pool().clone());
    let now = state.auth().now();
    let request = AppendWorkerEventsRequest {
        command_id,
        worker_id,
        lease_id: body.lease_id.as_uuid(),
        lease_token: body.lease_token,
        events,
        now,
    };
    let ack = if command_kind.as_deref() == Some("design.render") {
        design_worker::append_design_render_events(&state, &request)
            .await
            .map_err(worker_error_response)?
    } else if command_kind.as_deref() == Some("design.generate") {
        crate::design::generation::append_design_generation_events(&state, &request)
            .await
            .map_err(worker_error_response)?
    } else {
        service
            .append_worker_events(&request)
            .await
            .map_err(worker_error_response)?
    };
    let response = WorkerEventBatchResponse {
        accepted_up_to: ack.accepted_up_to,
    };
    Ok(json_response(StatusCode::OK, &response))
}

fn result_status_wire(status: CommandCompletionStatus) -> CommandResultStatus {
    match status {
        CommandCompletionStatus::Succeeded => CommandResultStatus::Succeeded,
        CommandCompletionStatus::Failed => CommandResultStatus::Failed,
        CommandCompletionStatus::Cancelled => CommandResultStatus::Cancelled,
    }
}

fn result_matches_command_kind(kind: QueueCommandKind, result: &CommandResultPayload) -> bool {
    matches!(
        (kind, result),
        (QueueCommandKind::RunTask, CommandResultPayload::RunTask(_))
            | (
                QueueCommandKind::MergeRun,
                CommandResultPayload::MergeRun(_)
            )
    )
}

fn design_result_matches_kind(result: &CommandResultPayload) -> bool {
    matches!(result, CommandResultPayload::DesignRender(_))
}

fn design_generate_result_matches_kind(result: &CommandResultPayload) -> bool {
    matches!(result, CommandResultPayload::DesignGenerate(_))
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn command_result(
    State(state): State<AppState>,
    principal: Principal,
    Path(command_id_raw): Path<String>,
    request: axum::extract::Request,
) -> ApiResult<Response> {
    let bound_worker = require_bound_worker(&principal)?;
    require_protocol_header(request.headers())?;
    let command_id = parse_path_uuid(&command_id_raw)?;
    let body: CommandResultRequest = read_json_body(request, MAX_WORKER_LARGE_BODY_BYTES).await?;
    validate_contract(&body)?;
    ensure_bound_worker(bound_worker, body.worker_id)?;
    let worker_id = bound_worker.as_uuid();
    ensure_worker_not_revoked(&state, worker_id).await?;
    let command_kind = scoped_command_kind(&state, &principal, command_id).await?;
    let Some(command_kind) = command_kind else {
        return Err(ApiError::not_found());
    };
    let result_json = body
        .result
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| internal_error("result payload encoding failed", &error))?;
    let error_json = body
        .error
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| internal_error("result error encoding failed", &error))?;
    let usage_json = body
        .usage
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| internal_error("result usage encoding failed", &error))?;
    let mut artifacts_json = Vec::with_capacity(body.artifacts.len());
    for artifact in &body.artifacts {
        artifacts_json.push(
            serde_json::to_value(artifact)
                .map_err(|error| internal_error("result artifact encoding failed", &error))?,
        );
    }
    let completion_status = match body.status {
        CommandResultStatus::Succeeded => CommandCompletionStatus::Succeeded,
        CommandResultStatus::Failed => CommandCompletionStatus::Failed,
        CommandResultStatus::Cancelled => CommandCompletionStatus::Cancelled,
    };
    let now = state.auth().now();
    let completion_request = CompleteCommandRequest {
        command_id,
        worker_id,
        lease_id: body.lease_id.as_uuid(),
        lease_token: body.lease_token,
        idempotency_key: Some(body.idempotency_key.clone()),
        status: completion_status,
        result: result_json,
        error: error_json,
        usage: usage_json,
        artifacts: artifacts_json,
        started_at: Some(datetime_from_timestamp(body.started_at)?),
        finished_at: Some(datetime_from_timestamp(body.finished_at)?),
        now,
    };
    let outcome = if command_kind == "design.render" {
        if let Some(result) = &body.result
            && !design_result_matches_kind(result)
        {
            return Err(validation_failed_error(vec![ValidationIssue::body(
                "/result",
                "invalid_value",
                "Result payload does not match the command kind.",
            )]));
        }
        design_worker::complete_design_render_command(&state, &completion_request)
            .await
            .map_err(worker_error_response)?
    } else if command_kind == "design.generate" {
        if let Some(result) = &body.result
            && !design_generate_result_matches_kind(result)
        {
            return Err(validation_failed_error(vec![ValidationIssue::body(
                "/result",
                "invalid_value",
                "Result payload does not match the command kind.",
            )]));
        }
        crate::design::generation::complete_design_generate_command(&state, &completion_request)
            .await
            .map_err(worker_error_response)?
    } else {
        let service = QueueService::new(state.pool().clone());
        let Some(command) = service
            .get_command(command_id)
            .await
            .map_err(worker_error_response)?
        else {
            return Err(ApiError::not_found());
        };
        if command.worker_id != Some(worker_id) || command.lease_id != Some(body.lease_id.as_uuid())
        {
            return Err(lease_lost_error());
        }
        if let Some(result) = &body.result
            && !result_matches_command_kind(command.kind, result)
        {
            return Err(validation_failed_error(vec![ValidationIssue::body(
                "/result",
                "invalid_value",
                "Result payload does not match the command kind.",
            )]));
        }
        service
            .complete_command(&completion_request, state.worker_completion_hook())
            .await
            .map_err(worker_error_response)?
    };
    crate::supervisor::wake(crate::supervisor::WakeReason::CommandCompleted);
    let response = CommandResultResponse {
        command_id: CommandId::from_uuid(outcome.command_id),
        status: result_status_wire(outcome.status),
        recorded_at: timestamp_from_datetime(outcome.recorded_at)?,
    };
    Ok(json_ok_response(&response, outcome.replayed))
}
