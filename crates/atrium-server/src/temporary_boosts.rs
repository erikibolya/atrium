//! Temporary externalist boost modes (P9-11): Duration / TaskSet / Auto.
//!
//! Additive to the existing `capacity_slots` budget boosts (`budgets::boosts`). A boost stores its
//! immutable mode/snapshot/ceiling, grants temporary agent rows under the deterministic
//! `atrium_core::temporary_boost` plan (reviewer lane reserved, worker lane cap, fair-share and
//! per-project caps), and is settled by an idempotent reaper. Permanent agents are never edited.

#![allow(clippy::doc_markdown)]

use std::collections::BTreeMap;
use std::time::Duration;

use atrium_contracts::ids::{
    AccountId, ProjectId, RunId, TaskId, TeamId, TemporaryAgentBoostId, TemporaryAgentId,
};
use atrium_contracts::temporary_boosts::{
    MAX_TEMPORARY_AGENTS_PER_BOOST, TemporaryAgentBoostListView, TemporaryAgentBoostMode,
    TemporaryAgentBoostPreviewView, TemporaryAgentBoostRole, TemporaryAgentBoostStartRequest,
    TemporaryAgentBoostStartResponse, TemporaryAgentBoostStatus, TemporaryAgentBoostStopResponse,
    TemporaryAgentBoostView, TemporaryAgentView,
};
use atrium_contracts::validation::Validate;
use atrium_core::temporary_boost::{
    DEFAULT_WORKER_LANE_CAPACITY, MAX_TEMPORARY_AGENTS_PER_PROJECT, REVIEWER_RESERVED_LANES,
    TemporaryBoostPlanInput, TemporaryBoostRoleAllocation, distribute_demand, distribute_roles,
    plan_temporary_boost,
};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::{Value, json};
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{authorize_project, require_actor};
use crate::api::http::{
    body_validation_failed, database_error, json_ok, parse_path_uuid, read_json_body,
    timestamp_from_datetime,
};
use crate::auth::Principal;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Environment variable configuring the periodic temporary-boost reaper interval (ms).
pub const TEMPORARY_BOOST_REAPER_INTERVAL_ENV: &str =
    "ATRIUM_TEMPORARY_AGENT_BOOST_REAPER_INTERVAL_MS";
/// Default reaper interval (60 seconds).
pub const DEFAULT_TEMPORARY_BOOST_REAPER_INTERVAL_MS: u64 = 60_000;
/// Worker heartbeat freshness window used for lane capacity.
const WORKER_FRESH_SECONDS: f64 = 120.0;
/// Advisory-lock key serializing boost capacity decisions and stop operations.
const BOOST_WRITER_LOCK_SQL: &str =
    "SELECT pg_advisory_xact_lock(hashtext('temporary-agent-boost-writer'))";

/// Parses reaper interval; `None`/empty default, `0` disables.
#[must_use]
pub fn parse_reaper_interval(raw: Option<&str>) -> Option<Duration> {
    match raw.map(str::trim) {
        None | Some("") => Some(Duration::from_millis(
            DEFAULT_TEMPORARY_BOOST_REAPER_INTERVAL_MS,
        )),
        Some("0") => None,
        Some(value) => value
            .parse::<u64>()
            .ok()
            .map(|millis| Duration::from_millis(millis.max(1))),
    }
}

fn map_db<T>(result: Result<T, sqlx::Error>) -> ApiResult<T> {
    result.map_err(|error| database_error(&error))
}

async fn settle_active_boosts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> ApiResult<u64> {
    let expired = map_db(
        sqlx::query(
            "UPDATE temporary_agent_boosts \
             SET status = 'expired', status_changed_at = $1, last_evaluated_at = $1, updated_at = $1 \
             WHERE status = 'active' AND mode IN ('duration', 'auto') \
               AND expires_at IS NOT NULL AND expires_at <= $1",
        )
        .bind(now)
        .execute(tx.as_mut())
        .await,
    )?
    .rows_affected();
    let completed = map_db(
        sqlx::query(
            "UPDATE temporary_agent_boosts b \
             SET status = 'completed', completed_at = $1, status_changed_at = $1, \
                 last_evaluated_at = $1, updated_at = $1 \
             WHERE b.status = 'active' AND b.mode = 'taskset' \
               AND NOT EXISTS ( \
                   SELECT 1 FROM unnest(b.task_set_task_ids) AS tid \
                   JOIN tasks t ON t.id = tid \
                   WHERE t.deleted_at IS NULL \
                     AND t.status NOT IN ('done', 'blocked', 'cancelled'))",
        )
        .bind(now)
        .execute(tx.as_mut())
        .await,
    )?
    .rows_affected();
    map_db(
        sqlx::query(
            "UPDATE temporary_agent_boost_agents a \
             SET status = 'released', released_at = $1 \
             WHERE a.status = 'active' \
               AND EXISTS (SELECT 1 FROM temporary_agent_boosts b \
                           WHERE b.id = a.boost_id AND b.status <> 'active')",
        )
        .bind(now)
        .execute(tx.as_mut())
        .await,
    )?;
    Ok(expired.saturating_add(completed))
}

async fn resolve_team_id_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    requested: Option<Uuid>,
) -> ApiResult<Option<Uuid>> {
    let Some(team_id) = requested else {
        let default_team: Option<Uuid> = map_db(
            sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default LIMIT 1")
                .bind(project_id)
                .fetch_optional(tx.as_mut())
                .await,
        )?;
        return Ok(default_team);
    };
    let exists: Option<i32> = map_db(
        sqlx::query_scalar("SELECT 1 FROM teams WHERE id = $1 AND project_id = $2")
            .bind(team_id)
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await,
    )?;
    if exists.is_none() {
        return Err(ApiError::new(
            ErrorCode::ValidationFailed,
            "Team does not belong to this project.",
        )
        .with_details(json!({"reason": "team_not_in_project"})));
    }
    Ok(Some(team_id))
}

async fn worker_lane_capacity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    now: OffsetDateTime,
) -> ApiResult<u32> {
    let raw: i64 = map_db(
        sqlx::query_scalar(
            "SELECT COALESCE(SUM(LEAST(capacity_slots, COALESCE(capacity_override, capacity_slots))), 0)::bigint \
             FROM workers \
             WHERE revoked_at IS NULL AND last_heartbeat_at IS NOT NULL \
               AND last_heartbeat_at > $1 - make_interval(secs => $2)",
        )
        .bind(now)
        .bind(WORKER_FRESH_SECONDS)
        .fetch_one(tx.as_mut())
        .await,
    )?;
    if raw <= 0 {
        Ok(DEFAULT_WORKER_LANE_CAPACITY)
    } else {
        Ok(u32::try_from(raw).unwrap_or(u32::MAX))
    }
}

async fn active_temporary_agents_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Option<Uuid>,
) -> ApiResult<u32> {
    let raw: i64 = map_db(
        sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM temporary_agent_boost_agents a \
             JOIN temporary_agent_boosts b ON b.id = a.boost_id \
             WHERE a.status = 'active' AND b.status = 'active' \
               AND ($1::uuid IS NULL OR a.project_id = $1)",
        )
        .bind(project_id)
        .fetch_one(tx.as_mut())
        .await,
    )?;
    Ok(u32::try_from(raw.max(0)).unwrap_or(u32::MAX))
}

async fn permanent_agents_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Option<Uuid>,
) -> ApiResult<u32> {
    let raw: i64 = map_db(
        sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM agent_instances \
             WHERE status = 'active' AND ($1::uuid IS NULL OR project_id = $1)",
        )
        .bind(project_id)
        .fetch_one(tx.as_mut())
        .await,
    )?;
    Ok(u32::try_from(raw.max(0)).unwrap_or(u32::MAX))
}

async fn other_ready_projects_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<u32> {
    let raw: i64 = map_db(
        sqlx::query_scalar(
            "SELECT COUNT(*)::bigint FROM projects p \
             WHERE p.status = 'active' AND p.deleted_at IS NULL AND p.id <> $1 \
               AND EXISTS (SELECT 1 FROM tasks t \
                           WHERE t.project_id = p.id AND t.status = 'ready' \
                             AND t.deleted_at IS NULL)",
        )
        .bind(project_id)
        .fetch_one(tx.as_mut())
        .await,
    )?;
    Ok(u32::try_from(raw.max(0)).unwrap_or(u32::MAX))
}

async fn role_demand_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Vec<TemporaryBoostRoleAllocation>> {
    let rows = map_db(
        sqlx::query(
            "SELECT COALESCE(role_key, 'programmer') AS role_key, COUNT(*)::bigint AS demand \
             FROM tasks \
             WHERE project_id = $1 AND status = 'ready' AND deleted_at IS NULL \
             GROUP BY 1 ORDER BY demand DESC, role_key ASC",
        )
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let mut demand = Vec::with_capacity(rows.len());
    for row in &rows {
        let role_key: String = row
            .try_get("role_key")
            .map_err(|_| ApiError::internal_error())?;
        let count: i64 = row
            .try_get("demand")
            .map_err(|_| ApiError::internal_error())?;
        demand.push(TemporaryBoostRoleAllocation {
            role_key,
            agents: u32::try_from(count.max(0)).unwrap_or(u32::MAX),
        });
    }
    Ok(demand)
}

async fn role_demand_deficits_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Vec<TemporaryBoostRoleAllocation>> {
    let ready_rows = map_db(
        sqlx::query(
            "SELECT COALESCE(role_key, 'programmer') AS role_key, COUNT(*)::bigint AS demand \
             FROM tasks \
             WHERE project_id = $1 AND status = 'ready' AND deleted_at IS NULL \
             GROUP BY 1",
        )
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let temp_rows = map_db(
        sqlx::query(
            "SELECT role_key, COUNT(*)::bigint AS active \
             FROM temporary_agent_boost_agents \
             WHERE project_id = $1 AND status = 'active' GROUP BY 1",
        )
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let permanent_rows = map_db(
        sqlx::query(
            "SELECT COALESCE(role_key, 'programmer') AS role_key, COUNT(*)::bigint AS active \
             FROM agent_instances \
             WHERE project_id = $1 AND status = 'active' GROUP BY 1",
        )
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let mut active_by_role: BTreeMap<String, i64> = BTreeMap::new();
    for row in temp_rows.iter().chain(permanent_rows.iter()) {
        let role_key: String = row
            .try_get("role_key")
            .map_err(|_| ApiError::internal_error())?;
        let count: i64 = row
            .try_get("active")
            .map_err(|_| ApiError::internal_error())?;
        *active_by_role.entry(role_key).or_insert(0) += count.max(0);
    }
    let mut deficits = Vec::new();
    for row in &ready_rows {
        let role_key: String = row
            .try_get("role_key")
            .map_err(|_| ApiError::internal_error())?;
        let demand: i64 = row
            .try_get("demand")
            .map_err(|_| ApiError::internal_error())?;
        let covered = active_by_role.get(&role_key).copied().unwrap_or(0);
        let deficit = demand.saturating_sub(covered);
        if deficit > 0 {
            deficits.push(TemporaryBoostRoleAllocation {
                role_key,
                agents: u32::try_from(deficit).unwrap_or(u32::MAX),
            });
        }
    }
    deficits.sort_by(|left, right| {
        right
            .agents
            .cmp(&left.agents)
            .then_with(|| left.role_key.cmp(&right.role_key))
    });
    Ok(deficits)
}

fn merge_role_allocations(
    existing: &mut Vec<TemporaryAgentBoostRole>,
    additions: &[TemporaryBoostRoleAllocation],
) {
    for addition in additions {
        if let Some(role) = existing
            .iter_mut()
            .find(|role| role.role_key == addition.role_key)
        {
            role.agents = role.agents.saturating_add(addition.agents);
        } else {
            existing.push(TemporaryAgentBoostRole {
                role_key: addition.role_key.clone(),
                agents: addition.agents,
            });
        }
    }
}

#[allow(clippy::too_many_lines)]
async fn reconcile_auto_boosts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Option<Uuid>,
    now: OffsetDateTime,
) -> ApiResult<u64> {
    let rows = map_db(
        sqlx::query(
            "SELECT id, project_id, ceiling, roles \
             FROM temporary_agent_boosts \
             WHERE status = 'active' AND mode = 'auto' AND expires_at IS NOT NULL \
               AND expires_at > $1 AND ceiling IS NOT NULL \
               AND ($2::uuid IS NULL OR project_id = $2) \
             ORDER BY created_at ASC, id ASC",
        )
        .bind(now)
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let mut added_total = 0_u64;
    for row in &rows {
        let boost_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let project: Uuid = row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?;
        let ceiling_raw: i32 = row
            .try_get("ceiling")
            .map_err(|_| ApiError::internal_error())?;
        let ceiling = u32::try_from(ceiling_raw.max(0)).unwrap_or(0);
        if ceiling == 0 {
            continue;
        }
        let current_raw: i64 = map_db(
            sqlx::query_scalar(
                "SELECT COUNT(*)::bigint FROM temporary_agent_boost_agents \
                 WHERE boost_id = $1 AND status = 'active'",
            )
            .bind(boost_id)
            .fetch_one(tx.as_mut())
            .await,
        )?;
        let current = u32::try_from(current_raw.max(0)).unwrap_or(0);
        let ceiling_remaining = ceiling.saturating_sub(current);
        if ceiling_remaining == 0 {
            continue;
        }
        let deficits = role_demand_deficits_in_tx(tx, project).await?;
        if deficits.is_empty() {
            continue;
        }
        let plan = plan_temporary_boost(&TemporaryBoostPlanInput {
            requested_agents: ceiling,
            max_agents_per_boost: MAX_TEMPORARY_AGENTS_PER_BOOST,
            max_temporary_agents_per_project: MAX_TEMPORARY_AGENTS_PER_PROJECT,
            active_temporary_agents_in_project: active_temporary_agents_in_tx(tx, Some(project))
                .await?,
            permanent_agents_in_project: permanent_agents_in_tx(tx, Some(project)).await?,
            total_permanent_agents: permanent_agents_in_tx(tx, None).await?,
            active_temporary_agents_global: active_temporary_agents_in_tx(tx, None).await?,
            worker_lane_capacity: worker_lane_capacity_in_tx(tx, now).await?,
            reviewer_reserved_lanes: REVIEWER_RESERVED_LANES,
            other_ready_projects: other_ready_projects_in_tx(tx, project).await?,
        });
        let headroom = ceiling_remaining.min(plan.granted_agents);
        if headroom == 0 {
            continue;
        }
        let grants = distribute_demand(&deficits, headroom);
        let added: u32 = grants.iter().map(|role| role.agents).sum();
        if added == 0 {
            continue;
        }
        for role in &grants {
            for index in 0..role.agents {
                let agent_id = Uuid::now_v7();
                let sequence = current + index + 1;
                let name = format!("Temporary {} #{}", role.role_key, sequence);
                map_db(
                    sqlx::query(
                        "INSERT INTO temporary_agent_boost_agents \
                         (id, boost_id, project_id, role_key, name, status, created_at) \
                         VALUES ($1, $2, $3, $4, $5, 'active', $6)",
                    )
                    .bind(agent_id)
                    .bind(boost_id)
                    .bind(project)
                    .bind(&role.role_key)
                    .bind(&name)
                    .bind(now)
                    .execute(tx.as_mut())
                    .await,
                )?;
            }
        }
        let roles_raw: Json<Value> = row
            .try_get("roles")
            .map_err(|_| ApiError::internal_error())?;
        let mut roles: Vec<TemporaryAgentBoostRole> =
            serde_json::from_value(roles_raw.0).map_err(|_| ApiError::internal_error())?;
        merge_role_allocations(&mut roles, &grants);
        let roles_json = serde_json::to_value(&roles).map_err(|_| ApiError::internal_error())?;
        map_db(
            sqlx::query(
                "UPDATE temporary_agent_boosts \
                 SET granted_agents = granted_agents + $2, roles = $3, \
                     last_evaluated_at = $4, updated_at = $4 \
                 WHERE id = $1 AND status = 'active'",
            )
            .bind(boost_id)
            .bind(i32::try_from(added).unwrap_or(8))
            .bind(Json(roles_json))
            .bind(now)
            .execute(tx.as_mut())
            .await,
        )?;
        added_total = added_total.saturating_add(u64::from(added));
    }
    Ok(added_total)
}

async fn resolve_task_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    request: &TemporaryAgentBoostStartRequest,
) -> ApiResult<Vec<Uuid>> {
    let explicit = request.task_ids.as_ref().map_or_else(Vec::new, |ids| {
        ids.iter().map(|id| id.as_uuid()).collect::<Vec<_>>()
    });
    let task_ids = if !explicit.is_empty() {
        explicit
    } else if request.snapshot_claimable_tasks.unwrap_or(false) {
        map_db(
            sqlx::query_scalar(
                "SELECT id FROM tasks WHERE project_id = $1 AND status = 'ready' \
                 AND deleted_at IS NULL ORDER BY id LIMIT 500",
            )
            .bind(project_id)
            .fetch_all(tx.as_mut())
            .await,
        )?
    } else {
        Vec::new()
    };
    if task_ids.is_empty() {
        return Err(ApiError::new(
            ErrorCode::ValidationFailed,
            "TaskSet mode requires at least one task in its immutable snapshot.",
        )
        .with_details(json!({"reason": "empty_task_set"})));
    }
    let found: Vec<Uuid> = map_db(
        sqlx::query_scalar(
            "SELECT id FROM tasks WHERE project_id = $1 AND deleted_at IS NULL AND id = ANY($2)",
        )
        .bind(project_id)
        .bind(&task_ids)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    if found.len() != task_ids.len() {
        return Err(ApiError::new(
            ErrorCode::ValidationFailed,
            "Some TaskSet snapshot tasks do not belong to this project.",
        )
        .with_details(json!({"reason": "task_not_in_project"})));
    }
    Ok(task_ids)
}

#[allow(clippy::too_many_lines)]
async fn compute_preview_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    team_id: Option<Uuid>,
    request: &TemporaryAgentBoostStartRequest,
    now: OffsetDateTime,
) -> ApiResult<TemporaryAgentBoostPreviewView> {
    let roles: Vec<TemporaryBoostRoleAllocation> = request
        .roles
        .iter()
        .map(|role| TemporaryBoostRoleAllocation {
            role_key: role.role_key.trim().to_owned(),
            agents: role.agents,
        })
        .collect();
    let requested_agents = match request.mode {
        TemporaryAgentBoostMode::Auto => request.ceiling.unwrap_or(0),
        TemporaryAgentBoostMode::Duration | TemporaryAgentBoostMode::Taskset => {
            roles.iter().map(|role| role.agents).sum()
        }
    };
    let task_ids = if request.mode == TemporaryAgentBoostMode::Taskset {
        resolve_task_snapshot_in_tx(tx, project_id, request).await?
    } else {
        Vec::new()
    };
    let plan = plan_temporary_boost(&TemporaryBoostPlanInput {
        requested_agents,
        max_agents_per_boost: MAX_TEMPORARY_AGENTS_PER_BOOST,
        max_temporary_agents_per_project: MAX_TEMPORARY_AGENTS_PER_PROJECT,
        active_temporary_agents_in_project: active_temporary_agents_in_tx(tx, Some(project_id))
            .await?,
        permanent_agents_in_project: permanent_agents_in_tx(tx, Some(project_id)).await?,
        total_permanent_agents: permanent_agents_in_tx(tx, None).await?,
        active_temporary_agents_global: active_temporary_agents_in_tx(tx, None).await?,
        worker_lane_capacity: worker_lane_capacity_in_tx(tx, now).await?,
        reviewer_reserved_lanes: REVIEWER_RESERVED_LANES,
        other_ready_projects: other_ready_projects_in_tx(tx, project_id).await?,
    });
    let role_mix = match request.mode {
        TemporaryAgentBoostMode::Auto => {
            let demand = role_demand_in_tx(tx, project_id).await?;
            distribute_demand(&demand, plan.granted_agents)
        }
        TemporaryAgentBoostMode::Duration | TemporaryAgentBoostMode::Taskset => {
            distribute_roles(&roles, plan.granted_agents)
        }
    };
    let granted_agents: u32 = role_mix.iter().map(|role| role.agents).sum();
    let mut error: Option<String> = None;
    if request.mode == TemporaryAgentBoostMode::Auto && role_mix.is_empty() {
        error = Some("No claimable role demand for an Auto boost.".to_owned());
    }
    let expires_at = match request.mode {
        TemporaryAgentBoostMode::Duration | TemporaryAgentBoostMode::Auto => request
            .duration_minutes
            .map(|minutes| now + time::Duration::minutes(i64::from(minutes))),
        TemporaryAgentBoostMode::Taskset => None,
    };
    let can_start = error.is_none() && granted_agents > 0 && plan.granted_agents > 0;
    Ok(TemporaryAgentBoostPreviewView {
        team_id: team_id.map(TeamId::from_uuid),
        mode: request.mode,
        requested_agents,
        granted_agents,
        capped_agents: requested_agents.saturating_sub(granted_agents),
        capped: granted_agents < requested_agents,
        worker_lane_capacity: plan.worker_lane_capacity,
        reviewer_reserved_lanes: plan.reviewer_reserved_lanes,
        worker_available_slots: plan.worker_available_slots,
        fair_share_limit: plan.fair_share_limit,
        other_ready_projects: plan.other_ready_projects,
        project_temporary_remaining: plan.project_temporary_remaining,
        active_temporary_agents_in_project: plan.active_temporary_agents_in_project,
        permanent_agents_in_project: plan.permanent_agents_in_project,
        role_mix: role_mix
            .into_iter()
            .map(|role| TemporaryAgentBoostRole {
                role_key: role.role_key,
                agents: role.agents,
            })
            .collect(),
        task_ids: task_ids.into_iter().map(TaskId::from_uuid).collect(),
        expires_at: expires_at.map(timestamp_from_datetime).transpose()?,
        can_start,
        warning: plan.warning,
        error,
    })
}

/// Previews the deterministic temporary externalist boost plan without writes.
///
/// # Errors
///
/// Returns validation, not-found or database errors.
pub async fn preview(
    pool: &PgPool,
    project_id: Uuid,
    request: &TemporaryAgentBoostStartRequest,
    now: OffsetDateTime,
) -> ApiResult<TemporaryAgentBoostPreviewView> {
    request.validate().map_err(body_validation_failed)?;
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    settle_active_boosts_in_tx(&mut tx, now).await?;
    let team_id =
        resolve_team_id_in_tx(&mut tx, project_id, request.team_id.map(TeamId::as_uuid)).await?;
    let preview = compute_preview_in_tx(&mut tx, project_id, team_id, request, now).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(preview)
}

/// Starts one bounded temporary externalist boost from the deterministic plan.
///
/// # Errors
///
/// Returns validation/conflict/database errors.
#[allow(clippy::too_many_lines)]
pub async fn start(
    pool: &PgPool,
    project_id: Uuid,
    request: &TemporaryAgentBoostStartRequest,
    actor_account_id: Option<Uuid>,
    now: OffsetDateTime,
) -> ApiResult<TemporaryAgentBoostStartResponse> {
    request.validate().map_err(body_validation_failed)?;
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    map_db(
        sqlx::query(BOOST_WRITER_LOCK_SQL)
            .execute(tx.as_mut())
            .await,
    )?;
    settle_active_boosts_in_tx(&mut tx, now).await?;
    let exists: Option<i32> = map_db(
        sqlx::query_scalar("SELECT 1 FROM projects WHERE id = $1 AND deleted_at IS NULL")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await,
    )?;
    if exists.is_none() {
        return Err(ApiError::not_found());
    }
    let team_id =
        resolve_team_id_in_tx(&mut tx, project_id, request.team_id.map(TeamId::as_uuid)).await?;
    let preview = compute_preview_in_tx(&mut tx, project_id, team_id, request, now).await?;
    if !preview.can_start {
        return Err(ApiError::new(
            ErrorCode::ValidationFailed,
            "The temporary boost could not be started.",
        )
        .with_details(json!({ "preview": preview })));
    }
    let id = Uuid::now_v7();
    let expires_at = match request.mode {
        TemporaryAgentBoostMode::Duration | TemporaryAgentBoostMode::Auto => request
            .duration_minutes
            .map(|minutes| now + time::Duration::minutes(i64::from(minutes))),
        TemporaryAgentBoostMode::Taskset => None,
    };
    let ceiling = if request.mode == TemporaryAgentBoostMode::Auto {
        request
            .ceiling
            .map(i32::try_from)
            .transpose()
            .map_err(|_| ApiError::internal_error())?
    } else {
        None
    };
    let roles_json =
        serde_json::to_value(&preview.role_mix).map_err(|_| ApiError::internal_error())?;
    let task_ids: Vec<Uuid> = preview.task_ids.iter().map(|id| id.as_uuid()).collect();
    map_db(
        sqlx::query(
            "INSERT INTO temporary_agent_boosts \
             (id, project_id, team_id, mode, status, requested_agents, granted_agents, ceiling, \
              roles, task_set_task_ids, warning, created_by, starts_at, expires_at, \
              status_changed_at, last_evaluated_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'active', $5, $6, $7, $8, $9, $10, $11, $12, $13, $12, $12, $12, $12)",
        )
        .bind(id)
        .bind(project_id)
        .bind(team_id)
        .bind(request.mode.as_str())
        .bind(i32::try_from(preview.requested_agents).unwrap_or(8))
        .bind(i32::try_from(preview.granted_agents).unwrap_or(8))
        .bind(ceiling)
        .bind(Json(roles_json))
        .bind(&task_ids)
        .bind(preview.warning.as_deref())
        .bind(actor_account_id)
        .bind(now)
        .bind(expires_at)
        .execute(tx.as_mut())
        .await,
    )?;
    for role in &preview.role_mix {
        for index in 0..role.agents {
            let agent_id = Uuid::now_v7();
            let name = format!("Temporary {} #{}", role.role_key, index + 1);
            map_db(
                sqlx::query(
                    "INSERT INTO temporary_agent_boost_agents \
                     (id, boost_id, project_id, role_key, name, status, created_at) \
                     VALUES ($1, $2, $3, $4, $5, 'active', $6)",
                )
                .bind(agent_id)
                .bind(id)
                .bind(project_id)
                .bind(&role.role_key)
                .bind(&name)
                .bind(now)
                .execute(tx.as_mut())
                .await,
            )?;
        }
    }
    let boosts = load_boosts_in_tx(&mut tx, project_id).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let boost = boosts
        .into_iter()
        .find(|boost| boost.id.as_uuid() == id)
        .ok_or_else(ApiError::internal_error)?;
    Ok(TemporaryAgentBoostStartResponse { boost, preview })
}

async fn load_agents_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<BTreeMap<Uuid, Vec<TemporaryAgentView>>> {
    let rows = map_db(
        sqlx::query(
            "SELECT ta.id, ta.boost_id, ta.role_key, ta.name, ta.status, ta.created_at, \
                    ta.released_at, ar.id AS active_run_id, ar.task_id AS active_task_id \
             FROM temporary_agent_boost_agents ta \
             LEFT JOIN LATERAL ( \
                 SELECT r.id, r.task_id FROM runs r \
                 WHERE r.temporary_agent_id = ta.id \
                   AND r.design_agent_released_at IS NULL \
                   AND r.status IN ('starting', 'running', 'waiting_for_approval') \
                 ORDER BY r.created_at DESC, r.id DESC LIMIT 1 \
             ) ar ON TRUE \
             WHERE ta.project_id = $1 \
             ORDER BY ta.boost_id, ta.created_at ASC, ta.id ASC",
        )
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let mut grouped: BTreeMap<Uuid, Vec<TemporaryAgentView>> = BTreeMap::new();
    for row in &rows {
        let boost_id: Uuid = row
            .try_get("boost_id")
            .map_err(|_| ApiError::internal_error())?;
        let created_at: OffsetDateTime = row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?;
        let released_at: Option<OffsetDateTime> = row
            .try_get("released_at")
            .map_err(|_| ApiError::internal_error())?;
        let active_run_id: Option<Uuid> = row
            .try_get("active_run_id")
            .map_err(|_| ApiError::internal_error())?;
        let active_task_id: Option<Uuid> = row
            .try_get("active_task_id")
            .map_err(|_| ApiError::internal_error())?;
        grouped
            .entry(boost_id)
            .or_default()
            .push(TemporaryAgentView {
                id: TemporaryAgentId::from_uuid(
                    row.try_get("id").map_err(|_| ApiError::internal_error())?,
                ),
                role_key: row
                    .try_get("role_key")
                    .map_err(|_| ApiError::internal_error())?,
                name: row
                    .try_get("name")
                    .map_err(|_| ApiError::internal_error())?,
                status: row
                    .try_get("status")
                    .map_err(|_| ApiError::internal_error())?,
                created_at: timestamp_from_datetime(created_at)?,
                released_at: released_at.map(timestamp_from_datetime).transpose()?,
                active_run_id: active_run_id.map(RunId::from_uuid),
                active_task_id: active_task_id.map(TaskId::from_uuid),
            });
    }
    Ok(grouped)
}

fn parse_mode(raw: &str) -> ApiResult<TemporaryAgentBoostMode> {
    match raw {
        "duration" => Ok(TemporaryAgentBoostMode::Duration),
        "taskset" => Ok(TemporaryAgentBoostMode::Taskset),
        "auto" => Ok(TemporaryAgentBoostMode::Auto),
        _ => Err(ApiError::internal_error()),
    }
}

fn parse_status(raw: &str) -> ApiResult<TemporaryAgentBoostStatus> {
    match raw {
        "active" => Ok(TemporaryAgentBoostStatus::Active),
        "expired" => Ok(TemporaryAgentBoostStatus::Expired),
        "completed" => Ok(TemporaryAgentBoostStatus::Completed),
        "stopped" => Ok(TemporaryAgentBoostStatus::Stopped),
        _ => Err(ApiError::internal_error()),
    }
}

#[allow(clippy::too_many_lines)]
fn map_boost_row(
    row: &PgRow,
    agents: Vec<TemporaryAgentView>,
) -> ApiResult<TemporaryAgentBoostView> {
    let roles_raw: Json<Value> = row
        .try_get("roles")
        .map_err(|_| ApiError::internal_error())?;
    let roles: Vec<TemporaryAgentBoostRole> =
        serde_json::from_value(roles_raw.0).map_err(|_| ApiError::internal_error())?;
    let task_ids_raw: Vec<Uuid> = row
        .try_get("task_set_task_ids")
        .map_err(|_| ApiError::internal_error())?;
    let starts_at: OffsetDateTime = row
        .try_get("starts_at")
        .map_err(|_| ApiError::internal_error())?;
    let expires_at: Option<OffsetDateTime> = row
        .try_get("expires_at")
        .map_err(|_| ApiError::internal_error())?;
    let completed_at: Option<OffsetDateTime> = row
        .try_get("completed_at")
        .map_err(|_| ApiError::internal_error())?;
    let stopped_at: Option<OffsetDateTime> = row
        .try_get("stopped_at")
        .map_err(|_| ApiError::internal_error())?;
    let status_changed_at: OffsetDateTime = row
        .try_get("status_changed_at")
        .map_err(|_| ApiError::internal_error())?;
    let last_evaluated_at: Option<OffsetDateTime> = row
        .try_get("last_evaluated_at")
        .map_err(|_| ApiError::internal_error())?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|_| ApiError::internal_error())?;
    let updated_at: OffsetDateTime = row
        .try_get("updated_at")
        .map_err(|_| ApiError::internal_error())?;
    let mode_raw: String = row
        .try_get("mode")
        .map_err(|_| ApiError::internal_error())?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let team_id: Option<Uuid> = row
        .try_get("team_id")
        .map_err(|_| ApiError::internal_error())?;
    let created_by: Option<Uuid> = row
        .try_get("created_by")
        .map_err(|_| ApiError::internal_error())?;
    let requested: i32 = row
        .try_get("requested_agents")
        .map_err(|_| ApiError::internal_error())?;
    let granted: i32 = row
        .try_get("granted_agents")
        .map_err(|_| ApiError::internal_error())?;
    let ceiling: Option<i32> = row
        .try_get("ceiling")
        .map_err(|_| ApiError::internal_error())?;
    Ok(TemporaryAgentBoostView {
        id: TemporaryAgentBoostId::from_uuid(
            row.try_get("id").map_err(|_| ApiError::internal_error())?,
        ),
        project_id: ProjectId::from_uuid(
            row.try_get("project_id")
                .map_err(|_| ApiError::internal_error())?,
        ),
        team_id: team_id.map(TeamId::from_uuid),
        mode: parse_mode(&mode_raw)?,
        status: parse_status(&status_raw)?,
        requested_agents: u32::try_from(requested.max(0)).unwrap_or(0),
        granted_agents: u32::try_from(granted.max(0)).unwrap_or(0),
        ceiling: ceiling.and_then(|value| u32::try_from(value).ok()),
        roles,
        task_ids: task_ids_raw.into_iter().map(TaskId::from_uuid).collect(),
        warning: row
            .try_get("warning")
            .map_err(|_| ApiError::internal_error())?,
        created_by: created_by.map(AccountId::from_uuid),
        starts_at: timestamp_from_datetime(starts_at)?,
        expires_at: expires_at.map(timestamp_from_datetime).transpose()?,
        completed_at: completed_at.map(timestamp_from_datetime).transpose()?,
        stopped_at: stopped_at.map(timestamp_from_datetime).transpose()?,
        status_changed_at: timestamp_from_datetime(status_changed_at)?,
        last_evaluated_at: last_evaluated_at.map(timestamp_from_datetime).transpose()?,
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
        agents,
    })
}

async fn load_boosts_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Vec<TemporaryAgentBoostView>> {
    let mut agents_by_boost = load_agents_in_tx(tx, project_id).await?;
    let rows = map_db(
        sqlx::query(
            "SELECT id, project_id, team_id, mode, status, requested_agents, granted_agents, \
                    ceiling, roles, task_set_task_ids, warning, created_by, starts_at, expires_at, \
                    completed_at, stopped_at, status_changed_at, last_evaluated_at, created_at, updated_at \
             FROM temporary_agent_boosts WHERE project_id = $1 \
             ORDER BY created_at DESC, id DESC LIMIT 100",
        )
        .bind(project_id)
        .fetch_all(tx.as_mut())
        .await,
    )?;
    let mut boosts = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let agents = agents_by_boost.remove(&id).unwrap_or_default();
        boosts.push(map_boost_row(row, agents)?);
    }
    Ok(boosts)
}

/// Lists boosts for one project and settles expired/completed boundaries first.
///
/// # Errors
///
/// Returns database errors.
pub async fn list(
    pool: &PgPool,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<TemporaryAgentBoostListView> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    settle_active_boosts_in_tx(&mut tx, now).await?;
    let boosts = load_boosts_in_tx(&mut tx, project_id).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let active_agent_count = boosts
        .iter()
        .filter(|boost| boost.status == TemporaryAgentBoostStatus::Active)
        .flat_map(|boost| boost.agents.iter())
        .filter(|agent| agent.status == "active")
        .count();
    let active_agents = u32::try_from(active_agent_count).unwrap_or(u32::MAX);
    Ok(TemporaryAgentBoostListView {
        project_id: ProjectId::from_uuid(project_id),
        active_agents,
        boosts,
    })
}

/// Stops all active boosts in the project, releasing their temporary agents.
///
/// # Errors
///
/// Returns database errors.
pub async fn stop_all(
    pool: &PgPool,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<TemporaryAgentBoostStopResponse> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    map_db(
        sqlx::query(BOOST_WRITER_LOCK_SQL)
            .execute(tx.as_mut())
            .await,
    )?;
    settle_active_boosts_in_tx(&mut tx, now).await?;
    map_db(
        sqlx::query(
            "UPDATE temporary_agent_boosts \
             SET status = 'stopped', stopped_at = $1, status_changed_at = $1, \
                 last_evaluated_at = $1, updated_at = $1 \
             WHERE project_id = $2 AND status = 'active'",
        )
        .bind(now)
        .bind(project_id)
        .execute(tx.as_mut())
        .await,
    )?;
    let released = map_db(
        sqlx::query(
            "UPDATE temporary_agent_boost_agents a \
             SET status = 'released', released_at = $1 \
             WHERE a.status = 'active' \
               AND EXISTS (SELECT 1 FROM temporary_agent_boosts b \
                           WHERE b.id = a.boost_id AND b.status <> 'active')",
        )
        .bind(now)
        .execute(tx.as_mut())
        .await,
    )?
    .rows_affected();
    let boosts = load_boosts_in_tx(&mut tx, project_id).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(TemporaryAgentBoostStopResponse {
        released_agents: u32::try_from(released).unwrap_or(0),
        boosts,
    })
}

/// Settles expired duration/auto boosts and completed TaskSet snapshots.
///
/// # Errors
///
/// Returns database errors.
pub async fn reap(pool: &PgPool, now: OffsetDateTime) -> ApiResult<u64> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    map_db(
        sqlx::query(BOOST_WRITER_LOCK_SQL)
            .execute(tx.as_mut())
            .await,
    )?;
    let settled = settle_active_boosts_in_tx(&mut tx, now).await?;
    let _expanded = reconcile_auto_boosts_in_tx(&mut tx, None, now).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(settled)
}

/// Spawns the periodic temporary-boost reaper unless disabled by configuration.
#[must_use]
pub fn spawn_reaper_loop(state: AppState) -> Option<JoinHandle<()>> {
    let raw = std::env::var(TEMPORARY_BOOST_REAPER_INTERVAL_ENV).ok();
    let interval = parse_reaper_interval(raw.as_deref())?;
    Some(tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match reap(state.pool(), state.auth().now()).await {
                Ok(settled) if settled > 0 => {
                    tracing::info!(settled, "temporary agent boost reaper settled boosts");
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(error = %error, "temporary agent boost reaper failed");
                }
            }
        }
    }))
}

async fn preview_handler(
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
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let body: TemporaryAgentBoostStartRequest = read_json_body(request).await?;
    let view = preview(state.pool(), project_id, &body, state.auth().now()).await?;
    json_ok(&view, None)
}

async fn start_handler(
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
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let body: TemporaryAgentBoostStartRequest = read_json_body(request).await?;
    let response = start(
        state.pool(),
        project_id,
        &body,
        Some(actor.account_id),
        state.auth().now(),
    )
    .await?;
    json_ok(&response, None)
}

async fn list_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectRead,
        &["project:read"],
    )
    .await?;
    let view = list(state.pool(), project_id, state.auth().now()).await?;
    json_ok(&view, None)
}

async fn stop_all_handler(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::ProjectBudgetManage,
        &["project:write"],
    )
    .await?;
    let view = stop_all(state.pool(), project_id, state.auth().now()).await?;
    json_ok(&view, None)
}

/// Returns the temporary externalist boost router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/temporary-agent-boosts",
            get(list_handler).post(start_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/temporary-agent-boosts/preview",
            post(preview_handler),
        )
        .route(
            "/api/v1/projects/{project_id}/temporary-agent-boosts/stop-all",
            post(stop_all_handler),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaper_interval_defaults_disables_and_parses() {
        assert_eq!(
            parse_reaper_interval(None),
            Some(Duration::from_millis(
                DEFAULT_TEMPORARY_BOOST_REAPER_INTERVAL_MS
            ))
        );
        assert_eq!(parse_reaper_interval(Some("0")), None);
        assert_eq!(
            parse_reaper_interval(Some("15")),
            Some(Duration::from_millis(15))
        );
        assert_eq!(parse_reaper_interval(Some("bad")), None);
    }
}
