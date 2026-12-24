//! Project teams, team-scoped role authoring and roster parity routes.
#![allow(clippy::all, clippy::pedantic)]
//!
//! Routes under `/api/v1/projects/{project_id}`:
//!
//! - `GET|POST /teams`, `GET|PATCH|DELETE /teams/{team_id}`
//! - `POST /teams/{team_id}/archive|restore|make-default`
//! - `POST /roles/draft-assistant` (deterministic, read-only safe template draft)
//!
//! Extension routes for roles/agents live in the existing projects handlers, which use the
//! helpers in this module to validate team scope, desk uniqueness and capacity.

use std::collections::BTreeMap;

use atrium_contracts::common::{Metadata, PageQuery};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::ai::{ProviderError, build_provider};
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::projects::access::{
    authorize_read, lock_and_authorize, record_audit_in_tx, require_actor,
};
use crate::projects::http::{
    CursorPosition, body_validation_failed, check_expected_revision, conflict_error,
    database_error, decode_cursor, encode_cursor, internal_error, json_ok, no_content_response,
    parse_if_match, parse_path_uuid, parse_query, query_validation_failed, read_json_body,
    read_json_body_or_default, timestamp_from_datetime, write_error,
};
use crate::queue::QueueActor;
use crate::queue::tx::{NewEvent, append_event_in_tx};

/// Maximum number of active (enabled) agents allowed per project (capacity guard).
pub const MAX_ACTIVE_AGENTS_PER_PROJECT: i64 = 500;
/// Maximum roster desk index accepted by the service/DB check.
pub const MAX_DESK_INDEX: i32 = 100_000;
/// Allowed team icon tokens.
pub const TEAM_ICONS: &[&str] = &[
    "code",
    "megaphone",
    "people",
    "calculator",
    "briefcase",
    "wrench",
    "folders",
    "sparkles",
];
/// Allowed team preset tokens.
pub const TEAM_PRESETS: &[&str] = &["development", "marketing", "hr", "accounting", "custom"];
/// Reserved team slugs that are never accepted.
pub const RESERVED_TEAM_SLUGS: &[&str] = &["shared", "all"];

/// Stored team row plus aggregated usage counts returned by team endpoints.
#[derive(Debug, Clone)]
pub struct TeamRow {
    /// Team id.
    pub id: Uuid,
    /// Owning project.
    pub project_id: Uuid,
    /// Display name.
    pub name: String,
    /// Stable lowercase slug.
    pub slug: String,
    /// Lowercase `#rrggbb` color.
    pub color: String,
    /// Icon token.
    pub icon: String,
    /// Optional description.
    pub description: Option<String>,
    /// Preset token.
    pub preset: String,
    /// True for the single default team of the project.
    pub is_default: bool,
    /// Archive timestamp.
    pub archived_at: Option<OffsetDateTime>,
    /// Optimistic revision.
    pub revision: u64,
    /// Creation timestamp.
    pub created_at: OffsetDateTime,
    /// Update timestamp.
    pub updated_at: OffsetDateTime,
    /// All agents assigned to the team (active + disabled).
    pub agent_count: u64,
    /// Enabled agents assigned to the team.
    pub active_agent_count: u64,
    /// Non-deleted tasks assigned to the team.
    pub task_count: u64,
    /// Roles scoped to the team.
    pub role_count: u64,
    /// Temporary boosts targeting the team.
    pub boost_count: u64,
}

impl TeamRow {
    /// Converts the stored row into the JSON response model.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a timestamp cannot be represented on the wire.
    pub fn to_view(&self) -> ApiResult<TeamView> {
        Ok(TeamView {
            id: self.id,
            project_id: self.project_id,
            name: self.name.clone(),
            slug: self.slug.clone(),
            color: self.color.clone(),
            icon: self.icon.clone(),
            description: self.description.clone(),
            preset: self.preset.clone(),
            is_default: self.is_default,
            archived_at: self.archived_at.map(timestamp_from_datetime).transpose()?,
            revision: self.revision,
            counts: TeamCountsView {
                agents: self.agent_count,
                active_agents: self.active_agent_count,
                tasks: self.task_count,
                roles: self.role_count,
                boosts: self.boost_count,
            },
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Team read model returned by team endpoints.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamView {
    /// Team id.
    pub id: Uuid,
    /// Owning project id.
    pub project_id: Uuid,
    /// Display name.
    pub name: String,
    /// Stable slug.
    pub slug: String,
    /// Lowercase `#rrggbb` color.
    pub color: String,
    /// Icon token.
    pub icon: String,
    /// Optional description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Preset token.
    pub preset: String,
    /// True for the single default team.
    pub is_default: bool,
    /// Archive timestamp when archived.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<Timestamp>,
    /// Optimistic concurrency revision.
    pub revision: u64,
    /// Usage counts for the team.
    pub counts: TeamCountsView,
    /// Creation timestamp.
    pub created_at: Timestamp,
    /// Last update timestamp.
    pub updated_at: Timestamp,
}

/// Team usage counters.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct TeamCountsView {
    /// All agents in the team.
    pub agents: u64,
    /// Enabled agents in the team.
    pub active_agents: u64,
    /// Non-deleted tasks in the team.
    pub tasks: u64,
    /// Roles scoped to the team.
    pub roles: u64,
    /// Boosts targeting the team.
    pub boosts: u64,
}

/// Cursor page of teams.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamPage {
    /// Team items in newest-first order.
    pub items: Vec<TeamView>,
    /// Opaque cursor for the next page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    /// True when more items exist beyond this page.
    pub has_more: bool,
}

/// `POST /api/v1/projects/{project_id}/teams` request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateTeamRequest {
    /// Display name (1..=60 chars).
    pub name: String,
    /// Optional slug; derived from the name when omitted.
    #[serde(default)]
    pub slug: Option<String>,
    /// Optional `#rrggbb` color (defaults to `#38bdf8`).
    #[serde(default)]
    pub color: Option<String>,
    /// Optional icon token (defaults to `code`).
    #[serde(default)]
    pub icon: Option<String>,
    /// Optional description (<= 400 chars).
    #[serde(default)]
    pub description: Option<String>,
    /// Optional preset token (defaults to `custom`).
    #[serde(default)]
    pub preset: Option<String>,
}

/// `PATCH /api/v1/projects/{project_id}/teams/{team_id}` request body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateTeamRequest {
    /// New display name.
    #[serde(default)]
    pub name: Option<String>,
    /// New lowercase hex color.
    #[serde(default)]
    pub color: Option<String>,
    /// New icon token.
    #[serde(default)]
    pub icon: Option<String>,
    /// New description; explicit `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub description: Option<Option<String>>,
    /// Optional expected revision (alternative to `If-Match`).
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// `DELETE /api/v1/projects/{project_id}/teams/{team_id}` optional request body.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteTeamRequest {
    /// Exact team name confirmation when provided.
    #[serde(default)]
    pub confirmation: Option<String>,
}

/// Deterministic role draft assistant request.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleDraftAssistantRequest {
    /// Optional role name hint.
    #[serde(default)]
    pub name: Option<String>,
    /// Optional role key hint.
    #[serde(default)]
    pub key: Option<String>,
    /// Human brief describing the desired role behaviour.
    #[serde(default)]
    pub brief: Option<String>,
    /// Optional team scope hint (validated when present).
    #[serde(default)]
    pub team_id: Option<Uuid>,
}

/// Deterministic role draft response (never persisted automatically).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleDraftAssistantView {
    /// `deterministic_template` when no native provider is configured, or `native_provider` when
    /// the configured provider generated and validated the draft.
    pub source: String,
    /// Suggested role name.
    pub name: String,
    /// Suggested lowercase snake_case role key.
    pub key: String,
    /// Suggested OpenCode agent name.
    pub agent_name: String,
    /// Suggested optional model ref (null: inherit runtime default).
    pub model: Option<String>,
    /// Suggested system prompt (redacted, bounded template).
    pub prompt: String,
    /// Safe read-mostly permissions object.
    pub permissions: Metadata,
    /// Optional team id echoed from the request when valid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_id: Option<Uuid>,
    /// Always true: the draft must be reviewed and submitted by a human.
    pub requires_human_confirmation: bool,
}

fn deserialize_double_option<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

/// Derives a lowercase slug from a team name; falls back to `team-<8 hex>`.
#[must_use]
pub fn derive_team_slug(name: &str, fallback_id: Uuid) -> String {
    let mut slug = String::new();
    let mut previous_hyphen = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            previous_hyphen = false;
        } else if !previous_hyphen && !slug.is_empty() {
            slug.push('-');
            previous_hyphen = true;
        }
    }
    let mut slug = slug.trim_matches('-').to_owned();
    if slug.len() > 60 {
        slug.truncate(60);
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    if slug.is_empty() {
        let short: String = fallback_id.simple().to_string().chars().take(8).collect();
        slug = format!("team-{short}");
    }
    slug
}

/// Validates a team name (trimmed 1..=60 chars, no control characters).
pub fn validate_team_name(name: &str, path: &str) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let trimmed = name.trim();
    if trimmed.is_empty() {
        issues.push(ValidationIssue::body(
            path,
            "required",
            "Must not be blank.",
        ));
    } else if trimmed.chars().count() > 60 {
        issues.push(ValidationIssue::body(
            path,
            "too_long",
            "Must be at most 60 characters.",
        ));
    } else if trimmed.chars().any(char::is_control) {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Must not contain control characters.",
        ));
    }
    issues
}

/// Validates a team slug.
pub fn validate_team_slug(slug: &str, path: &str) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let valid = !slug.is_empty()
        && slug.len() <= 60
        && slug
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !slug.contains("--")
        && !slug.starts_with('-')
        && !slug.ends_with('-');
    if !valid {
        issues.push(ValidationIssue::body(
            path,
            "invalid_format",
            "Must be lowercase letters, digits and single hyphens.",
        ));
    } else if RESERVED_TEAM_SLUGS.contains(&slug) {
        issues.push(ValidationIssue::body(path, "reserved", "Slug is reserved."));
    }
    issues
}

/// Validates optional team visual/description fields, returning normalized values.
pub fn validate_team_fields(
    color: Option<&str>,
    icon: Option<&str>,
    description: Option<&str>,
    preset: Option<&str>,
    issues: &mut Vec<ValidationIssue>,
) {
    if let Some(color) = color {
        let valid = color.len() == 7
            && color.starts_with('#')
            && color[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if !valid {
            issues.push(ValidationIssue::body(
                "/color",
                "invalid_format",
                "Must be a lowercase #rrggbb hex color.",
            ));
        }
    }
    if let Some(icon) = icon
        && !TEAM_ICONS.contains(&icon)
    {
        issues.push(ValidationIssue::body(
            "/icon",
            "invalid_enum",
            "Unknown team icon.",
        ));
    }
    if let Some(description) = description
        && description.chars().count() > 400
    {
        issues.push(ValidationIssue::body(
            "/description",
            "too_long",
            "Must be at most 400 characters.",
        ));
    }
    if let Some(preset) = preset
        && !TEAM_PRESETS.contains(&preset)
    {
        issues.push(ValidationIssue::body(
            "/preset",
            "invalid_enum",
            "Unknown team preset.",
        ));
    }
}

fn team_columns() -> &'static str {
    "t.id, t.project_id, t.name, t.slug, t.color, t.icon, t.description, t.preset, \
     t.is_default, t.archived_at, t.revision, t.created_at, t.updated_at, \
     (SELECT count(*) FROM agent_instances a WHERE a.team_id = t.id)::bigint AS agent_count, \
     (SELECT count(*) FROM agent_instances a WHERE a.team_id = t.id AND a.status = 'active')::bigint AS active_agent_count, \
     (SELECT count(*) FROM tasks k WHERE k.team_id = t.id AND k.deleted_at IS NULL)::bigint AS task_count, \
     (SELECT count(*) FROM roles r WHERE r.team_id = t.id)::bigint AS role_count, \
     (SELECT count(*) FROM temporary_boosts b WHERE b.team_id = t.id)::bigint AS boost_count"
}

fn map_team_row(row: &sqlx::postgres::PgRow) -> ApiResult<TeamRow> {
    let count = |name: &str| -> ApiResult<u64> {
        let raw: i64 = row.try_get(name).map_err(|_| ApiError::internal_error())?;
        u64::try_from(raw).map_err(|_| ApiError::internal_error())
    };
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(TeamRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        name: row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?,
        slug: row
            .try_get("slug")
            .map_err(|_| ApiError::internal_error())?,
        color: row
            .try_get("color")
            .map_err(|_| ApiError::internal_error())?,
        icon: row
            .try_get("icon")
            .map_err(|_| ApiError::internal_error())?,
        description: row
            .try_get("description")
            .map_err(|_| ApiError::internal_error())?,
        preset: row
            .try_get("preset")
            .map_err(|_| ApiError::internal_error())?,
        is_default: row
            .try_get("is_default")
            .map_err(|_| ApiError::internal_error())?,
        archived_at: row
            .try_get("archived_at")
            .map_err(|_| ApiError::internal_error())?,
        revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
        agent_count: count("agent_count")?,
        active_agent_count: count("active_agent_count")?,
        task_count: count("task_count")?,
        role_count: count("role_count")?,
        boost_count: count("boost_count")?,
    })
}

/// Fetches one team row with counts scoped to a project.
pub async fn fetch_team_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Uuid,
) -> ApiResult<Option<TeamRow>> {
    let sql = format!(
        "SELECT {} FROM teams t WHERE t.project_id = $1 AND t.id = $2",
        team_columns()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(team_id)
        .fetch_optional(conn)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_team_row).transpose()
}

/// Returns the project's default team id, failing internal if the invariant is broken.
pub async fn default_team_id_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Uuid> {
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM teams WHERE project_id = $1 AND is_default LIMIT 1")
            .bind(project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    id.ok_or_else(ApiError::internal_error)
}

/// Validates that `team_id` exists in the project and (for writes) is not archived.
pub async fn validate_team_in_project_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    team_id: Option<Uuid>,
    require_active: bool,
    path: &str,
) -> ApiResult<Option<Uuid>> {
    let Some(team_id) = team_id else {
        return Ok(None);
    };
    let row = sqlx::query("SELECT id, archived_at FROM teams WHERE project_id = $1 AND id = $2")
        .bind(project_id)
        .bind(team_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            path,
            "not_found",
            "Team does not exist in this project.",
        )]));
    };
    let archived_at: Option<OffsetDateTime> = row
        .try_get("archived_at")
        .map_err(|_| ApiError::internal_error())?;
    if require_active && archived_at.is_some() {
        return Err(conflict_error("Team is archived."));
    }
    Ok(Some(team_id))
}

/// Locks and authorizes a team mutation, returning the team's active/archived state.
pub async fn lock_team_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    team_id: Uuid,
    require_active: bool,
) -> ApiResult<TeamRow> {
    let _ = sqlx::query("SELECT 1 FROM teams WHERE project_id = $1 AND id = $2 FOR UPDATE")
        .bind(project_id)
        .bind(team_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let team = fetch_team_in_conn(tx.as_mut(), project_id, team_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if require_active && team.archived_at.is_some() {
        return Err(conflict_error("Team is archived."));
    }
    Ok(team)
}

/// Finds the next free project-wide desk index (max + 1, starting at 0).
pub async fn next_free_desk_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<i32> {
    let max: Option<i32> =
        sqlx::query_scalar("SELECT MAX(desk_index) FROM agent_instances WHERE project_id = $1")
            .bind(project_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    Ok(max.map_or(0, |value| value.saturating_add(1)))
}

/// Ensures a desk index is free in the project (excluding one agent on update).
pub async fn ensure_desk_available_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    desk_index: i32,
    exclude_agent_id: Option<Uuid>,
) -> ApiResult<()> {
    if !(0..=MAX_DESK_INDEX).contains(&desk_index) {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/desk_index",
            "out_of_range",
            format!("Must be between 0 and {MAX_DESK_INDEX}."),
        )]));
    }
    let occupied: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM agent_instances \
         WHERE project_id = $1 AND desk_index = $2 AND ($3::uuid IS NULL OR id <> $3) \
         LIMIT 1",
    )
    .bind(project_id)
    .bind(desk_index)
    .bind(exclude_agent_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if occupied.is_some() {
        return Err(conflict_error("Desk is already occupied."));
    }
    Ok(())
}

/// Capacity guard: refuses creating/enabling another active agent past the project cap.
pub async fn ensure_agent_capacity_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    exclude_agent_id: Option<Uuid>,
) -> ApiResult<()> {
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM agent_instances \
         WHERE project_id = $1 AND status = 'active' AND ($2::uuid IS NULL OR id <> $2)",
    )
    .bind(project_id)
    .bind(exclude_agent_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if active >= MAX_ACTIVE_AGENTS_PER_PROJECT {
        return Err(
            ApiError::new(ErrorCode::Conflict, "Project agent capacity reached.")
                .with_details(json!({ "max_active_agents": MAX_ACTIVE_AGENTS_PER_PROJECT })),
        );
    }
    Ok(())
}

async fn append_team_event(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    event_type: &'static str,
    team: &TeamRow,
    actor_account: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let event = NewEvent::new(
        event_type,
        Some(project_id),
        QueueActor::User(actor_account),
        json!({
            "team_id": team.id,
            "slug": team.slug,
            "name": team.name,
            "is_default": team.is_default,
            "archived": team.archived_at.is_some(),
            "revision": team.revision,
        }),
        now,
    )
    .with_resource("team", team.id.to_string(), Some(team.revision));
    append_event_in_tx(tx, &event)
        .await
        .map_err(ApiError::from)?;
    Ok(())
}

async fn list_teams(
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
    authorize_read(&mut connection, project_id, &actor, Capability::ProjectRead).await?;
    let query: PageQuery = parse_query(&request)?;
    let limit = query
        .effective_limit()
        .map_err(|issue| query_validation_failed(vec![issue]))?;
    let scope = format!("teams:v1:project={project_id}");
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = QueryBuilder::<Postgres>::new(format!(
        "SELECT {} FROM teams t WHERE t.project_id = ",
        team_columns()
    ));
    builder.push_bind(project_id);
    if let Some(teams) = principal.allowed_team_ids() {
        builder.push(" AND t.id=ANY(").push_bind(teams).push(")");
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (t.created_at, t.id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    builder
        .push(" ORDER BY t.created_at DESC, t.id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(&mut *connection)
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last = None;
    for row in rows.iter().take(page_size) {
        let record = map_team_row(row)?;
        last = Some(CursorPosition {
            created_at: record.created_at,
            id: record.id,
        });
        items.push(record.to_view()?);
    }
    let next_cursor = if has_more {
        last.map(|pos| encode_cursor(&scope, pos)).transpose()?
    } else {
        None
    };
    json_ok(
        &TeamPage {
            items,
            next_cursor,
            has_more,
        },
        None,
    )
}

async fn create_team(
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
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;
    let body: CreateTeamRequest = read_json_body(request).await?;
    let mut issues = validate_team_name(&body.name, "/name");
    validate_team_fields(
        body.color.as_deref(),
        body.icon.as_deref(),
        body.description.as_deref(),
        body.preset.as_deref(),
        &mut issues,
    );
    let team_id = Uuid::now_v7();
    let slug = match body.slug.as_deref() {
        Some(slug) => {
            issues.extend(validate_team_slug(slug, "/slug"));
            slug.to_owned()
        }
        None => derive_team_slug(&body.name, team_id),
    };
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let name = body.name.trim();
    let color = body
        .color
        .as_deref()
        .map_or_else(|| "#38bdf8".to_owned(), str::to_ascii_lowercase);
    let icon = body.icon.clone().unwrap_or_else(|| "code".to_owned());
    let preset = body.preset.clone().unwrap_or_else(|| "custom".to_owned());
    let description = body
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let now = state.auth().now();
    let inserted = sqlx::query(
        "INSERT INTO teams (id, project_id, name, slug, color, icon, description, preset, \
         is_default, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, false, 1, $9, $9) \
         RETURNING id",
    )
    .bind(team_id)
    .bind(project_id)
    .bind(name)
    .bind(&slug)
    .bind(&color)
    .bind(&icon)
    .bind(description.as_deref())
    .bind(&preset)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| write_error(&error, "Team name or slug already exists in this project."))?;
    let _ = inserted;
    let team = fetch_team_in_conn(tx.as_mut(), project_id, team_id)
        .await?
        .ok_or_else(ApiError::internal_error)?;
    let audit = AuditRecord::custom(actor.audit_actor(), "team.created")
        .with_project_id(project_id)
        .with_target_ref("team", team_id)
        .with_metadata(json!({ "slug": team.slug, "name": team.name, "preset": team.preset }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    append_team_event(
        &mut tx,
        project_id,
        "team.created",
        &team,
        actor.account_id,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&team.to_view()?, Some(team.revision))
}

async fn get_team(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, team_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let team_id = parse_path_uuid(&team_id)?;
    if !principal.allows_team(Some(team_id)) {
        return Err(ApiError::not_found());
    }
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    authorize_read(&mut connection, project_id, &actor, Capability::ProjectRead).await?;
    let team = fetch_team_in_conn(&mut connection, project_id, team_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    json_ok(&team.to_view()?, Some(team.revision))
}

async fn update_team(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, team_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let team_id = parse_path_uuid(&team_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateTeamRequest = read_json_body(request).await?;
    check_expected_revision(body.expected_revision, if_match, {
        let current = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
        current.revision
    })?;
    let team = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    if team.archived_at.is_some() {
        return Err(conflict_error("Team is archived."));
    }
    let mut issues = Vec::new();
    if let Some(name) = body.name.as_deref() {
        issues.extend(validate_team_name(name, "/name"));
    }
    validate_team_fields(
        body.color.as_deref(),
        body.icon.as_deref(),
        body.description.as_ref().and_then(|value| value.as_deref()),
        None,
        &mut issues,
    );
    if body.name.is_none()
        && body.color.is_none()
        && body.icon.is_none()
        && body.description.is_none()
    {
        issues.push(ValidationIssue::body(
            "",
            "required",
            "At least one mutable field must be provided.",
        ));
    }
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let name = body
        .name
        .as_deref()
        .map_or_else(|| team.name.clone(), |value| value.trim().to_owned());
    let color = body
        .color
        .as_deref()
        .map_or_else(|| team.color.clone(), str::to_ascii_lowercase);
    let icon = body.icon.clone().unwrap_or_else(|| team.icon.clone());
    let description = match body.description {
        Some(value) => value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned),
        None => team.description.clone(),
    };
    let now = state.auth().now();
    let row = sqlx::query(
        "UPDATE teams SET name = $3, color = $4, icon = $5, description = $6, \
         revision = revision + 1, updated_at = $7 \
         WHERE project_id = $1 AND id = $2 AND revision = $8 RETURNING id",
    )
    .bind(project_id)
    .bind(team_id)
    .bind(&name)
    .bind(&color)
    .bind(&icon)
    .bind(description.as_deref())
    .bind(now)
    .bind(i64::try_from(team.revision).map_err(|_| ApiError::internal_error())?)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| write_error(&error, "Team name already exists in this project."))?
    .ok_or_else(|| crate::api::http::revision_conflict_error(team.revision))?;
    let updated = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    let audit = AuditRecord::custom(actor.audit_actor(), "team.updated")
        .with_project_id(project_id)
        .with_target_ref("team", team_id)
        .with_metadata(
            json!({ "slug": updated.slug, "name": updated.name, "revision": updated.revision }),
        );
    record_audit_in_tx(&mut tx, &context, audit).await?;
    append_team_event(
        &mut tx,
        project_id,
        "team.updated",
        &updated,
        actor.account_id,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let _ = row;
    json_ok(&updated.to_view()?, Some(updated.revision))
}

async fn archive_team(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, team_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let team_id = parse_path_uuid(&team_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;
    let team = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    if team.is_default {
        return Err(conflict_error("Default team cannot be archived."));
    }
    let has_system_orchestrator: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM agent_instances \
         WHERE project_id = $1 AND team_id = $2 AND system_managed)",
    )
    .bind(project_id)
    .bind(team_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if has_system_orchestrator {
        return Err(conflict_error(
            "A team containing the system-managed Orchestrator cannot be archived.",
        ));
    }
    if team.archived_at.is_some() {
        tx.commit().await.map_err(|error| database_error(&error))?;
        return json_ok(&team.to_view()?, Some(team.revision));
    }
    let active_teams: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM teams WHERE project_id = $1 AND archived_at IS NULL",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if active_teams <= 1 {
        return Err(conflict_error("The last active team cannot be archived."));
    }
    let now = state.auth().now();
    let active_boost: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM temporary_boosts \
         WHERE project_id = $1 AND team_id = $2 AND released_at IS NULL AND revoked_at IS NULL \
           AND expires_at > $3 LIMIT 1",
    )
    .bind(project_id)
    .bind(team_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if active_boost.is_some() {
        return Err(conflict_error("Team has an active temporary boost."));
    }
    sqlx::query(
        "UPDATE teams SET archived_at = $3, revision = revision + 1, updated_at = $3 \
         WHERE project_id = $1 AND id = $2",
    )
    .bind(project_id)
    .bind(team_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    let audit = AuditRecord::custom(actor.audit_actor(), "team.archived")
        .with_project_id(project_id)
        .with_target_ref("team", team_id)
        .with_metadata(json!({ "slug": updated.slug, "revision": updated.revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    append_team_event(
        &mut tx,
        project_id,
        "team.archived",
        &updated,
        actor.account_id,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&updated.to_view()?, Some(updated.revision))
}

async fn restore_team(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, team_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let team_id = parse_path_uuid(&team_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;
    let team = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    if team.archived_at.is_none() {
        tx.commit().await.map_err(|error| database_error(&error))?;
        return json_ok(&team.to_view()?, Some(team.revision));
    }
    let now = state.auth().now();
    sqlx::query(
        "UPDATE teams SET archived_at = NULL, revision = revision + 1, updated_at = $3 \
         WHERE project_id = $1 AND id = $2",
    )
    .bind(project_id)
    .bind(team_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    let audit = AuditRecord::custom(actor.audit_actor(), "team.restored")
        .with_project_id(project_id)
        .with_target_ref("team", team_id)
        .with_metadata(json!({ "slug": updated.slug, "revision": updated.revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    append_team_event(
        &mut tx,
        project_id,
        "team.restored",
        &updated,
        actor.account_id,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&updated.to_view()?, Some(updated.revision))
}

async fn make_default_team(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, team_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let team_id = parse_path_uuid(&team_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;
    let team = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    if team.archived_at.is_some() {
        return Err(conflict_error(
            "Archived team cannot become the default team.",
        ));
    }
    if team.is_default {
        tx.commit().await.map_err(|error| database_error(&error))?;
        return json_ok(&team.to_view()?, Some(team.revision));
    }
    let now = state.auth().now();
    sqlx::query(
        "UPDATE teams SET is_default = false, revision = revision + 1, updated_at = $3 \
         WHERE project_id = $1 AND is_default AND id <> $2",
    )
    .bind(project_id)
    .bind(team_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    sqlx::query(
        "UPDATE teams SET is_default = true, revision = revision + 1, updated_at = $3 \
         WHERE project_id = $1 AND id = $2",
    )
    .bind(project_id)
    .bind(team_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    let audit = AuditRecord::custom(actor.audit_actor(), "team.default_changed")
        .with_project_id(project_id)
        .with_target_ref("team", team_id)
        .with_metadata(json!({ "slug": updated.slug, "revision": updated.revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    append_team_event(
        &mut tx,
        project_id,
        "team.default_changed",
        &updated,
        actor.account_id,
        now,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&updated.to_view()?, Some(updated.revision))
}

async fn delete_team(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, team_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let team_id = parse_path_uuid(&team_id)?;
    let body: DeleteTeamRequest = read_json_body_or_default(request).await?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;
    let team = lock_team_in_tx(&mut tx, project_id, team_id, false).await?;
    if let Some(confirmation) = body.confirmation.as_deref()
        && confirmation.trim() != team.name
    {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Team name confirmation does not match.",
        ));
    }
    if team.agent_count + team.task_count + team.role_count + team.boost_count > 0 {
        return Err(
            ApiError::new(ErrorCode::Conflict, "Team is in use and cannot be deleted.")
                .with_details(json!({
                    "agents": team.agent_count,
                    "tasks": team.task_count,
                    "roles": team.role_count,
                    "boosts": team.boost_count,
                })),
        );
    }
    // Cascading the last grant would turn a team credential into a
    // project-wide credential. ON DELETE SET NULL would also make historical
    // run assignments indistinguishable from intentionally shared roles.
    let referenced: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM personal_access_token_teams g
            JOIN personal_access_tokens p ON p.id=g.token_id
            WHERE g.team_id=$1 AND p.revoked_at IS NULL)
          OR EXISTS(SELECT 1 FROM agent_token_teams g JOIN agent_tokens a ON a.id=g.token_id
            WHERE g.team_id=$1 AND a.revoked_at IS NULL)
          OR EXISTS(SELECT 1 FROM runs WHERE agent_team_id=$1 OR reviewer_team_id=$1)
          OR EXISTS(SELECT 1 FROM knowledge_documents WHERE team_id=$1)",
    )
    .bind(team_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if referenced {
        return Err(conflict_error(
            "This team still has token grants, run history or knowledge. Archive it to preserve access restrictions.",
        ));
    }
    let has_system_orchestrator: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM agent_instances \
         WHERE project_id = $1 AND team_id = $2 AND system_managed)",
    )
    .bind(project_id)
    .bind(team_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if has_system_orchestrator {
        return Err(conflict_error(
            "The system-managed Orchestrator's team cannot be deleted.",
        ));
    }
    let active_teams: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM teams WHERE project_id = $1 AND archived_at IS NULL",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let now = state.auth().now();
    if team.is_default {
        if active_teams <= 1 {
            return Err(conflict_error("The last active team cannot be deleted."));
        }
        // Promote the oldest remaining active team as the new default before deleting.
        let replacement: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM teams \
             WHERE project_id = $1 AND id <> $2 AND archived_at IS NULL \
             ORDER BY created_at ASC, id ASC LIMIT 1",
        )
        .bind(project_id)
        .bind(team_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let Some(replacement) = replacement else {
            return Err(conflict_error("The last active team cannot be deleted."));
        };
        sqlx::query(
            "UPDATE teams SET is_default = false, revision = revision + 1, updated_at = $3 \
             WHERE project_id = $1 AND id = $2",
        )
        .bind(project_id)
        .bind(team_id)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        sqlx::query(
            "UPDATE teams SET is_default = true, revision = revision + 1, updated_at = $3 \
             WHERE project_id = $1 AND id = $2",
        )
        .bind(project_id)
        .bind(replacement)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    } else if active_teams <= 1 {
        return Err(conflict_error("The last active team cannot be deleted."));
    }
    sqlx::query("DELETE FROM teams WHERE project_id = $1 AND id = $2")
        .bind(project_id)
        .bind(team_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| write_error(&error, "Team is in use and cannot be deleted."))?;
    let audit = AuditRecord::custom(actor.audit_actor(), "team.deleted")
        .with_project_id(project_id)
        .with_target_ref("team", team_id)
        .with_metadata(json!({ "slug": team.slug, "name": team.name }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    let event = NewEvent::new(
        "team.deleted",
        Some(project_id),
        QueueActor::User(actor.account_id),
        json!({ "team_id": team_id, "slug": team.slug, "name": team.name }),
        now,
    )
    .with_resource("team", team_id.to_string(), None);
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(ApiError::from)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(no_content_response())
}

fn snake_case(value: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    let mut out = out.trim_matches('_').to_owned();
    if out.is_empty() {
        out.push_str("custom_role");
    }
    if out.len() > 64 {
        out.truncate(64);
        while out.ends_with('_') {
            out.pop();
        }
    }
    if out.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        out.insert_str(0, "role_");
    }
    out
}

async fn draft_role_assistant(
    State(state): State<AppState>,
    principal: Principal,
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
    let body: RoleDraftAssistantRequest = read_json_body(request).await?;
    if let Some(team_id) = body.team_id {
        validate_team_in_project_in_tx(&mut tx, project_id, Some(team_id), true, "/team_id")
            .await?;
    }
    if let Some(brief) = body.brief.as_deref()
        && brief.chars().count() > 4000
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/brief",
            "too_long",
            "Must be at most 4000 characters.",
        )]));
    }
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("Custom Role")
        .to_owned();
    if name.chars().count() > 120 {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/name",
            "too_long",
            "Must be at most 120 characters.",
        )]));
    }
    let key = body
        .key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(|| snake_case(&name), str::to_owned);
    let agent_name = snake_case(&name).replace('_', "-");
    let brief_clean = body
        .brief
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            let redacted = atrium_core::redaction::RedactionConfig::default().redact_text(value);
            atrium_core::redaction::bound_text(&redacted, 4000)
        });
    let provider_config = state.config().ai_provider();
    if provider_config.is_enabled() {
        let project_context =
            sqlx::query("SELECT name, default_branch, review_policy FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(|error| internal_error("project context lookup failed", &error))?;
        let project_name: String = project_context
            .try_get("name")
            .map_err(|error| internal_error("project name lookup failed", &error))?;
        let default_branch: String = project_context
            .try_get("default_branch")
            .map_err(|error| internal_error("project branch lookup failed", &error))?;
        let review_policy: String = project_context
            .try_get("review_policy")
            .map_err(|error| internal_error("project review policy lookup failed", &error))?;
        let team_label = match body.team_id {
            Some(team_id) => format!("team {team_id}"),
            None => "shared library".to_owned(),
        };
        tx.commit().await.map_err(|error| database_error(&error))?;
        let provider = build_provider(provider_config)
            .map_err(provider_api_error)?
            .ok_or_else(|| {
                ApiError::new(
                    ErrorCode::DependencyUnavailable,
                    "AI provider is not configured.",
                )
            })?;
        let redactor = atrium_core::redaction::RedactionConfig::default();
        let scrub = |value: &str, limit: usize| -> String {
            atrium_core::redaction::bound_text(&redactor.redact_text(value), limit)
        };
        let system_prompt = "You draft exactly one Atrium role definition from the human brief. \
            Return only one JSON object with exactly the keys name, key, agent_name, prompt, \
            permissions and optionally model. name is 1-120 chars; key is lowercase snake_case \
            1-64 chars; agent_name matches ^[A-Za-z0-9][A-Za-z0-9._-]*$ and is 1-120 chars; \
            prompt is 1-16384 chars describing the role behaviour, verification and honest \
            reporting; permissions is an object with only optional edit, shell and subagent keys \
            whose values are allow, ask or deny; model is optional provider/model. Never include \
            secrets, markdown fences or prose. Do not create, edit, run or approve anything; the \
            draft is only a human-reviewed proposal.";
        let user_prompt = format!(
            "Project: {}\nDefault branch: {}\nReview policy: {}\nTeam scope: {}\nRole name hint: {}\nRole key hint: {}\nBrief: {}",
            scrub(&project_name, 200),
            scrub(&default_branch, 120),
            scrub(&review_policy, 120),
            scrub(&team_label, 200),
            scrub(&name, 120),
            scrub(&key, 64),
            brief_clean.as_deref().unwrap_or("(no brief provided)"),
        );
        let raw = provider
            .generate(system_prompt, &user_prompt)
            .await
            .map_err(provider_api_error)?;
        let view =
            parse_native_role_draft(&raw, &name, &key, body.team_id).map_err(provider_api_error)?;
        return json_ok(&view, None);
    }
    let prompt = match brief_clean {
        Some(brief) => format!(
            "You are {name}. Work only inside the assigned project, follow the task acceptance \
             criteria, verify your changes, and report evidence honestly. Brief: {brief}"
        ),
        None => format!(
            "You are {name}. Work only inside the assigned project, follow the task acceptance \
             criteria, verify your changes, and report evidence honestly."
        ),
    };
    let mut permissions = Metadata::new();
    permissions.insert("edit".to_owned(), json!("ask"));
    permissions.insert("shell".to_owned(), json!("ask"));
    permissions.insert("subagent".to_owned(), json!("deny"));
    let view = RoleDraftAssistantView {
        source: "deterministic_template".to_owned(),
        name,
        key,
        agent_name,
        model: None,
        prompt,
        permissions,
        team_id: body.team_id,
        requires_human_confirmation: true,
    };
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&view, None)
}

fn provider_api_error(error: ProviderError) -> ApiError {
    ApiError::new(ErrorCode::DependencyUnavailable, error.safe_message())
}

fn valid_role_key(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= 64
        && !trimmed.starts_with(|character: char| character.is_ascii_digit())
        && trimmed.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
}

fn valid_agent_name(value: &str) -> bool {
    let trimmed = value.trim();
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    trimmed.chars().count() <= 120
        && first.is_ascii_alphanumeric()
        && trimmed.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-')
        })
}

fn valid_model_ref(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 120 || trimmed.chars().any(char::is_control)
    {
        return false;
    }
    let base = trimmed.split_once('#').map_or(trimmed, |(base, _)| base);
    let Some((provider, model)) = base.split_once('/') else {
        return false;
    };
    !provider.is_empty()
        && !model.is_empty()
        && !provider.chars().any(char::is_whitespace)
        && !model.chars().any(char::is_whitespace)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeRoleDraft {
    name: String,
    key: String,
    agent_name: String,
    #[serde(default)]
    model: Option<String>,
    prompt: String,
    #[serde(default)]
    permissions: BTreeMap<String, String>,
}

fn strip_single_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let rest = rest.strip_prefix("json").unwrap_or(rest).trim_start();
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim();
        }
    }
    trimmed
}

fn parse_native_role_draft(
    raw: &str,
    fallback_name: &str,
    fallback_key: &str,
    team_id: Option<Uuid>,
) -> Result<RoleDraftAssistantView, ProviderError> {
    let draft: NativeRoleDraft = serde_json::from_str(strip_single_json_fence(raw))
        .map_err(|_| ProviderError::InvalidResponse)?;
    let name = draft.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err(ProviderError::InvalidResponse);
    }
    let key = if valid_role_key(&draft.key) {
        draft.key.trim().to_owned()
    } else if valid_role_key(fallback_key) {
        fallback_key.trim().to_owned()
    } else {
        let derived = snake_case(&name);
        if valid_role_key(&derived) {
            derived
        } else {
            snake_case(fallback_name)
        }
    };
    if !valid_role_key(&key) {
        return Err(ProviderError::InvalidResponse);
    }
    let agent_name = if valid_agent_name(&draft.agent_name) {
        draft.agent_name.trim().to_owned()
    } else {
        let derived = key.replace('_', "-");
        if valid_agent_name(&derived) {
            derived
        } else {
            return Err(ProviderError::InvalidResponse);
        }
    };
    let redactor = atrium_core::redaction::RedactionConfig::default();
    let prompt =
        atrium_core::redaction::bound_text(&redactor.redact_text(draft.prompt.trim()), 16_384);
    if prompt.trim().is_empty() {
        return Err(ProviderError::InvalidResponse);
    }
    let model = match draft
        .model
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(model) if valid_model_ref(model) => Some(model.to_owned()),
        Some(_) => return Err(ProviderError::InvalidResponse),
        None => None,
    };
    let mut permissions = Metadata::new();
    for (key, value) in &draft.permissions {
        if !matches!(key.as_str(), "edit" | "shell" | "subagent")
            || !matches!(value.as_str(), "allow" | "ask" | "deny")
        {
            return Err(ProviderError::InvalidResponse);
        }
        permissions.insert(key.clone(), json!(value));
    }
    permissions
        .entry("edit".to_owned())
        .or_insert_with(|| json!("ask"));
    permissions
        .entry("shell".to_owned())
        .or_insert_with(|| json!("ask"));
    permissions
        .entry("subagent".to_owned())
        .or_insert_with(|| json!("deny"));
    Ok(RoleDraftAssistantView {
        source: "native_provider".to_owned(),
        name,
        key,
        agent_name,
        model,
        prompt,
        permissions,
        team_id,
        requires_human_confirmation: true,
    })
}

/// Returns the teams router merged by `build_router`.
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/teams",
            get(list_teams).post(create_team),
        )
        .route(
            "/api/v1/projects/{project_id}/teams/{team_id}",
            get(get_team).patch(update_team).delete(delete_team),
        )
        .route(
            "/api/v1/projects/{project_id}/teams/{team_id}/archive",
            post(archive_team),
        )
        .route(
            "/api/v1/projects/{project_id}/teams/{team_id}/restore",
            post(restore_team),
        )
        .route(
            "/api/v1/projects/{project_id}/teams/{team_id}/make-default",
            post(make_default_team),
        )
        .route(
            "/api/v1/projects/{project_id}/roles/draft-assistant",
            post(draft_role_assistant),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}
