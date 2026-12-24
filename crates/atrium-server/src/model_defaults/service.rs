//! PostgreSQL persistence and transactional audit for instance-wide role model defaults.
//!
//! The instance settings singleton (`instance_settings`) owns the monotonic optimistic-concurrency
//! revision; `instance_role_model_defaults` stores one row per canonical role with separate
//! `model` and `variant` columns. Reads are pure (all four rows always exist after migration) and
//! read settings plus all role rows from one SQL snapshot statement. Writes serialize on a
//! transaction-scoped advisory lock, require a revision precondition (`expected_revision` and/or
//! `If-Match`), enforce it, upsert all four role defaults and record an
//! `instance.model_defaults.updated` audit row in the same transaction. Neither the table nor the
//! audit metadata ever stores credentials.

use atrium_contracts::model_defaults::{
    EffectiveModel, InstanceModelDefaultsView, MODEL_DEFAULT_ROLE_KEYS,
    MODEL_DEFAULTS_SCHEMA_VERSION, ModelSelectionSource, PatchInstanceModelDefaultsRequest,
    PatchRoleModelDefaults, RoleModelDefault, RoleModelDefaults,
    UpdateInstanceModelDefaultsRequest, parse_model_reference,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::access::Actor;
use crate::api::http::{
    audit_error, body_validation_failed, check_expected_revision, database_error, internal_error,
    timestamp_from_datetime,
};
use crate::audit::{AuditOutcome, AuditRecord, AuditRepository};
use crate::auth::RequestContext;
use crate::error::{ApiError, ApiResult, ErrorCode};

/// Stable UUID of the singleton row in `instance_settings`.
#[must_use]
pub(crate) fn instance_settings_id() -> Uuid {
    Uuid::from_u128(1)
}

/// Stored instance role model defaults read from PostgreSQL.
#[derive(Debug, Clone)]
pub(crate) struct StoredModelDefaults {
    /// Current defaults for all four canonical roles.
    pub roles: RoleModelDefaults,
    /// Current optimistic-concurrency revision.
    pub revision: u64,
    /// Last persisted update timestamp.
    pub updated_at: OffsetDateTime,
}

impl StoredModelDefaults {
    /// Converts stored state into the wire view.
    pub fn to_view(&self) -> ApiResult<InstanceModelDefaultsView> {
        let updated_at = timestamp_from_datetime(self.updated_at)?;
        Ok(InstanceModelDefaultsView::new(
            self.revision,
            updated_at,
            self.roles.clone(),
        ))
    }
}

/// Write shape accepted by [`save_model_defaults`].
pub(crate) enum ModelDefaultsWrite<'a> {
    /// Full replacement (`PUT`).
    Full(&'a UpdateInstanceModelDefaultsRequest),
    /// Partial update (`PATCH`).
    Patch(&'a PatchInstanceModelDefaultsRequest),
}

async fn load_roles(conn: &mut PgConnection) -> ApiResult<RoleModelDefaults> {
    let rows = sqlx::query(
        "SELECT role_key, model, variant FROM instance_role_model_defaults ORDER BY role_key",
    )
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut defaults = RoleModelDefaults::built_in_defaults();
    for row in rows {
        let role_key: String = row
            .try_get("role_key")
            .map_err(|error| internal_error("model defaults role_key decode failed", &error))?;
        let model: String = row
            .try_get("model")
            .map_err(|error| internal_error("model defaults model decode failed", &error))?;
        let variant: Option<String> = row
            .try_get("variant")
            .map_err(|error| internal_error("model defaults variant decode failed", &error))?;
        let Some(slot) = defaults.get_mut(&role_key) else {
            return Err(internal_error(
                "stored instance model defaults contain an unknown role",
                &role_key,
            ));
        };
        *slot = RoleModelDefault { model, variant };
    }
    Ok(defaults)
}

/// Loads the instance-wide role model defaults and their revision from one statement/snapshot so
/// the returned roles, revision and timestamp can never belong to different committed versions.
///
/// # Errors
///
/// Returns a redacted internal error when the database fails or stored data is malformed.
pub(crate) async fn load_model_defaults(pool: &PgPool) -> ApiResult<StoredModelDefaults> {
    let mut conn = pool
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let rows = sqlx::query(
        "SELECT s.revision AS revision, s.updated_at AS updated_at, \
                r.role_key AS role_key, r.model AS model, r.variant AS variant \
         FROM instance_settings s \
         LEFT JOIN instance_role_model_defaults r ON TRUE \
         WHERE s.id = $1 \
         ORDER BY r.role_key",
    )
    .bind(instance_settings_id())
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(first) = rows.first() else {
        return Ok(StoredModelDefaults {
            roles: RoleModelDefaults::built_in_defaults(),
            revision: 0,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        });
    };
    let revision_raw: i64 = first
        .try_get("revision")
        .map_err(|error| internal_error("instance settings revision decode failed", &error))?;
    let revision = u64::try_from(revision_raw)
        .map_err(|error| internal_error("instance settings revision out of range", &error))?;
    let updated_at: OffsetDateTime = first
        .try_get("updated_at")
        .map_err(|error| internal_error("instance settings updated_at decode failed", &error))?;
    let mut roles = RoleModelDefaults::built_in_defaults();
    for row in rows {
        let role_key: Option<String> = row
            .try_get("role_key")
            .map_err(|error| internal_error("model defaults role_key decode failed", &error))?;
        let Some(role_key) = role_key else {
            continue;
        };
        let model: String = row
            .try_get("model")
            .map_err(|error| internal_error("model defaults model decode failed", &error))?;
        let variant: Option<String> = row
            .try_get("variant")
            .map_err(|error| internal_error("model defaults variant decode failed", &error))?;
        let Some(slot) = roles.get_mut(&role_key) else {
            return Err(internal_error(
                "stored instance model defaults contain an unknown role",
                &role_key,
            ));
        };
        *slot = RoleModelDefault { model, variant };
    }
    Ok(StoredModelDefaults {
        roles,
        revision,
        updated_at,
    })
}

fn invalid_prescribed_model() -> ApiError {
    ApiError::new(
        ErrorCode::Conflict,
        "Prescribed model configuration is missing or invalid.",
    )
}

fn parse_configured_model(value: &str) -> ApiResult<RoleModelDefault> {
    parse_model_reference(value).map_err(|_| invalid_prescribed_model())
}

async fn role_layer_model(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: &str,
    team_scoped: bool,
) -> ApiResult<Option<Option<String>>> {
    let row = if team_scoped {
        let Some(team_id) = team_id else {
            return Ok(None);
        };
        sqlx::query(
            "SELECT model FROM roles WHERE project_id = $1 AND team_id = $2 AND key = $3 AND status = 'active' ORDER BY created_at ASC, id ASC LIMIT 1",
        )
        .bind(project_id)
        .bind(team_id)
        .bind(role_key)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?
    } else {
        sqlx::query(
            "SELECT model FROM roles WHERE project_id = $1 AND team_id IS NULL AND key = $2 AND status = 'active' ORDER BY created_at ASC, id ASC LIMIT 1",
        )
        .bind(project_id)
        .bind(role_key)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?
    };
    match row {
        Some(row) => {
            let model: Option<String> = row
                .try_get("model")
                .map_err(|error| internal_error("role model decode failed", &error))?;
            Ok(Some(model))
        }
        None => Ok(None),
    }
}

async fn global_layer_model(
    conn: &mut PgConnection,
    role_key: &str,
) -> ApiResult<Option<RoleModelDefault>> {
    let row =
        sqlx::query("SELECT model, variant FROM instance_role_model_defaults WHERE role_key = $1")
            .bind(role_key)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let model: String = row
        .try_get("model")
        .map_err(|error| internal_error("default model decode failed", &error))?;
    let variant: Option<String> = row
        .try_get("variant")
        .map_err(|error| internal_error("default variant decode failed", &error))?;
    let parsed = parse_configured_model(&model)?;
    if let Some(variant) = variant.as_deref() {
        let mut issues = Vec::new();
        atrium_contracts::model_defaults::validate_variant_value("/variant", variant, &mut issues);
        if !issues.is_empty() {
            return Err(invalid_prescribed_model());
        }
    }
    Ok(Some(RoleModelDefault {
        model: parsed.model,
        variant: parsed.variant.or(variant),
    }))
}

/// Resolves the effective model selection for a role/agent across all AT-S10 layers:
/// `agent -> team role -> project role -> global role default`.
///
/// An explicit agent override wins verbatim; otherwise a team-scoped role model (matching the
/// supplied team) wins, then the project-wide role model, then the instance-wide default for the
/// role key. Only when no layer is configured (normally custom roles) does the result carry
/// `worker_default` with no model reference, allowing the worker runtime default. A configured
/// but blank/malformed stored reference or a missing canonical global default returns a conflict
/// error instead of silently falling back to another model.
///
/// # Errors
///
/// Returns a redacted database/internal error when a lookup fails, or a `409 conflict` error when
/// a prescribed model setting is missing or malformed.
pub(crate) async fn resolve_model_selection_in(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: Option<&str>,
    explicit_agent_model: Option<&str>,
) -> ApiResult<EffectiveModel> {
    if let Some(value) = explicit_agent_model {
        let parsed = parse_configured_model(value)?;
        return Ok(EffectiveModel::resolved(
            parsed.model,
            parsed.variant,
            ModelSelectionSource::Agent,
        ));
    }
    let Some(role_key) = role_key else {
        return Ok(EffectiveModel::worker_default());
    };
    if let Some(Some(value)) = role_layer_model(conn, project_id, team_id, role_key, true).await? {
        let parsed = parse_configured_model(&value)?;
        return Ok(EffectiveModel::resolved(
            parsed.model,
            parsed.variant,
            ModelSelectionSource::TeamRole,
        ));
    }
    if let Some(Some(value)) = role_layer_model(conn, project_id, None, role_key, false).await? {
        let parsed = parse_configured_model(&value)?;
        return Ok(EffectiveModel::resolved(
            parsed.model,
            parsed.variant,
            ModelSelectionSource::ProjectRole,
        ));
    }
    if let Some(default) = global_layer_model(conn, role_key).await? {
        return Ok(EffectiveModel::resolved(
            default.model,
            default.variant,
            ModelSelectionSource::GlobalDefault,
        ));
    }
    if MODEL_DEFAULT_ROLE_KEYS.contains(&role_key) {
        return Err(invalid_prescribed_model());
    }
    Ok(EffectiveModel::worker_default())
}

/// Resolves the effective model selection for a project role on an existing connection.
///
/// `team_id` is the role's team scope when the role row is team-scoped; shared project roles pass
/// `None`.
///
/// # Errors
///
/// Returns a redacted database/internal error or a prescribed-model conflict error.
pub(crate) async fn resolve_role_model_in(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: Option<&str>,
) -> ApiResult<EffectiveModel> {
    resolve_model_selection_in(conn, project_id, team_id, role_key, None).await
}

/// Resolves the effective model selection for a concrete agent: an explicit agent override wins,
/// then the team role, project role and global default.
///
/// # Errors
///
/// Returns a redacted database/internal error or a prescribed-model conflict error.
pub(crate) async fn resolve_agent_model_in(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: Option<&str>,
    explicit_agent_model: Option<&str>,
) -> ApiResult<EffectiveModel> {
    resolve_model_selection_in(conn, project_id, team_id, role_key, explicit_agent_model).await
}

/// Resolves the effective model selection for an already-selected phase agent using a pooled
/// connection. Callers pass the exact agent model and effective team selected for the phase so
/// model resolution can never pick a different competing agent or team role.
///
/// # Errors
///
/// Returns a redacted database/internal error or a prescribed-model conflict error.
pub(crate) async fn resolve_phase_model_for_project(
    pool: &PgPool,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: Option<&str>,
    explicit_agent_model: Option<&str>,
) -> ApiResult<EffectiveModel> {
    let mut conn = pool
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    resolve_model_selection_in(
        &mut conn,
        project_id,
        team_id,
        role_key,
        explicit_agent_model,
    )
    .await
}

/// Deterministic agent and team scope selected for a task-role model resolution.
#[derive(Debug, Clone)]
pub(crate) struct TaskModelScope {
    /// Active agent resolved for the role/team, when one exists.
    pub agent_id: Option<Uuid>,
    /// Effective team used for the role layers (task team when explicit, otherwise the resolved
    /// agent's team).
    pub team_id: Option<Uuid>,
    /// Explicit per-agent model override, when present.
    pub agent_model: Option<String>,
}

/// Pin the allocated desk for implementation and exclude it from independent review.
/// A temporary or legacy assignment inherits its role without borrowing a permanent desk.
/// Preserve attribution on invalid configuration so the queue can record a targeted pause.
pub(crate) async fn resolve_claim_phase_in(
    conn: &mut PgConnection,
    project_id: Uuid,
    team_id: Option<Uuid>,
    role_key: &str,
    assigned: Option<Uuid>,
    reviewer: bool,
) -> ApiResult<(TaskModelScope, Option<EffectiveModel>)> {
    let mut scope = TaskModelScope {
        agent_id: None,
        team_id,
        agent_model: None,
    };
    if reviewer || assigned.is_some() {
        let row = sqlx::query(
            "SELECT a.id AS agent_id, a.model, a.team_id FROM agent_instances a \
             LEFT JOIN roles r ON r.id = a.role_id AND r.project_id = a.project_id \
             WHERE a.project_id = $1 AND a.status = 'active' AND COALESCE(a.role_key, r.key) = $2 \
               AND ($3::uuid IS NULL OR a.team_id IS NULL OR a.team_id = $3) \
               AND (CASE WHEN $5 THEN a.id IS DISTINCT FROM $4::uuid ELSE a.id = $4 END) \
             ORDER BY (a.team_id IS NOT DISTINCT FROM $3) DESC, \
                      (a.model IS NOT NULL AND btrim(a.model) <> '') DESC, a.system_managed DESC, \
                      a.desk_index ASC NULLS LAST, a.created_at ASC, a.id ASC LIMIT 1 FOR SHARE OF a",
        )
        .bind(project_id).bind(role_key).bind(team_id).bind(assigned).bind(reviewer)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|error| database_error(&error))?;
        if !reviewer && row.is_none() {
            return Err(ApiError::internal_error());
        }
        if let Some(row) = row {
            scope.agent_id = Some(
                row.try_get("agent_id")
                    .map_err(|error| database_error(&error))?,
            );
            scope.agent_model = row
                .try_get("model")
                .map_err(|error| database_error(&error))?;
            scope.team_id = team_id.or(row
                .try_get("team_id")
                .map_err(|error| database_error(&error))?);
        }
    }
    let selection = match resolve_model_selection_in(
        conn,
        project_id,
        scope.team_id,
        Some(role_key),
        scope.agent_model.as_deref(),
    )
    .await
    {
        Ok(model) => Some(model),
        Err(error) if error.code() == ErrorCode::Conflict => None,
        Err(error) => return Err(error),
    };
    Ok((scope, selection))
}

fn require_revision_precondition(
    expected_revision: Option<u64>,
    if_match: Option<u64>,
) -> ApiResult<()> {
    if expected_revision.is_none() && if_match.is_none() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/expected_revision",
            "required",
            "Provide expected_revision or an If-Match header.",
        )]));
    }
    Ok(())
}

fn apply_patch(current: &RoleModelDefaults, patch: &PatchRoleModelDefaults) -> RoleModelDefaults {
    let mut merged = current.clone();
    for (role_key, entry) in patch.entries() {
        let Some(entry) = entry else {
            continue;
        };
        let Some(target) = merged.get_mut(role_key) else {
            continue;
        };
        if let Some(model) = entry.model.as_ref() {
            target.model.clone_from(model);
        }
        if let Some(variant) = entry.variant.as_ref() {
            target.variant.clone_from(variant);
        }
    }
    merged
}

fn roles_changed(before: &RoleModelDefaults, after: &RoleModelDefaults) -> Vec<&'static str> {
    before
        .entries()
        .iter()
        .filter_map(|(role_key, previous)| {
            let next = after.get(role_key)?;
            (*previous != next).then_some(*role_key)
        })
        .collect()
}

fn role_summaries(roles: &RoleModelDefaults) -> Value {
    let mut map = Map::new();
    for (role_key, value) in roles.entries() {
        map.insert(
            role_key.to_owned(),
            json!({
                "model": value.model,
                "variant": value.variant,
            }),
        );
    }
    Value::Object(map)
}

/// Persists validated role model defaults with optimistic concurrency and records an audit row in
/// the same transaction.
///
/// # Errors
///
/// Returns `409 revision_conflict` with `details.revision` on a stale revision, a validation error
/// when a merged patch is invalid, or a redacted internal/database error.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) async fn save_model_defaults(
    pool: &PgPool,
    actor: &Actor<'_>,
    context: &RequestContext,
    write: ModelDefaultsWrite<'_>,
    if_match: Option<u64>,
    now: OffsetDateTime,
) -> ApiResult<StoredModelDefaults> {
    match write {
        ModelDefaultsWrite::Full(request) => {
            require_revision_precondition(request.expected_revision, if_match)?;
        }
        ModelDefaultsWrite::Patch(request) => {
            require_revision_precondition(request.expected_revision, if_match)?;
        }
    }
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    // Serialize concurrent writers even before the singleton row exists.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind("atrium.instance_settings.model_defaults")
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    sqlx::query(
        "INSERT INTO instance_settings (id, revision, updated_at) VALUES ($1, 1, $2) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(instance_settings_id())
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let row =
        sqlx::query("SELECT revision, updated_at FROM instance_settings WHERE id = $1 FOR UPDATE")
            .bind(instance_settings_id())
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
    let revision_raw: i64 = row
        .try_get("revision")
        .map_err(|error| internal_error("instance settings revision decode failed", &error))?;
    let current_revision = u64::try_from(revision_raw)
        .map_err(|error| internal_error("instance settings revision out of range", &error))?;

    let current_roles = load_roles(tx.as_mut()).await?;
    let roles = match write {
        ModelDefaultsWrite::Full(request) => {
            check_expected_revision(request.expected_revision, if_match, current_revision)?;
            request.roles.validate().map_err(body_validation_failed)?;
            request.roles.clone()
        }
        ModelDefaultsWrite::Patch(request) => {
            check_expected_revision(request.expected_revision, if_match, current_revision)?;
            let patch_roles = request.roles.as_ref().ok_or_else(|| {
                body_validation_failed(vec![atrium_contracts::validation::ValidationIssue::body(
                    "/roles",
                    "required",
                    "Provide at least one role update.",
                )])
            })?;
            let merged = apply_patch(&current_roles, patch_roles);
            merged.validate().map_err(body_validation_failed)?;
            merged
        }
    };

    for (role_key, value) in roles.entries() {
        sqlx::query(
            "INSERT INTO instance_role_model_defaults (role_key, model, variant, updated_at) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (role_key) DO UPDATE SET \
                model = EXCLUDED.model, \
                variant = EXCLUDED.variant, \
                updated_at = EXCLUDED.updated_at",
        )
        .bind(role_key)
        .bind(&value.model)
        .bind(value.variant.as_deref())
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }

    let updated_row = sqlx::query(
        "UPDATE instance_settings SET revision = revision + 1, updated_at = $2 \
         WHERE id = $1 RETURNING revision, updated_at",
    )
    .bind(instance_settings_id())
    .bind(now)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let updated_revision_raw: i64 = updated_row
        .try_get("revision")
        .map_err(|error| internal_error("instance settings revision decode failed", &error))?;
    let revision = u64::try_from(updated_revision_raw)
        .map_err(|error| internal_error("instance settings revision out of range", &error))?;
    let updated_at: OffsetDateTime = updated_row
        .try_get("updated_at")
        .map_err(|error| internal_error("instance settings updated_at decode failed", &error))?;

    let changed_roles = roles_changed(&current_roles, &roles);
    let summary = json!({
        "schema_version": MODEL_DEFAULTS_SCHEMA_VERSION,
        "revision": revision,
        "changed_roles": changed_roles,
        "roles": role_summaries(&roles),
    });
    let mut record = AuditRecord::custom(actor.audit_actor(), "instance.model_defaults.updated")
        .with_outcome(AuditOutcome::Success)
        .with_target_ref("instance_settings", instance_settings_id())
        .with_metadata(summary)
        .with_request_id(context.request_id);
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    AuditRepository::record_in_tx(&mut tx, &record)
        .await
        .map_err(|error| audit_error(&error))?;

    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(StoredModelDefaults {
        roles,
        revision,
        updated_at,
    })
}
