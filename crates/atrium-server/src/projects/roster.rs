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
    team_id: Uuid,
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
             VALUES ($1, $2, $3, $4, $5, true, 'active', $10, $6, NULL, $7, $8, $9, $9) \
             ON CONFLICT (project_id, team_id, key) DO NOTHING",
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
        .bind(team_id)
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
    ensure_canonical_roles(conn, project_id, default_team_id, now).await?;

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
                  avatar, config, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, 'active', $7, NULL, $8, $9, $10, $10) \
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
            .bind(now)
            .execute(&mut *conn)
            .await
            .map_err(|error| database_error_from(&error))?;
        }
    }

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
        })).collect::<Vec<_>>(),
    })
}
