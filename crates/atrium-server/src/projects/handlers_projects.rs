//! Project CRUD, settings and archive handlers (`/api/v1/projects`).

use atrium_contracts::ProjectStatus;
use atrium_contracts::domain::MergePolicy;
use atrium_contracts::projects::{
    ArchiveProjectRequest, CreateProjectRequest, ProjectListQuery, ProjectPage,
    UpdateProjectRequest,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, post};
use serde_json::json;
use sqlx::types::Json;
use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::MutationCredential;
use crate::audit::{AuditAction, AuditRecord};
use crate::auth::Principal;
use crate::auth::RequestContext;
use crate::authz::{AccessPolicy, Capability, ProjectListScope};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::projects::access::{
    authorize_read, lock_and_authorize, lock_and_authorize_lifecycle, record_audit_in_tx,
    require_actor,
};
use crate::projects::http::{
    body_validation_failed, check_expected_revision, conflict_error, database_error, decode_cursor,
    effective_limit, encode_cursor, escape_like_pattern, json_ok, parse_if_match, parse_path_uuid,
    parse_query, query_validation_failed, read_json_body, read_json_body_or_default, validate_body,
    write_error,
};
use crate::projects::{ProjectChange, store};

const DEFAULT_BRANCH: &str = "dev";

fn status_str(status: ProjectStatus) -> &'static str {
    match status {
        ProjectStatus::Active => "active",
        ProjectStatus::Archived => "archived",
    }
}

fn derive_slug(name: &str, id: Uuid) -> String {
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
    if slug.len() > 80 {
        slug.truncate(80);
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    if slug.is_empty() {
        let short = id.simple().to_string();
        let short = short.chars().take(8).collect::<String>();
        slug = format!("project-{short}");
    }
    slug
}

fn ensure_non_blank(value: &str, path: &str) -> ApiResult<()> {
    if value.trim().is_empty() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            path,
            "required",
            "Must not be blank.",
        )]));
    }
    Ok(())
}

async fn validate_checkout_sync_settings(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    project_id: Uuid,
    repository_url: Option<&str>,
    settings: &serde_json::Map<String, serde_json::Value>,
) -> ApiResult<()> {
    let Some(config) = atrium_contracts::updates::parse_project_checkout_sync_config(settings)
        .map_err(body_validation_failed)?
    else {
        return Ok(());
    };
    if config.mode == atrium_contracts::updates::CheckoutSyncMode::ProtectedIntegration
        && let Some(gitea) = &config.gitea
    {
        let mapping_ok = repository_url
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some_and(|url| {
                atrium_contracts::updates::gitea_repository_matches_git_url(
                    url,
                    &gitea.base_url,
                    &gitea.repository,
                )
            });
        if !mapping_ok {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/settings/checkout_sync/gitea",
                "repository_mapping_required",
                "Project repository URL must map to the configured Gitea repository (same host and owner/repo).",
            )]));
        }
        let bindings = crate::updates::gitea_pr::load_active_secret_bindings_in_tx(tx, project_id)
            .await
            .map_err(|error| crate::api::http::lock_error(&error))?;
        if !crate::updates::gitea_pr::config_has_owner_authorized_binding(
            project_id, gitea, &bindings,
        ) {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/settings/checkout_sync/gitea",
                "secret_binding_required",
                "An active owner/admin must authorize the exact Gitea project destination before enabling protected integration sync.",
            )]));
        }
    }
    Ok(())
}

fn require_owner_for_checkout_sync(actor: &crate::projects::access::Actor<'_>) -> ApiResult<()> {
    if actor.principal.kind != atrium_contracts::auth::PrincipalKind::Session
        || !AccessPolicy::is_global_admin(actor.global_role)
    {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Only an active global owner/admin can configure protected integration sync.",
        ));
    }
    Ok(())
}

async fn create_project(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    if !AccessPolicy::allows_global(
        actor.global_role,
        crate::authz::GlobalCapability::CreateProject,
    ) {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "You do not have permission to create projects.",
        ));
    }
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: CreateProjectRequest = read_json_body(request).await?;
    validate_body(&body)?;
    ensure_non_blank(&body.name, "/name")?;

    let project_id = Uuid::now_v7();
    let slug = body
        .slug
        .unwrap_or_else(|| derive_slug(&body.name, project_id));
    let description = body.description.unwrap_or_default();
    let default_branch = body.default_branch.as_deref().unwrap_or(DEFAULT_BRANCH);
    let review_policy = body.review_policy.unwrap_or(MergePolicy::HumanApproval);
    let settings = body.settings.unwrap_or_default();
    if settings.contains_key(atrium_contracts::updates::PROJECT_CHECKOUT_SYNC_SETTINGS_KEY) {
        require_owner_for_checkout_sync(&actor)?;
    }
    let now = state.auth().now();

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    validate_checkout_sync_settings(
        &mut tx,
        project_id,
        body.repository_url.as_deref(),
        &settings,
    )
    .await?;

    let insert_project = concat!(
        "INSERT INTO projects (id, name, slug, description, status, archived_at, ",
        "default_branch, repository_url, verify_command, review_policy, settings, created_by, ",
        "created_at, updated_at) VALUES ($1, $2, $3, $4, 'active', NULL, $5, $6, $7, $8, $9, ",
        "$10, $11, $11) RETURNING ",
        "id, name, slug, description, status, archived_at, default_branch, repository_url, ",
        "verify_command, review_policy, settings, created_by, created_at, updated_at, revision"
    );
    let project_row = sqlx::query(insert_project)
        .bind(project_id)
        .bind(&body.name)
        .bind(&slug)
        .bind(&description)
        .bind(default_branch)
        .bind(body.repository_url)
        .bind(body.verify_command)
        .bind(review_policy.as_str())
        .bind(Json(serde_json::Value::Object(settings)))
        .bind(actor.account_id)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| write_error(&error, "Project slug already exists."))?;
    let project = store::project_from_row(&project_row)?;

    sqlx::query(
        "INSERT INTO project_memberships (project_id, account_id, role, created_by, created_at, updated_at) \
         VALUES ($1, $2, 'manager', $2, $3, $3)",
    )
    .bind(project_id)
    .bind(actor.account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    crate::projects::roster::ensure_default_project_roster(tx.as_mut(), project_id, now).await?;
    crate::knowledge::seed_default_guidelines_in_tx(&mut tx, project_id, now)
        .await
        .map_err(|error| match error {
            crate::knowledge::CuratorError::Database(error) => database_error(&error),
            _ => ApiError::internal_error(),
        })?;

    let roster_metadata = crate::projects::roster::default_roster_metadata();
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::ProjectCreated)
        .with_project_id(project_id)
        .with_target_ref("project", project_id)
        .with_metadata(json!({
            "slug": project.slug,
            "default_branch": project.default_branch,
            "review_policy": project.review_policy.as_str(),
            "seeded_roles": atrium_core::roles::CANONICAL_ROLE_KEYS,
            "default_roster": roster_metadata,
            "seeded_guidelines": atrium_core::knowledge::CURATOR_STABLE_KEYS,
        }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    ProjectChange::Created
        .record(&mut tx, actor.account_id, project_id, project.revision, now)
        .await?;
    credential.check_global(&state, tx.as_mut()).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;

    json_ok(&project.to_view()?, Some(project.revision))
}

async fn list_projects(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let query: ProjectListQuery = parse_query(&request)?;
    query.validate().map_err(query_validation_failed)?;
    let limit = effective_limit(query.limit)?;
    let q = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let status = query.status.unwrap_or(ProjectStatus::Active);
    let scope = format!(
        "projects:v1:status={}:q={}",
        status_str(status),
        q.unwrap_or("")
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor(cursor, &scope))
        .transpose()?;

    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let mut builder =
        QueryBuilder::<Postgres>::new(format!("SELECT {} FROM projects p", store::PROJECT_COLUMNS));
    if AccessPolicy::project_list_scope(actor.global_role) == ProjectListScope::MemberProjects {
        builder
            .push(" JOIN project_memberships m ON m.project_id = p.id AND m.account_id = ")
            .push_bind(actor.account_id);
    }
    builder
        .push(" WHERE p.status = ")
        .push_bind(status_str(status))
        .push(" AND p.deleted_at IS NULL");
    // Apply the grant before pagination. A page belonging entirely to
    // other projects must not hide a permitted one or yield a foreign cursor.
    if principal.kind == atrium_contracts::auth::PrincipalKind::Pat {
        let allowed: Vec<_> = principal
            .project_ids
            .iter()
            .map(|id| id.as_uuid())
            .collect();
        builder.push(" AND p.id=ANY(").push_bind(allowed).push(")");
    }
    if let Some(q) = q {
        let pattern = format!("%{}%", escape_like_pattern(q));
        builder
            .push(" AND (p.name ILIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR p.slug ILIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (p.created_at, p.id) < (")
            .push_bind(cursor.created_at)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    let fetch_limit = i64::from(limit) + 1;
    builder
        .push(" ORDER BY p.created_at DESC, p.id DESC LIMIT ")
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
        let project = store::project_from_row(row)?;
        last_position = Some(crate::projects::http::CursorPosition {
            created_at: project.created_at,
            id: project.id,
        });
        items.push(project.to_view()?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    let page = ProjectPage::new(items, next_cursor);
    json_ok(&page, None)
}

async fn get_project(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let project =
        authorize_read(&mut connection, project_id, &actor, Capability::ProjectRead).await?;
    let view = project.to_view()?;
    json_ok(&view, Some(view.revision))
}

// Claim holds a project key-share lock until its command is running. The update
// lock covers claims that committed while the caller was waiting for the project.
async fn require_idle_verification(
    connection: &mut sqlx::PgConnection,
    project_id: Uuid,
) -> ApiResult<()> {
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM worker_commands WHERE project_id=$1
         AND status IN ('claimed','running') AND payload ? 'verification_settings')",
    )
    .bind(project_id)
    .fetch_one(connection)
    .await
    .map_err(|error| database_error(&error))?
    {
        return Err(conflict_error(
            "Wait for the prepared commit verification or merge to finish before changing the target or check.",
        ));
    }
    Ok(())
}

// The caller holds the project row lock. Checkout claims take a matching
// key-share lock until the running job is committed.
async fn require_idle_checkout(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<()> {
    if sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM checkout_sync_jobs WHERE project_id=$1 AND status='running')",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    {
        return Err(conflict_error(
            "Wait for the current checkout sync to finish before changing the project or its publication policy.",
        ));
    }
    Ok(())
}

async fn authorize_checkout_change(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    actor: &crate::projects::access::Actor<'_>,
    project: &store::ProjectRow,
    body: &UpdateProjectRequest,
) -> ApiResult<()> {
    let key = atrium_contracts::updates::PROJECT_CHECKOUT_SYNC_SETTINGS_KEY;
    let settings = body.settings.as_ref().unwrap_or(&project.settings);
    let url = body
        .repository_url
        .as_ref()
        .unwrap_or(&project.repository_url);
    let branch = body
        .default_branch
        .as_ref()
        .unwrap_or(&project.default_branch);
    let sync_changed = project.settings.get(key) != settings.get(key);
    let destination_changed = url != &project.repository_url || branch != &project.default_branch;
    if sync_changed || (destination_changed && project.settings.contains_key(key)) {
        require_owner_for_checkout_sync(actor)?;
    }
    if sync_changed || destination_changed {
        require_idle_checkout(tx, project.id).await?;
    }
    if settings.contains_key(key) && (destination_changed || body.settings.is_some()) {
        validate_checkout_sync_settings(tx, project.id, url.as_deref(), settings).await?;
    }
    Ok(())
}

/// Preserve omitted fields and distinguish them from explicit nulls. Publish
/// only the names of supplied fields, including when a value was cleared.
fn apply_field<T>(
    fields: &mut Vec<&'static str>,
    name: &'static str,
    current: T,
    update: Option<T>,
) -> T {
    if let Some(value) = update {
        fields.push(name);
        value
    } else {
        current
    }
}

async fn update_project(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let project =
        lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectUpdate).await?;

    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let body: UpdateProjectRequest = read_json_body(request).await?;
    validate_body(&body)?;
    check_expected_revision(body.expected_revision, if_match, project.revision)?;
    if let Some(name) = body.name.as_deref() {
        ensure_non_blank(name, "/name")?;
    }
    authorize_checkout_change(&mut tx, &actor, &project, &body).await?;

    if body
        .default_branch
        .as_ref()
        .is_some_and(|value| *value != project.default_branch)
        || body
            .verify_command
            .as_ref()
            .is_some_and(|value| *value != project.verify_command)
    {
        require_idle_verification(tx.as_mut(), project_id).await?;
    }
    let mut fields = Vec::new();
    let name = apply_field(&mut fields, "name", project.name, body.name);
    let slug = apply_field(&mut fields, "slug", project.slug, body.slug);
    let description = apply_field(
        &mut fields,
        "description",
        project.description,
        body.description.map(Option::unwrap_or_default),
    );
    let branch = apply_field(
        &mut fields,
        "default_branch",
        project.default_branch,
        body.default_branch,
    );
    let url = apply_field(
        &mut fields,
        "repository_url",
        project.repository_url,
        body.repository_url,
    );
    let command = apply_field(
        &mut fields,
        "verify_command",
        project.verify_command,
        body.verify_command,
    );
    let policy = apply_field(
        &mut fields,
        "review_policy",
        project.review_policy,
        body.review_policy,
    );
    let settings = apply_field(&mut fields, "settings", project.settings, body.settings);
    let now = state.auth().now();
    let update_sql = concat!(
        "UPDATE projects SET name = $2, slug = $3, description = $4, default_branch = $5, ",
        "repository_url = $6, verify_command = $7, review_policy = $8, settings = $9, ",
        "updated_at = $10 WHERE id = $1 RETURNING ",
        "id, name, slug, description, status, archived_at, default_branch, repository_url, ",
        "verify_command, review_policy, settings, created_by, created_at, updated_at, revision"
    );
    let row = sqlx::query(update_sql)
        .bind(project_id)
        .bind(name)
        .bind(slug)
        .bind(description)
        .bind(branch)
        .bind(url)
        .bind(command)
        .bind(policy.as_str())
        .bind(Json(serde_json::Value::Object(settings)))
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| write_error(&error, "Project slug already exists."))?;
    let updated = store::project_from_row(&row)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::ProjectUpdated)
        .with_project_id(project_id)
        .with_target_ref("project", project_id)
        .with_metadata(json!({ "fields": fields, "revision":updated.revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    ProjectChange::Updated(&fields)
        .record(&mut tx, actor.account_id, project_id, updated.revision, now)
        .await?;
    credential
        .check(&state, tx.as_mut(), project_id, Capability::ProjectUpdate)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&updated.to_view()?, Some(updated.revision))
}

async fn archive_project(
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
    let project =
        lock_and_authorize(tx.as_mut(), project_id, &actor, Capability::ProjectArchive).await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let body: ArchiveProjectRequest = read_json_body_or_default(request).await?;
    check_expected_revision(body.expected_revision, if_match, project.revision)?;
    require_idle_checkout(&mut tx, project_id).await?;
    let now = state.auth().now();
    let row = sqlx::query(
        "UPDATE projects SET status = 'archived', archived_at = $2, updated_at = $2 \
         WHERE id = $1 RETURNING id, name, slug, description, status, archived_at, \
         default_branch, repository_url, verify_command, review_policy, settings, created_by, \
         created_at, updated_at, revision",
    )
    .bind(project_id)
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let project = store::project_from_row(&row)?;
    let audit = AuditRecord::new(actor.audit_actor(), AuditAction::ProjectArchived)
        .with_project_id(project_id)
        .with_target_ref("project", project_id)
        .with_metadata(json!({ "status": "archived", "revision":project.revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    ProjectChange::Archived
        .record(&mut tx, actor.account_id, project_id, project.revision, now)
        .await?;
    credential
        .lifecycle(&state, tx.as_mut(), project_id)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&project.to_view()?, Some(project.revision))
}

async fn restore_project(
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
    let project =
        lock_and_authorize_lifecycle(tx.as_mut(), project_id, &actor, Capability::ProjectArchive)
            .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let body: ArchiveProjectRequest = read_json_body_or_default(request).await?;
    check_expected_revision(body.expected_revision, if_match, project.revision)?;
    if project.status != ProjectStatus::Archived {
        return Err(conflict_error("Project is not archived."));
    }
    let now = state.auth().now();
    let row = sqlx::query(
        "UPDATE projects SET status = 'active', archived_at = NULL, updated_at = $2 \
         WHERE id = $1 AND deleted_at IS NULL RETURNING id, name, slug, description, status, \
         archived_at, default_branch, repository_url, verify_command, review_policy, settings, \
          created_by, created_at, updated_at, revision",
    )
    .bind(project_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let restored = store::project_from_row(&row)?;
    let audit = AuditRecord::custom(actor.audit_actor(), "project.restored")
        .with_project_id(project_id)
        .with_target_ref("project", project_id)
        .with_metadata(json!({ "status": "active", "revision":restored.revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    ProjectChange::Restored
        .record(
            &mut tx,
            actor.account_id,
            project_id,
            restored.revision,
            now,
        )
        .await?;
    credential
        .lifecycle(&state, tx.as_mut(), project_id)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&restored.to_view()?, Some(restored.revision))
}

async fn delete_project(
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
    let project =
        lock_and_authorize_lifecycle(tx.as_mut(), project_id, &actor, Capability::ProjectArchive)
            .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let body: ArchiveProjectRequest = read_json_body_or_default(request).await?;
    check_expected_revision(body.expected_revision, if_match, project.revision)?;
    let active_work: bool = sqlx::query_scalar(
        "SELECT EXISTS( \
             SELECT 1 FROM worker_commands \
             WHERE project_id = $1 AND status IN ('queued', 'claimed', 'running') \
         ) OR EXISTS( \
             SELECT 1 FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE t.project_id = $1 AND t.deleted_at IS NULL \
               AND r.status IN ('starting', 'running', 'waiting_for_approval') \
         ) OR EXISTS( \
             SELECT 1 FROM tasks \
             WHERE project_id = $1 AND deleted_at IS NULL AND status IN ('running', 'review') \
         ) OR EXISTS( \
             SELECT 1 FROM checkout_sync_jobs WHERE project_id=$1 \
               AND status IN ('queued', 'running', 'awaiting_merge') \
         )",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if active_work
        || super::pending_preview_job(tx.as_mut(), project_id)
            .await?
            .is_some()
    {
        return Err(conflict_error(
            "Project has active work and cannot be deleted.",
        ));
    }
    let now = state.auth().now();
    let revision: i64 = sqlx::query_scalar(
        "UPDATE projects SET deleted_at = $2, updated_at = $2 \
          WHERE id = $1 AND deleted_at IS NULL RETURNING revision",
    )
    .bind(project_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let revision = u64::try_from(revision).map_err(|_| ApiError::internal_error())?;
    let audit = AuditRecord::custom(actor.audit_actor(), "project.deleted")
        .with_project_id(project_id)
        .with_target_ref("project", project_id)
        .with_metadata(json!({ "deleted": true, "revision":revision }));
    record_audit_in_tx(&mut tx, &context, audit).await?;
    ProjectChange::Deleted
        .record(&mut tx, actor.account_id, project_id, revision, now)
        .await?;
    credential
        .lifecycle(&state, tx.as_mut(), project_id)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(
        &atrium_contracts::lifecycle::DeleteProjectResponse {
            deleted: true,
            project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
        },
        Some(revision),
    )
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/projects", get(list_projects).post(create_project))
        .route(
            "/api/v1/projects/{project_id}",
            get(get_project)
                .patch(update_project)
                .delete(delete_project),
        )
        .route(
            "/api/v1/projects/{project_id}/archive",
            post(archive_project),
        )
        .route(
            "/api/v1/projects/{project_id}/restore",
            post(restore_project),
        )
}
