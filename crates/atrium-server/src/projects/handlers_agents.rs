//! Project-scoped agent instance handlers (`/api/v1/projects/{project_id}/agents`).
//!
//! Extends the P1 contract additively with roster fields (`team_id`, `team_name`, `desk_index`,
//! `model`, `avatar`), team filter query, desk uniqueness/capacity checks and a DELETE route,
//! while retaining existing create/update validation, error envelopes and revision placeholders.
#![allow(clippy::all, clippy::pedantic)]

use atrium_contracts::common::Metadata;
use atrium_contracts::ids::{AgentInstanceId, ProjectId, RoleId};
use atrium_contracts::model_defaults::{
    format_model_reference, parse_model_reference, validate_variant_value,
};
use atrium_contracts::projects::AgentStatus;
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::get;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, QueryBuilder, Row};
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{parse_query_pairs, single_query_value};
use crate::audit::{AuditAction, AuditRecord};
use crate::auth::Principal;
use crate::auth::RequestContext;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
use crate::projects::access::{
    authorize_read, lock_and_authorize, record_audit_in_tx, require_actor,
};
use crate::projects::http::{
    BASELINE_REVISION, CursorPosition, body_validation_failed, check_expected_revision,
    conflict_error, database_error, decode_cursor, encode_cursor, json_ok, no_content_response,
    parse_if_match, parse_path_uuid, read_json_body, write_error,
};
use crate::projects::store::{self, AgentRow, RoleRow};
use crate::teams;

/// Extended agent read model returned by agent endpoints.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentExtView {
    /// Agent id.
    pub id: AgentInstanceId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Referenced role id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_id: Option<RoleId>,
    /// Referenced role key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_key: Option<String>,
    /// Team id (always populated by the handler unless legacy direct SQL left it null).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_id: Option<Uuid>,
    /// Resolved team name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_name: Option<String>,
    /// Agent display name.
    pub name: String,
    /// Enabled/disabled status.
    pub status: AgentStatus,
    /// True for the seeded singleton system-managed Orchestrator agent.
    pub system_managed: bool,
    /// True when role/status/delete mutations are rejected as immutable.
    pub immutable: bool,
    /// Project-wide desk index when assigned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub desk_index: Option<i32>,
    /// Optional per-agent model override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Effective full model reference (`provider/id` or `provider/id#variant`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_model: Option<String>,
    /// Effective base model reference without any `#variant` suffix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_model_name: Option<String>,
    /// Effective model variant when configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_model_variant: Option<String>,
    /// Effective model variant when configured (alias of `effective_model_variant`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_variant: Option<String>,
    /// Source layer that supplied the effective model (`agent`, `team_role`, `project_role`,
    /// `global_default` or `worker_default`).
    pub effective_model_source: String,
    /// Source layer alias of `effective_model_source`.
    pub effective_source: String,
    /// Optional avatar token.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    /// Current active run assigned to this agent, when busy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_run_id: Option<Uuid>,
    /// Task of the current active run, when busy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_task_id: Option<Uuid>,
    /// Status of the current active run, when busy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_run_status: Option<String>,
    /// Model sent with the active run, independent of later role configuration edits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_model: Option<String>,
    /// Open configuration JSON.
    pub config: Metadata,
    /// Placeholder revision (1, contract-compatible with P1 baseline).
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of extended agent views.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentExtPage {
    /// Agent items.
    pub items: Vec<AgentExtView>,
    /// Opaque next cursor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more items exist beyond this page.
    pub has_more: bool,
}

/// Request body for creating an agent.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateAgentBody {
    /// Agent name.
    pub name: String,
    /// Optional role id.
    #[serde(default)]
    pub role_id: Option<Uuid>,
    /// Optional role key.
    #[serde(default)]
    pub role_key: Option<String>,
    /// Optional team id (defaults to role team or project default team).
    #[serde(default)]
    pub team_id: Option<Uuid>,
    /// Optional desk index (defaults to next free desk).
    #[serde(default)]
    pub desk_index: Option<i32>,
    /// Optional model override (`provider/id` or `provider/id#variant`).
    #[serde(default)]
    pub model: Option<String>,
    /// Optional model variant separate from the model reference.
    #[serde(default)]
    pub variant: Option<String>,
    /// Optional avatar token.
    #[serde(default)]
    pub avatar: Option<String>,
    /// Optional config JSON object.
    #[serde(default)]
    pub config: Option<Metadata>,
}

/// Request body for updating an agent.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateAgentBody {
    /// New name.
    #[serde(default)]
    pub name: Option<String>,
    /// New role id.
    #[serde(default)]
    pub role_id: Option<Uuid>,
    /// New role key.
    #[serde(default)]
    pub role_key: Option<String>,
    /// Optional target team id.
    #[serde(default)]
    pub team_id: Option<Uuid>,
    /// New desk index.
    #[serde(default)]
    pub desk_index: Option<i32>,
    /// New status.
    #[serde(default)]
    pub status: Option<AgentStatus>,
    /// New model override; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub model: Option<Option<String>>,
    /// New model variant; explicit `null` clears it, omitted keeps it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub variant: Option<Option<String>>,
    /// New avatar token; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub avatar: Option<Option<String>>,
    /// Replacement config JSON.
    #[serde(default)]
    pub config: Option<Metadata>,
    /// Expected current revision (alternative to `If-Match`).
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

fn deserialize_double_option<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

fn agent_status_str(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Active => "active",
        AgentStatus::Disabled => "disabled",
    }
}

fn parse_agent_status_query(raw: &str) -> Option<AgentStatus> {
    match raw {
        "active" => Some(AgentStatus::Active),
        "disabled" => Some(AgentStatus::Disabled),
        _ => None,
    }
}

async fn project_default_team_id(
    connection: &mut PgConnection,
    project_id: Uuid,
) -> ApiResult<Option<Uuid>> {
    sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default LIMIT 1")
        .bind(project_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))
}

async fn effective_team_id_for_role_lookup(
    connection: &mut PgConnection,
    project_id: Uuid,
    requested_team_id: Option<Uuid>,
    current_team_id: Option<Uuid>,
) -> ApiResult<Option<Uuid>> {
    if let Some(team_id) = requested_team_id.or(current_team_id) {
        return Ok(Some(team_id));
    }
    project_default_team_id(connection, project_id).await
}

async fn resolve_agent_role(
    connection: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_id: Option<Uuid>,
    role_key: Option<&str>,
) -> ApiResult<RoleRow> {
    if let Some(key) = role_key
        && (key.is_empty() || key.len() > 64)
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/role_key",
            "too_long",
            "Must be 1..=64 characters.",
        )]));
    }
    match (role_id, role_key) {
        (Some(role_id), key) => {
            let Some(role) = store::fetch_role(connection, project_id, role_id).await? else {
                return Err(body_validation_failed(vec![ValidationIssue::body(
                    "/role_id",
                    "not_found",
                    "Role does not exist in this project.",
                )]));
            };
            if let Some(key) = key
                && key != role.key
            {
                return Err(body_validation_failed(vec![ValidationIssue::body(
                    "/role_key",
                    "conflict",
                    "Role key does not match role_id.",
                )]));
            }
            Ok(role)
        }
        (None, Some(key)) => {
            let Some(role) =
                store::fetch_role_by_key_for_team(connection, project_id, key, team_id).await?
            else {
                return Err(body_validation_failed(vec![ValidationIssue::body(
                    "/role_key",
                    "not_found",
                    "Role does not exist in this project.",
                )]));
            };
            Ok(role)
        }
        (None, None) => Err(body_validation_failed(vec![ValidationIssue::body(
            "/role_id",
            "required",
            "Provide role_id or role_key.",
        )])),
    }
}

async fn resolve_agent_team(
    connection: &mut PgConnection,
    project_id: Uuid,
    role: &RoleRow,
    requested_team_id: Option<Uuid>,
) -> ApiResult<Uuid> {
    let team_id = match (requested_team_id, role.team_id) {
        (Some(requested), Some(role_team)) if requested != role_team => {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/team_id",
                "conflict",
                "Role is scoped to a different team.",
            )]));
        }
        (Some(requested), _) => requested,
        (None, Some(role_team)) => role_team,
        (None, None) => project_default_team_id(connection, project_id)
            .await?
            .ok_or_else(ApiError::internal_error)?,
    };
    let row = sqlx::query("SELECT archived_at FROM teams WHERE project_id = $1 AND id = $2")
        .bind(project_id)
        .bind(team_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/team_id",
            "not_found",
            "Team does not exist in this project.",
        )]));
    };
    let archived_at: Option<time::OffsetDateTime> = row
        .try_get("archived_at")
        .map_err(|_| ApiError::internal_error())?;
    if archived_at.is_some() {
        return Err(conflict_error("Team is archived."));
    }
    Ok(team_id)
}

async fn agent_ext_view(
    conn: &mut PgConnection,
    agent: &AgentRow,
    teams: Option<&[Uuid]>,
) -> ApiResult<AgentExtView> {
    let base = agent.to_view()?;
    let team_name: Option<String> = match agent.team_id {
        Some(team_id) => sqlx::query_scalar("SELECT name FROM teams WHERE id = $1")
            .bind(team_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?,
        None => None,
    };
    let active_run = sqlx::query(
        "SELECT id, task_id, status, dispatched_model FROM runs \
         WHERE agent_id = $1 AND status IN ('starting', 'running', 'waiting_for_approval') \
           AND design_agent_released_at IS NULL \
           AND ($2::uuid[] IS NULL OR (task_id IN (SELECT id FROM tasks \
               WHERE project_id=$3 AND team_id=ANY($2) AND deleted_at IS NULL) \
               AND array_remove(ARRAY[agent_team_id,reviewer_team_id],NULL) <@ $2)) \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(agent.id)
    .bind(teams)
    .bind(agent.project_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let (active_run_id, active_task_id, active_run_status, active_model) = match active_run {
        Some(row) => (
            Some(
                row.try_get::<Uuid, _>("id")
                    .map_err(|error| database_error(&error))?,
            ),
            Some(
                row.try_get::<Uuid, _>("task_id")
                    .map_err(|error| database_error(&error))?,
            ),
            Some(
                row.try_get::<String, _>("status")
                    .map_err(|error| database_error(&error))?,
            ),
            row.try_get::<Option<String>, _>("dispatched_model")
                .map_err(|error| database_error(&error))?,
        ),
        None => (None, None, None, None),
    };
    let selection = crate::model_defaults::resolve_agent_model_in(
        conn,
        agent.project_id,
        agent.team_id,
        agent.effective_role_key(),
        agent.model.as_deref(),
    )
    .await?;
    let effective_model = selection.full_reference();
    let effective_model_source = selection.source.as_str().to_owned();
    Ok(AgentExtView {
        id: base.id,
        project_id: base.project_id,
        role_id: base.role_id,
        role_key: base.role_key,
        team_id: agent.team_id,
        team_name,
        name: base.name,
        status: base.status,
        system_managed: base.system_managed,
        immutable: base.immutable,
        desk_index: agent.desk_index,
        model: agent.model.clone(),
        effective_model,
        effective_model_name: selection.model.clone(),
        effective_model_variant: selection.variant.clone(),
        effective_variant: selection.variant,
        effective_model_source: effective_model_source.clone(),
        effective_source: effective_model_source,
        avatar: agent.avatar.clone(),
        active_run_id,
        active_task_id,
        active_run_status,
        active_model,
        config: base.config,
        revision: base.revision,
        created_at: base.created_at,
        updated_at: base.updated_at,
    })
}

fn validate_agent_display(
    name: Option<&str>,
    model: Option<Option<&str>>,
    variant: Option<Option<&str>>,
    avatar: Option<Option<&str>>,
    issues: &mut Vec<ValidationIssue>,
) {
    if let Some(name) = name {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            issues.push(ValidationIssue::body(
                "/name",
                "required",
                "Must not be blank.",
            ));
        } else if trimmed.chars().count() > 120 {
            issues.push(ValidationIssue::body(
                "/name",
                "too_long",
                "Must be at most 120 characters.",
            ));
        }
    }
    if let Some(Some(model)) = model {
        let trimmed = model.trim();
        if trimmed.is_empty() {
            issues.push(ValidationIssue::body(
                "/model",
                "required",
                "Must not be blank; use null to clear it.",
            ));
        } else if trimmed.chars().count() > 200 {
            issues.push(ValidationIssue::body(
                "/model",
                "too_long",
                "Must be at most 200 characters.",
            ));
        } else {
            let normalized = crate::projects::normalize_model_reference(Some(trimmed))
                .unwrap_or_else(|| trimmed.to_owned());
            if let Err(message) = parse_model_reference(&normalized) {
                issues.push(ValidationIssue::body("/model", "invalid_format", message));
            }
        }
    }
    if let Some(Some(variant)) = variant {
        if variant.trim().is_empty() {
            issues.push(ValidationIssue::body(
                "/variant",
                "required",
                "Variant must not be empty; use null to clear it.",
            ));
        } else {
            let mut variant_issues = Vec::new();
            validate_variant_value("/variant", variant, &mut variant_issues);
            issues.extend(variant_issues);
        }
    }
    if let Some(Some(avatar)) = avatar
        && (avatar.trim().is_empty() || avatar.chars().count() > 64)
    {
        issues.push(ValidationIssue::body(
            "/avatar",
            "invalid_format",
            "Must be 1..=64 characters.",
        ));
    }
}

async fn list_agents(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    authorize_read(&mut connection, project_id, &actor, Capability::AgentRead).await?;
    let params = parse_query_pairs(request.uri());
    crate::api::http::reject_unknown_query(
        &params,
        &["limit", "cursor", "team_id", "role_key", "status"],
    )?;
    let limit = match single_query_value(&params, "limit")? {
        Some(raw) => raw
            .trim()
            .parse::<u32>()
            .map_err(|_| ApiError::malformed_request())?
            .clamp(1, 200),
        None => 50,
    };
    let cursor_raw = single_query_value(&params, "cursor")?.map(str::to_owned);
    let team_id = crate::api::http::parse_query_uuid(&params, "team_id")?;
    if team_id.is_some() && !principal.allows_team(team_id) {
        return Err(ApiError::not_found());
    }
    let teams = principal.allowed_team_ids();
    let role_key = single_query_value(&params, "role_key")?.map(str::to_owned);
    let status = single_query_value(&params, "status")?
        .map(|raw| {
            parse_agent_status_query(raw).ok_or_else(|| {
                crate::api::http::invalid_query_value("status", "Unknown agent status.")
            })
        })
        .transpose()?;
    let scope = format!(
        "agents:v1:project={project_id}:team={}:role={}:status={}",
        team_id.map(|id| id.to_string()).unwrap_or_default(),
        role_key.clone().unwrap_or_default(),
        status.map_or("", agent_status_str)
    );
    let cursor = cursor_raw
        .as_deref()
        .map(|cursor| decode_cursor(cursor, &scope))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {} FROM agent_instances a \
         LEFT JOIN roles r ON r.id = a.role_id AND r.project_id = a.project_id \
         WHERE a.project_id = ",
        store::AGENT_COLUMNS
    ));
    builder.push_bind(project_id);
    if let Some(grants) = &teams {
        builder
            .push(" AND a.team_id = ANY(")
            .push_bind(grants.clone())
            .push(")");
    }
    if let Some(team_id) = team_id {
        builder.push(" AND a.team_id = ").push_bind(team_id);
    }
    if let Some(role_key) = role_key.as_deref() {
        builder
            .push(" AND COALESCE(a.role_key, r.key) = ")
            .push_bind(role_key);
    }
    if let Some(status) = status {
        builder
            .push(" AND a.status = ")
            .push_bind(agent_status_str(status));
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (a.created_at, a.id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    let fetch_limit = i64::from(limit) + 1;
    builder
        .push(" ORDER BY a.created_at DESC, a.id DESC LIMIT ")
        .push_bind(fetch_limit);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_position = None;
    for row in rows.iter().take(page_size) {
        let agent = store::agent_from_row(row)?;
        last_position = Some(CursorPosition {
            created_at: agent.created_at,
            id: agent.id,
        });
        items.push(agent_ext_view(&mut connection, &agent, teams.as_deref()).await?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = AgentExtPage {
        items,
        next_cursor,
        has_more,
    };
    json_ok(&page, None)
}

async fn create_agent(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::AgentManage).await?;
    let body: CreateAgentBody = read_json_body(request).await?;
    let mut issues = Vec::new();
    validate_agent_display(
        Some(&body.name),
        body.model.as_deref().map(Some),
        body.variant.as_deref().map(Some),
        body.avatar.as_deref().map(Some),
        &mut issues,
    );
    if body.role_id.is_none() && body.role_key.is_none() {
        issues.push(ValidationIssue::body(
            "/role_id",
            "required",
            "Provide role_id or role_key.",
        ));
    }
    if let Some(key) = body.role_key.as_deref()
        && (key.is_empty() || key.len() > 64)
    {
        issues.push(ValidationIssue::body(
            "/role_key",
            "too_long",
            "Must be 1..=64 characters.",
        ));
    }
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let role_lookup_team =
        effective_team_id_for_role_lookup(tx.as_mut(), project_id, body.team_id, None).await?;
    let role = resolve_agent_role(
        tx.as_mut(),
        project_id,
        role_lookup_team,
        body.role_id,
        body.role_key.as_deref(),
    )
    .await?;
    if role.key == atrium_core::roles::ORCHESTRATOR_ROLE_KEY {
        return Err(conflict_error(
            "The system-managed Orchestrator is a singleton and cannot be hired or created.",
        ));
    }
    let team_id = resolve_agent_team(tx.as_mut(), project_id, &role, body.team_id).await?;
    teams::ensure_agent_capacity_in_tx(&mut tx, project_id, None).await?;
    let desk_index = match body.desk_index {
        Some(desk) => {
            teams::ensure_desk_available_in_tx(&mut tx, project_id, desk, None).await?;
            desk
        }
        None => teams::next_free_desk_in_tx(&mut tx, project_id).await?,
    };
    let config = body.config.clone().unwrap_or_default();
    let model = match body
        .model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => {
            let normalized = crate::projects::normalize_model_reference(Some(value))
                .unwrap_or_else(|| value.to_owned());
            let parsed = parse_model_reference(&normalized).map_err(|message| {
                body_validation_failed(vec![ValidationIssue::body(
                    "/model",
                    "invalid_format",
                    message,
                )])
            })?;
            let variant = body
                .variant
                .as_deref()
                .map(str::trim)
                .map(str::to_owned)
                .or(parsed.variant);
            Some(format_model_reference(&parsed.model, variant.as_deref()))
        }
        None => None,
    };
    if body.variant.is_some() && model.is_none() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/variant",
            "required",
            "Provide model when setting variant.",
        )]));
    }
    let avatar = body
        .avatar
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let now = state.auth().now();
    let agent_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO agent_instances \
         (id, project_id, role_id, role_key, team_id, name, status, desk_index, model, avatar, \
          config, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'active', $7, $8, $9, $10, $11, $11)",
    )
    .bind(agent_id)
    .bind(project_id)
    .bind(role.id)
    .bind(&role.key)
    .bind(team_id)
    .bind(body.name.trim())
    .bind(desk_index)
    .bind(model.as_deref())
    .bind(avatar.as_deref())
    .bind(Json(serde_json::Value::Object(config)))
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| write_error(&error, "Desk is already occupied."))?;
    let agent = store::fetch_agent(tx.as_mut(), project_id, agent_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::AgentCreated)
        .with_project_id(project_id)
        .with_target_ref("agent", agent_id)
        .with_metadata(json!({
            "name": agent.name,
            "role_key": agent.role_key,
            "team_id": agent.team_id,
            "desk_index": agent.desk_index,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let view = agent_ext_view(&mut conn, &agent, principal.allowed_team_ids().as_deref()).await?;
    json_ok(&view, Some(BASELINE_REVISION))
}

#[allow(clippy::too_many_lines)]
async fn update_agent(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, agent_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let agent_id = parse_path_uuid(&agent_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::AgentManage).await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateAgentBody = read_json_body(request).await?;
    check_expected_revision(body.expected_revision, if_match, BASELINE_REVISION)?;
    let mut issues = Vec::new();
    validate_agent_display(
        body.name.as_deref(),
        body.model.as_ref().map(|value| value.as_deref()),
        body.variant.as_ref().map(|value| value.as_deref()),
        body.avatar.as_ref().map(|value| value.as_deref()),
        &mut issues,
    );
    let has_mutation = body.name.is_some()
        || body.role_id.is_some()
        || body.role_key.is_some()
        || body.team_id.is_some()
        || body.desk_index.is_some()
        || body.status.is_some()
        || body.model.is_some()
        || body.variant.is_some()
        || body.avatar.is_some()
        || body.config.is_some();
    if !has_mutation {
        issues.push(ValidationIssue::body(
            "",
            "required",
            "At least one mutable field must be provided.",
        ));
    }
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let Some(agent) = store::fetch_agent(tx.as_mut(), project_id, agent_id).await? else {
        return Err(ApiError::not_found());
    };
    let immutable_orchestrator = agent.is_immutable_orchestrator();
    if immutable_orchestrator && body.status == Some(AgentStatus::Disabled) {
        return Err(conflict_error(
            "The system-managed Orchestrator cannot be disabled or archived.",
        ));
    }
    let mut changed_fields = Vec::new();
    let mut name = agent.name.clone();
    if let Some(value) = body.name.clone() {
        name = value.trim().to_owned();
        changed_fields.push("name");
    }
    let mut role_id = agent.role_id;
    let mut role_key = agent.role_key.clone();
    let mut resolved_role: Option<RoleRow> = None;
    if body.role_id.is_some() || body.role_key.is_some() {
        let role_lookup_team =
            effective_team_id_for_role_lookup(tx.as_mut(), project_id, body.team_id, agent.team_id)
                .await?;
        let role = resolve_agent_role(
            tx.as_mut(),
            project_id,
            role_lookup_team,
            body.role_id,
            body.role_key.as_deref(),
        )
        .await?;
        let explicit_role_change = body
            .role_id
            .is_some_and(|requested_id| Some(requested_id) != agent.role_id)
            || body
                .role_key
                .as_deref()
                .is_some_and(|requested_key| agent.effective_role_key() != Some(requested_key));
        let team_changed = body
            .team_id
            .is_some_and(|requested_team| Some(requested_team) != agent.team_id);
        let role_changed = explicit_role_change || (team_changed && agent.role_id != Some(role.id));
        if role_changed {
            if immutable_orchestrator {
                return Err(conflict_error(
                    "The system-managed Orchestrator role is immutable.",
                ));
            }
            if role.key == atrium_core::roles::ORCHESTRATOR_ROLE_KEY {
                return Err(conflict_error(
                    "The system-managed Orchestrator is a singleton and cannot be hired or reassigned.",
                ));
            }
            role_id = Some(role.id);
            role_key = Some(role.key.clone());
            resolved_role = Some(role);
            changed_fields.push("role");
        }
        // Re-sending the current role (as existing clients do while editing other fields) is a
        // no-op: it must not be treated as a role change and must preserve the stored row shape.
    }
    let mut team_id = agent.team_id;
    if body.team_id.is_some() || resolved_role.is_some() {
        let current_role = if let Some(role) = resolved_role.as_ref() {
            role.clone()
        } else if let Some(role_id) = role_id {
            store::fetch_role(tx.as_mut(), project_id, role_id)
                .await?
                .ok_or_else(ApiError::not_found)?
        } else if let Some(key) = agent.effective_role_key() {
            store::fetch_role_by_key(tx.as_mut(), project_id, key)
                .await?
                .ok_or_else(ApiError::not_found)?
        } else {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/role_id",
                "required",
                "Agent has no role.",
            )]));
        };
        let requested = body.team_id.or(team_id);
        let resolved =
            resolve_agent_team(tx.as_mut(), project_id, &current_role, requested).await?;
        if Some(resolved) != team_id {
            team_id = Some(resolved);
            changed_fields.push("team_id");
        }
    }
    let mut status = agent.status;
    if let Some(value) = body.status
        && value != agent.status
    {
        if value == AgentStatus::Active {
            teams::ensure_agent_capacity_in_tx(&mut tx, project_id, Some(agent_id)).await?;
        }
        status = value;
        changed_fields.push("status");
    }
    let mut desk_index = agent.desk_index;
    if let Some(value) = body.desk_index {
        teams::ensure_desk_available_in_tx(&mut tx, project_id, value, Some(agent_id)).await?;
        desk_index = Some(value);
        changed_fields.push("desk_index");
    }
    let mut config = agent.config.clone();
    if let Some(value) = body.config.clone() {
        config = value;
        changed_fields.push("config");
    }
    let has_model = body.model.is_some() || body.variant.is_some();
    let has_avatar = body.avatar.is_some();
    if has_model {
        changed_fields.push("model");
    }
    if has_avatar {
        changed_fields.push("avatar");
    }
    let model = {
        let mut next = match body.model {
            Some(value) => value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            None => agent.model.clone(),
        };
        if let Some(value) = next.as_deref() {
            let normalized = crate::projects::normalize_model_reference(Some(value))
                .unwrap_or_else(|| value.to_owned());
            let parsed = parse_model_reference(&normalized).map_err(|message| {
                body_validation_failed(vec![ValidationIssue::body(
                    "/model",
                    "invalid_format",
                    message,
                )])
            })?;
            let variant = match &body.variant {
                Some(inner) => inner.clone(),
                None => parsed.variant,
            };
            next = Some(format_model_reference(&parsed.model, variant.as_deref()));
        } else if let Some(Some(_)) = &body.variant {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/model",
                "required",
                "Provide model when setting or clearing a variant.",
            )]));
        }
        next
    };
    let avatar = match body.avatar {
        Some(value) => value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        None => agent.avatar.clone(),
    };
    let now = state.auth().now();
    sqlx::query(
        "UPDATE agent_instances SET role_id = $3, role_key = $4, team_id = $5, name = $6, \
         status = $7, desk_index = $8, model = $9, avatar = $10, config = $11, updated_at = $12 \
         WHERE project_id = $1 AND id = $2",
    )
    .bind(project_id)
    .bind(agent_id)
    .bind(role_id)
    .bind(&role_key)
    .bind(team_id)
    .bind(&name)
    .bind(agent_status_str(status))
    .bind(desk_index)
    .bind(model.as_deref())
    .bind(avatar.as_deref())
    .bind(Json(serde_json::Value::Object(config)))
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| write_error(&error, "Desk is already occupied."))?;
    let updated = store::fetch_agent(tx.as_mut(), project_id, agent_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let action = if agent.status == AgentStatus::Active && status == AgentStatus::Disabled {
        AuditAction::AgentDisabled
    } else {
        AuditAction::AgentUpdated
    };
    let audit = AuditRecord::new(actor.audit_actor(), action)
        .with_project_id(project_id)
        .with_target_ref("agent", agent_id)
        .with_metadata(json!({
            "name": updated.name,
            "role_key": updated.role_key,
            "team_id": updated.team_id,
            "status": agent_status_str(updated.status),
            "fields": changed_fields,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let view = agent_ext_view(&mut conn, &updated, principal.allowed_team_ids().as_deref()).await?;
    json_ok(&view, Some(BASELINE_REVISION))
}

async fn delete_agent(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, agent_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let agent_id = parse_path_uuid(&agent_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::AgentManage).await?;
    let Some(agent) = store::fetch_agent(tx.as_mut(), project_id, agent_id).await? else {
        return Err(ApiError::not_found());
    };
    if agent.is_immutable_orchestrator() {
        return Err(conflict_error(
            "The system-managed Orchestrator cannot be deleted or archived.",
        ));
    }
    sqlx::query("DELETE FROM agent_instances WHERE project_id = $1 AND id = $2")
        .bind(project_id)
        .bind(agent_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let audit = AuditRecord::custom(actor.audit_actor(), "agent.deleted")
        .with_project_id(project_id)
        .with_target_ref("agent", agent_id)
        .with_metadata(json!({
            "name": agent.name,
            "role_key": agent.role_key,
            "team_id": agent.team_id,
            "desk_index": agent.desk_index,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(no_content_response())
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/agents",
            get(list_agents).post(create_agent),
        )
        .route(
            "/api/v1/projects/{project_id}/agents/{agent_id}",
            axum::routing::patch(update_agent).delete(delete_agent),
        )
}
