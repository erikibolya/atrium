//! Project-scoped role definition handlers (`/api/v1/projects/{project_id}/roles`).
//!
//! Extends the P1 contract additively: role definitions now expose `team_id`, `agent_name`,
//! `model`, `prompt`, `permissions`, `status`, `team_name` and `agent_count` while keeping the
//! existing keys (`id`, `project_id`, `key`, `name`, `description`, `is_system`, `revision`,
//! `created_at`, `updated_at`) and validation/error envelopes. List accepts optional `team_id`,
//! `scope` (`shared`/`team`) and `role_key` query filters.
#![allow(clippy::all, clippy::pedantic)]

use atrium_contracts::common::{Metadata, PageQuery};
use atrium_contracts::ids::{ProjectId, RoleId};
use atrium_contracts::model_defaults::{
    format_model_reference, parse_model_reference, validate_variant_value,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, patch};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, QueryBuilder};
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
    conflict_error, database_error, decode_cursor, encode_cursor, json_ok, parse_if_match,
    parse_path_uuid, query_validation_failed, read_json_body, write_error,
};
use crate::projects::store::{self, RoleRow};
use crate::teams;

/// Extended role read model returned by role endpoints (additive over contract `RoleView`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleExtView {
    /// Role id.
    pub id: RoleId,
    /// Owning project id.
    pub project_id: ProjectId,
    /// Stable role key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// True for seeded/system roles.
    pub is_system: bool,
    /// Active/disabled status.
    pub status: String,
    /// Team scope (`None` = shared role library).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_id: Option<Uuid>,
    /// Worker capability tags required for this role (and its reviewer when used for review).
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    /// Resolved team display name when team-scoped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_name: Option<String>,
    /// OpenCode agent name.
    pub agent_name: String,
    /// Optional model reference.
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
    /// System prompt.
    pub prompt: String,
    /// Permission policy JSON object.
    pub permissions: Metadata,
    /// Number of agents assigned to this role.
    pub agent_count: u64,
    /// Placeholder optimistic revision (1, contract-compatible with P1 baseline).
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Update timestamp.
    pub updated_at: Timestamp,
}

/// Cursor page of extended role views.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleExtPage {
    /// Role items.
    pub items: Vec<RoleExtView>,
    /// Opaque next cursor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more items exist beyond this page.
    pub has_more: bool,
}

/// Request body for creating a role (additive fields over `CreateRoleRequest`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRoleBody {
    /// Stable snake_case key.
    pub key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,
    /// Optional team scope (omitted = project default team).
    #[serde(default)]
    pub team_id: Option<Uuid>,
    /// Optional worker capability requirement tags.
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    /// Optional agent name.
    #[serde(default)]
    pub agent_name: Option<String>,
    /// Optional model reference (`provider/id` or `provider/id#variant`).
    #[serde(default)]
    pub model: Option<String>,
    /// Optional model variant separate from the model reference.
    #[serde(default)]
    pub variant: Option<String>,
    /// Optional system prompt.
    #[serde(default)]
    pub prompt: Option<String>,
    /// Optional permissions object.
    #[serde(default)]
    pub permissions: Option<Metadata>,
}

/// Request body for updating a role (additive fields over `UpdateRoleRequest`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRoleBody {
    /// New display name.
    #[serde(default)]
    pub name: Option<String>,
    /// New description; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub description: Option<Option<String>>,
    /// Optional team scope acknowledgement; changing it is rejected as immutable.
    #[serde(default)]
    pub team_id: Option<Uuid>,
    /// Replacement worker capability requirement tags.
    #[serde(default)]
    pub required_capabilities: Option<Vec<String>>,
    /// New agent name.
    #[serde(default)]
    pub agent_name: Option<String>,
    /// New model reference; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub model: Option<Option<String>>,
    /// New model variant; explicit `null` clears it, omitted keeps it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub variant: Option<Option<String>>,
    /// New system prompt.
    #[serde(default)]
    pub prompt: Option<String>,
    /// Replacement permissions object.
    #[serde(default)]
    pub permissions: Option<Metadata>,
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

fn validate_key(key: &str) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let valid = !key.is_empty() && key.len() <= 64 && {
        let mut bytes = key.bytes();
        bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    };
    if !valid {
        issues.push(ValidationIssue::body(
            "/key",
            "invalid_format",
            "Must be lowercase snake_case starting with a letter.",
        ));
    }
    issues
}

fn validate_optional_permissions(
    permissions: Option<&Metadata>,
    path: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(permissions) = permissions else {
        return;
    };
    let compact = serde_json::to_string(permissions).unwrap_or_default();
    if compact.len() > 4096 {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            "Permissions object must be at most 4096 bytes.",
        ));
    }
    for value in permissions.values() {
        let valid = match value {
            serde_json::Value::String(text) => {
                matches!(text.as_str(), "allow" | "ask" | "deny")
            }
            _ => false,
        };
        if !valid {
            issues.push(ValidationIssue::body(
                path,
                "invalid_value",
                "Permission values must be allow, ask or deny.",
            ));
            break;
        }
    }
}

fn validate_role_fields(
    name: Option<&str>,
    description: Option<Option<&str>>,
    agent_name: Option<&str>,
    model: Option<Option<&str>>,
    variant: Option<Option<&str>>,
    prompt: Option<&str>,
    permissions: Option<&Metadata>,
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
    if let Some(Some(description)) = description
        && description.chars().count() > 4000
    {
        issues.push(ValidationIssue::body(
            "/description",
            "too_long",
            "Must be at most 4000 characters.",
        ));
    }
    if let Some(agent_name) = agent_name {
        let trimmed = agent_name.trim();
        let valid = !trimmed.is_empty() && trimmed.chars().count() <= 120;
        if !valid {
            issues.push(ValidationIssue::body(
                "/agent_name",
                "invalid_format",
                "Must be 1..=120 characters.",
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
    if let Some(prompt) = prompt
        && prompt.chars().count() > 16_384
    {
        issues.push(ValidationIssue::body(
            "/prompt",
            "too_long",
            "Must be at most 16384 characters.",
        ));
    }
    validate_optional_permissions(permissions, "/permissions", issues);
}

async fn role_team_and_count(
    conn: &mut PgConnection,
    role: &RoleRow,
    teams: Option<&[Uuid]>,
) -> ApiResult<(Option<String>, u64)> {
    let team_name: Option<String> = match role.team_id {
        Some(team_id) => sqlx::query_scalar("SELECT name FROM teams WHERE id = $1")
            .bind(team_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?,
        None => None,
    };
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances a \
         WHERE a.project_id = $1 AND (a.role_id = $2 OR (a.role_id IS NULL AND a.role_key = $3)) \
         AND ($4::uuid[] IS NULL OR a.team_id=ANY($4))",
    )
    .bind(role.project_id)
    .bind(role.id)
    .bind(&role.key)
    .bind(teams)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok((team_name, u64::try_from(count).unwrap_or(0)))
}

async fn role_ext_view(
    conn: &mut PgConnection,
    role: &RoleRow,
    teams: Option<&[Uuid]>,
) -> ApiResult<RoleExtView> {
    let base = role.to_view()?;
    let (team_name, agent_count) = role_team_and_count(conn, role, teams).await?;
    let selection = crate::model_defaults::resolve_role_model_in(
        conn,
        role.project_id,
        role.team_id,
        Some(role.key.as_str()),
    )
    .await?;
    let effective_model = selection.full_reference();
    let effective_model_source = selection.source.as_str().to_owned();
    Ok(RoleExtView {
        id: base.id,
        project_id: base.project_id,
        key: base.key,
        name: base.name,
        description: base.description,
        is_system: base.is_system,
        status: role.status.clone(),
        team_id: role.team_id,
        required_capabilities: role.required_capabilities.clone(),
        team_name,
        agent_name: role.agent_name.clone(),
        model: role.model.clone(),
        effective_model,
        effective_model_name: selection.model.clone(),
        effective_model_variant: selection.variant.clone(),
        effective_variant: selection.variant,
        effective_model_source: effective_model_source.clone(),
        effective_source: effective_model_source,
        prompt: role.prompt.clone(),
        permissions: role.permissions.clone(),
        agent_count,
        revision: base.revision,
        created_at: base.created_at,
        updated_at: base.updated_at,
    })
}

fn parse_role_list_query(
    uri: &axum::http::Uri,
) -> ApiResult<(PageQuery, Option<Uuid>, Option<String>, Option<String>)> {
    let params = parse_query_pairs(uri);
    crate::api::http::reject_unknown_query(
        &params,
        &["limit", "cursor", "team_id", "scope", "role_key"],
    )?;
    let limit = single_query_value(&params, "limit")?
        .map(|raw| {
            raw.trim()
                .parse::<u32>()
                .map_err(|_| ApiError::malformed_request())
        })
        .transpose()?;
    let cursor = single_query_value(&params, "cursor")?.map(str::to_owned);
    let team_id = crate::api::http::parse_query_uuid(&params, "team_id")?;
    let scope = single_query_value(&params, "scope")?.map(str::to_owned);
    if let Some(scope) = scope.as_deref()
        && !matches!(scope, "shared" | "team")
    {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/scope",
            "invalid_enum",
            "Scope must be shared or team.",
        )]));
    }
    let role_key = single_query_value(&params, "role_key")?.map(str::to_owned);
    Ok((PageQuery { limit, cursor }, team_id, scope, role_key))
}

async fn list_roles(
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
    authorize_read(&mut connection, project_id, &actor, Capability::RoleRead).await?;
    let (query, team_id, scope, role_key) = parse_role_list_query(request.uri())?;
    if team_id.is_some() && !principal.allows_team(team_id) {
        return Err(ApiError::not_found());
    }
    let teams = principal.allowed_team_ids();
    let limit = query
        .effective_limit()
        .map_err(|issue| query_validation_failed(vec![issue]))?;
    let scope_id = format!(
        "roles:v1:project={project_id}:team={}:scope={}:key={}",
        team_id.map(|id| id.to_string()).unwrap_or_default(),
        scope.clone().unwrap_or_default(),
        role_key.clone().unwrap_or_default()
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor(cursor, &scope_id))
        .transpose()?;

    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {} FROM roles r WHERE r.project_id = ",
        store::ROLE_COLUMNS
    ));
    builder
        .push_bind(project_id)
        .push(" AND r.status = 'active'");
    if let Some(grants) = &teams {
        builder
            .push(" AND (r.team_id IS NULL OR r.team_id = ANY(")
            .push_bind(grants.clone())
            .push("))");
    }
    if let Some(team_id) = team_id {
        builder.push(" AND r.team_id = ").push_bind(team_id);
    }
    match scope.as_deref() {
        Some("shared") => {
            builder.push(" AND r.team_id IS NULL");
        }
        Some("team") => {
            builder.push(" AND r.team_id IS NOT NULL");
        }
        _ => {}
    }
    if let Some(role_key) = role_key.as_deref() {
        builder.push(" AND r.key = ").push_bind(role_key);
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (r.created_at, r.id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    let fetch_limit = i64::from(limit) + 1;
    builder
        .push(" ORDER BY r.created_at DESC, r.id DESC LIMIT ")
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
        let role = store::role_from_row(row)?;
        last_position = Some(CursorPosition {
            created_at: role.created_at,
            id: role.id,
        });
        items.push(role_ext_view(&mut connection, &role, teams.as_deref()).await?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope_id, position))
            .transpose()?
    } else {
        None
    };
    let page = RoleExtPage {
        items,
        next_cursor,
        has_more,
    };
    json_ok(&page, None)
}

async fn create_role(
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
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::RoleManage).await?;
    let body: CreateRoleBody = read_json_body(request).await?;
    let mut issues = validate_key(&body.key);
    issues.extend(validate_team_name_for_role(&body.name));
    validate_role_fields(
        Some(&body.name),
        body.description.as_deref().map(Some),
        body.agent_name.as_deref(),
        body.model.as_deref().map(Some),
        body.variant.as_deref().map(Some),
        body.prompt.as_deref(),
        body.permissions.as_ref(),
        &mut issues,
    );
    let (mut tag_issues, required_capabilities) =
        atrium_contracts::capabilities::normalize_requirement_tags(
            Vec::new(),
            "/required_capabilities",
            &body.required_capabilities,
        );
    issues.append(&mut tag_issues);
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let team_id = match body.team_id {
        Some(team_id) => {
            teams::validate_team_in_project_in_tx(
                &mut tx,
                project_id,
                Some(team_id),
                true,
                "/team_id",
            )
            .await?
        }
        None => Some(teams::default_team_id_in_tx(&mut tx, project_id).await?),
    };
    let now = state.auth().now();
    let role_id = Uuid::now_v7();
    let description = body.description.clone().unwrap_or_default();
    let agent_name = body
        .agent_name
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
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
    let prompt = body.prompt.clone().unwrap_or_default();
    let permissions = body.permissions.clone().unwrap_or_default();
    sqlx::query(
        "INSERT INTO roles \
         (id, project_id, key, name, description, system, status, team_id, required_capabilities, \
          agent_name, model, prompt, permissions, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, false, 'active', $6, $7, $8, $9, $10, $11, $12, $12)",
    )
    .bind(role_id)
    .bind(project_id)
    .bind(&body.key)
    .bind(body.name.trim())
    .bind(&description)
    .bind(team_id)
    .bind(&required_capabilities)
    .bind(&agent_name)
    .bind(model.as_deref())
    .bind(&prompt)
    .bind(Json(serde_json::Value::Object(permissions)))
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| write_error(&error, "Role key already exists in this team."))?;
    let role = store::fetch_role(tx.as_mut(), project_id, role_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::RoleCreated)
        .with_project_id(project_id)
        .with_target_ref("role", role_id)
        .with_metadata(json!({
            "key": role.key,
            "name": role.name,
            "team_id": role.team_id,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let view = role_ext_view(&mut conn, &role, principal.allowed_team_ids().as_deref()).await?;
    json_ok(&view, Some(BASELINE_REVISION))
}

fn validate_team_name_for_role(name: &str) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if name.trim().is_empty() {
        issues.push(ValidationIssue::body(
            "/name",
            "required",
            "Must not be blank.",
        ));
    }
    issues
}

async fn update_role(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, role_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let role_id = parse_path_uuid(&role_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::RoleManage).await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateRoleBody = read_json_body(request).await?;
    check_expected_revision(body.expected_revision, if_match, BASELINE_REVISION)?;
    let Some(role) = store::fetch_role(tx.as_mut(), project_id, role_id).await? else {
        return Err(ApiError::not_found());
    };
    if let Some(team_id) = body.team_id
        && Some(team_id) != role.team_id
    {
        return Err(conflict_error("Role team scope is immutable."));
    }
    let mut issues = Vec::new();
    validate_role_fields(
        body.name.as_deref(),
        body.description.as_ref().map(|value| value.as_deref()),
        body.agent_name.as_deref(),
        body.model.as_ref().map(|value| value.as_deref()),
        body.variant.as_ref().map(|value| value.as_deref()),
        body.prompt.as_deref(),
        body.permissions.as_ref(),
        &mut issues,
    );
    let normalized_capabilities = match &body.required_capabilities {
        Some(tags) => {
            let (mut tag_issues, normalized) =
                atrium_contracts::capabilities::normalize_requirement_tags(
                    Vec::new(),
                    "/required_capabilities",
                    tags,
                );
            issues.append(&mut tag_issues);
            Some(normalized)
        }
        None => None,
    };
    let has_mutation = body.name.is_some()
        || body.description.is_some()
        || body.agent_name.is_some()
        || body.model.is_some()
        || body.variant.is_some()
        || body.prompt.is_some()
        || body.permissions.is_some()
        || body.required_capabilities.is_some();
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
    let has_description = body.description.is_some();
    let has_model = body.model.is_some() || body.variant.is_some();
    let has_permissions = body.permissions.is_some();
    let mut changed_fields = Vec::new();
    if body.name.is_some() {
        changed_fields.push("name");
    }
    if has_description {
        changed_fields.push("description");
    }
    if body.agent_name.is_some() {
        changed_fields.push("agent_name");
    }
    if has_model {
        changed_fields.push("model");
    }
    if body.prompt.is_some() {
        changed_fields.push("prompt");
    }
    if has_permissions {
        changed_fields.push("permissions");
    }
    if body.required_capabilities.is_some() {
        changed_fields.push("required_capabilities");
    }
    let name = body
        .name
        .as_deref()
        .map_or_else(|| role.name.clone(), |value| value.trim().to_owned());
    let description = match body.description {
        Some(value) => value.unwrap_or_default(),
        None => role.description.clone(),
    };
    let agent_name = body
        .agent_name
        .as_deref()
        .map_or_else(|| role.agent_name.clone(), |value| value.trim().to_owned());
    let model = {
        let mut next = match body.model {
            Some(value) => value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned),
            None => role.model.clone(),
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
    let prompt = body.prompt.clone().unwrap_or_else(|| role.prompt.clone());
    let permissions = body
        .permissions
        .clone()
        .unwrap_or_else(|| role.permissions.clone());
    let required_capabilities = normalized_capabilities
        .clone()
        .unwrap_or_else(|| role.required_capabilities.clone());
    let now = state.auth().now();
    sqlx::query(
        "UPDATE roles SET name = $3, description = $4, agent_name = $5, model = $6, \
         prompt = $7, permissions = $8, required_capabilities = $10, updated_at = $9 \
         WHERE project_id = $1 AND id = $2 AND status = 'active'",
    )
    .bind(project_id)
    .bind(role_id)
    .bind(&name)
    .bind(&description)
    .bind(&agent_name)
    .bind(model.as_deref())
    .bind(&prompt)
    .bind(Json(serde_json::Value::Object(permissions)))
    .bind(now)
    .bind(&required_capabilities)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated = store::fetch_role(tx.as_mut(), project_id, role_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::RoleUpdated)
        .with_project_id(project_id)
        .with_target_ref("role", role_id)
        .with_metadata(json!({
            "key": updated.key,
            "is_system": updated.system,
            "fields": changed_fields,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let mut conn = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let view = role_ext_view(&mut conn, &updated, principal.allowed_team_ids().as_deref()).await?;
    json_ok(&view, Some(BASELINE_REVISION))
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/roles",
            get(list_roles).post(create_role),
        )
        .route(
            "/api/v1/projects/{project_id}/roles/{role_id}",
            patch(update_role),
        )
}
