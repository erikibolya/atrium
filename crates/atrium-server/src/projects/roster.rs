//! Idempotent default project roster bootstrap (roles + team + agent instances).
//!
//! The database trigger introduced by migration `0024_default_project_roster.sql` performs the
//! same bootstrap for every inserted project row (including direct SQL fixtures). This Rust
//! helper runs inside the project-creation transaction as a defensive, idempotent service layer
//! and is reusable by backfill/tests. It never overwrites existing roles, agents or user edits.

use std::collections::BTreeMap;

use atrium_core::roles::{CANONICAL_ROLES, DEFAULT_ROSTER, DEFAULT_ROSTER_TEMPLATE_VERSION};
use serde_json::{Value, json};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::projects::http::database_error;

fn database_error_from(error: &sqlx::Error) -> ApiError {
    database_error(error)
}

async fn ensure_default_team(
    conn: &mut PgConnection,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<Uuid> {
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default LIMIT 1")
            .bind(project_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| database_error_from(&error))?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO teams \
         (id, project_id, name, slug, color, icon, description, preset, is_default, revision, \
          created_at, updated_at) \
         VALUES ($1, $2, 'Development', 'development', '#38bdf8', 'code', NULL, 'development', \
          true, 1, $3, $3) \
         ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(project_id)
    .bind(now)
    .execute(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    let team_id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default LIMIT 1")
            .bind(project_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| database_error_from(&error))?;
    team_id.ok_or_else(ApiError::internal_error)
}

async fn ensure_canonical_roles(
    conn: &mut PgConnection,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    for role in &CANONICAL_ROLES {
        let permissions: BTreeMap<&str, &str> = role.permissions.iter().copied().collect();
        let permissions_value =
            serde_json::to_value(permissions).map_err(|_| ApiError::internal_error())?;
        sqlx::query(
            "INSERT INTO roles \
             (id, project_id, key, name, description, system, status, team_id, agent_name, model, \
              prompt, permissions, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, true, 'active', NULL, $6, NULL, $7, $8, $9, $9) \
             ON CONFLICT (project_id, key) WHERE team_id IS NULL DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(project_id)
        .bind(role.key)
        .bind(role.name)
        .bind(role.description)
        .bind(role.agent_name)
        .bind(role.prompt_template)
        .bind(sqlx::types::Json(permissions_value))
        .bind(now)
        .execute(&mut *conn)
        .await
        .map_err(|error| database_error_from(&error))?;
    }
    Ok(())
}

async fn role_id_for_key(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Uuid,
    role_key: &str,
) -> ApiResult<Option<Uuid>> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM roles WHERE project_id = $1 AND key = $2 AND status = 'active' \
         AND (team_id = $3 OR team_id IS NULL) \
         ORDER BY (team_id = $3) DESC NULLS LAST LIMIT 1",
    )
    .bind(project_id)
    .bind(role_key)
    .bind(team_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    Ok(id)
}

async fn ensure_system_managed_orchestrator(
    conn: &mut PgConnection,
    project_id: Uuid,
    default_team_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let existing: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT id, system_managed FROM agent_instances \
         WHERE project_id = $1 \
           AND (system_managed OR role_key = 'orchestrator' OR role_id IN \
                (SELECT id FROM roles WHERE project_id = $1 AND key = 'orchestrator')) \
         ORDER BY system_managed DESC, (name = 'Aria') DESC, (desk_index = 0) DESC NULLS LAST, \
                  created_at ASC, id ASC \
         LIMIT 1 FOR UPDATE",
    )
    .bind(project_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    if let Some((id, system_managed)) = existing {
        if !system_managed {
            sqlx::query(
                "UPDATE agent_instances SET system_managed = true, updated_at = $3 \
                 WHERE project_id = $1 AND id = $2",
            )
            .bind(project_id)
            .bind(id)
            .bind(now)
            .execute(&mut *conn)
            .await
            .map_err(|error| database_error_from(&error))?;
        }
        return Ok(());
    }
    let Some(role_id) = role_id_for_key(
        conn,
        project_id,
        default_team_id,
        atrium_core::roles::ORCHESTRATOR_ROLE_KEY,
    )
    .await?
    else {
        return Ok(());
    };
    // Pick the next desk when the range is not saturated, otherwise reuse the lowest free desk,
    // and fall back to a NULL desk when every desk index is occupied. The singleton Orchestrator
    // must still be created instead of silently skipping the insert on a desk conflict.
    let next_desk: Option<i32> = sqlx::query_scalar(
        "SELECT CASE \
             WHEN MAX(desk_index) IS NULL THEN 0 \
             WHEN MAX(desk_index) < 100000 THEN MAX(desk_index) + 1 \
             ELSE ( \
                 SELECT gs.d::int FROM generate_series(0, 100000) AS gs(d) \
                 WHERE NOT EXISTS ( \
                     SELECT 1 FROM agent_instances occupied \
                     WHERE occupied.project_id = $1 AND occupied.desk_index = gs.d \
                 ) \
                 ORDER BY gs.d LIMIT 1 \
             ) \
         END \
         FROM agent_instances WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    sqlx::query(
        "INSERT INTO agent_instances \
         (id, project_id, role_id, role_key, team_id, name, status, desk_index, model, avatar, \
          config, system_managed, created_at, updated_at) \
         VALUES ($1, $2, $3, 'orchestrator', $4, 'Aria', 'active', $5, NULL, 'aria', $6, true, \
                 $7, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(project_id)
    .bind(role_id)
    .bind(default_team_id)
    .bind(next_desk)
    .bind(sqlx::types::Json(Value::Object(serde_json::Map::new())))
    .bind(now)
    .execute(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    Ok(())
}

/// Ensures the canonical roles and default roster exist for a project, idempotently.
///
/// Only projects without a bootstrap marker and with zero existing agent instances receive the
/// default agents. Existing roles are preserved via `ON CONFLICT DO NOTHING`; existing/disabled/
/// deleted agents are never modified or recreated after the marker is present.
///
/// # Errors
///
/// Returns an internal/database error when the roster bootstrap queries fail or the default team
/// or canonical role rows cannot be resolved.
pub async fn ensure_default_project_roster(
    conn: &mut PgConnection,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let default_team_id = ensure_default_team(conn, project_id, now).await?;
    ensure_canonical_roles(conn, project_id, now).await?;

    let bootstrapped: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM project_roster_bootstraps WHERE project_id = $1)",
    )
    .bind(project_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    let existing_agents: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_instances WHERE project_id = $1")
            .bind(project_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(|error| database_error_from(&error))?;

    if !bootstrapped && existing_agents == 0 {
        for agent in &DEFAULT_ROSTER {
            let Some(role_id) =
                role_id_for_key(conn, project_id, default_team_id, agent.role_key).await?
            else {
                continue;
            };
            sqlx::query(
                "INSERT INTO agent_instances \
                 (id, project_id, role_id, role_key, team_id, name, status, desk_index, model, \
                  avatar, config, system_managed, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, 'active', $7, NULL, $8, $9, $10, $11, $11) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(project_id)
            .bind(role_id)
            .bind(agent.role_key)
            .bind(default_team_id)
            .bind(agent.name)
            .bind(agent.desk_index)
            .bind(agent.avatar)
            .bind(sqlx::types::Json(Value::Object(serde_json::Map::new())))
            .bind(agent.role_key == atrium_core::roles::ORCHESTRATOR_ROLE_KEY)
            .bind(now)
            .execute(&mut *conn)
            .await
            .map_err(|error| database_error_from(&error))?;
        }
    }

    ensure_system_managed_orchestrator(conn, project_id, default_team_id, now).await?;

    sqlx::query(
        "INSERT INTO project_roster_bootstraps (project_id, template_version, bootstrapped_at) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (project_id) DO NOTHING",
    )
    .bind(project_id)
    .bind(DEFAULT_ROSTER_TEMPLATE_VERSION)
    .bind(now)
    .execute(&mut *conn)
    .await
    .map_err(|error| database_error_from(&error))?;
    Ok(())
}

/// Reads the default roster template metadata for audit/event metadata.
#[must_use]
pub fn default_roster_metadata() -> Value {
    json!({
        "template_version": DEFAULT_ROSTER_TEMPLATE_VERSION,
        "roles": CANONICAL_ROLES.iter().map(|role| role.key).collect::<Vec<_>>(),
        "agents": DEFAULT_ROSTER.iter().map(|agent| json!({
            "name": agent.name,
            "role_key": agent.role_key,
            "desk_index": agent.desk_index,
            "system_managed": agent.role_key == atrium_core::roles::ORCHESTRATOR_ROLE_KEY,
        })).collect::<Vec<_>>(),
    })
}
