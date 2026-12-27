//! Principal authorization glue shared by the P2-07 task/run/loop/review/artifact handlers.
//!
//! Role/visibility decisions delegate to [`AccessPolicy`]; PAT allowlists, scopes and read-only
//! enforcement mirror the P1-05 token policy for top-level resource routes that do not carry a
//! `/projects/{project_id}` prefix. Non-members and non-allowlisted PATs receive `404 not_found`
//! so project/membership existence is never revealed.

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use atrium_contracts::projects::{ProjectRole, ProjectStatus};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{archived_error, audit_error, forbidden_error, internal_error};
use crate::audit::{AuditActor, AuditRecord, AuditRepository};
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, Capability, ProjectAccess};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::{QueueActor, QueueError, QueueService, RunRecord, TaskRecord};
use crate::tokens::principal_has_any_scope;

mod credential;
pub(crate) use credential::{LockedCredential, MutationCredential};

/// Authenticated account-backed actor with its global role.
pub(crate) struct Actor<'a> {
    /// Authenticated principal.
    pub principal: &'a Principal,
    /// Owning account id.
    pub account_id: Uuid,
    /// Global account role.
    pub global_role: GlobalRole,
}

impl Actor<'_> {
    /// Optional SQL filter. Unrestricted credentials have no team predicate.
    pub(crate) fn allowed_team_ids(&self) -> Option<Vec<Uuid>> {
        self.principal.allowed_team_ids()
    }

    /// Returns true when the credential's optional team allowlist permits this team scope.
    pub(crate) fn allows_team(&self, team_id: Option<Uuid>) -> bool {
        self.principal.allows_team(team_id)
    }

    /// Builds the audit actor including the authenticating PAT id when present.
    pub(crate) fn audit_actor(&self) -> AuditActor {
        let mut actor = AuditActor::user(self.account_id);
        if let Some(token_id) = self.principal.token_id {
            actor = actor.with_token_id(token_id.as_uuid());
        }
        actor
    }

    /// Builds the queue actor for state-changing queue operations.
    pub(crate) const fn queue_actor(&self) -> QueueActor {
        QueueActor::User(self.account_id)
    }
}

/// Project-wide resources have no team that can satisfy a team allowlist.
pub(crate) fn require_project_actor(principal: &Principal) -> ApiResult<Actor<'_>> {
    let actor = require_actor(principal)?;
    if !actor.allows_team(None) {
        return Err(ApiError::not_found());
    }
    Ok(actor)
}

/// Requires an active account-backed principal (sessions and PATs; agent tokens rejected).
pub(crate) fn require_actor(principal: &Principal) -> ApiResult<Actor<'_>> {
    if matches!(principal.kind, PrincipalKind::AgentToken) {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Account-backed authentication is required.",
        ));
    }
    let Some(account) = principal.account() else {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Account-backed authentication is required.",
        ));
    };
    if account.status != AccountStatus::Active {
        let (code, message) = match principal.kind {
            PrincipalKind::Session => (ErrorCode::SessionExpired, "Session expired or invalid."),
            PrincipalKind::Pat | PrincipalKind::AgentToken => {
                (ErrorCode::InvalidToken, "Invalid or expired token.")
            }
        };
        return Err(ApiError::new(code, message));
    }
    Ok(Actor {
        principal,
        account_id: account.id,
        global_role: account.global_role,
    })
}

fn parse_project_status(value: &str) -> ApiResult<ProjectStatus> {
    match value {
        "active" => Ok(ProjectStatus::Active),
        "archived" => Ok(ProjectStatus::Archived),
        _ => Err(internal_error(
            "stored project status is malformed",
            &"status enum",
        )),
    }
}

fn parse_project_role(value: Option<&str>) -> ApiResult<Option<ProjectRole>> {
    match value {
        None => Ok(None),
        Some("manager") => Ok(Some(ProjectRole::Manager)),
        Some("member") => Ok(Some(ProjectRole::Member)),
        Some("viewer") => Ok(Some(ProjectRole::Viewer)),
        Some("tester") => Ok(Some(ProjectRole::Tester)),
        Some(_) => Err(internal_error(
            "stored project membership role is malformed",
            &"role enum",
        )),
    }
}

/// Loads a project's status and the account's membership role.
pub(crate) async fn load_project_access(
    connection: &mut PgConnection,
    project_id: Uuid,
    account_id: Uuid,
) -> ApiResult<Option<(ProjectStatus, Option<ProjectRole>)>> {
    let row = sqlx::query(
        "SELECT p.status, m.role FROM projects p \
         LEFT JOIN project_memberships m ON m.project_id = p.id AND m.account_id = $2 \
         WHERE p.id = $1 AND p.deleted_at IS NULL",
    )
    .bind(project_id)
    .bind(account_id)
    .fetch_optional(connection)
    .await
    .map_err(|error| crate::api::http::database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| internal_error("stored project status is malformed", &"status decode"))?;
    let status = parse_project_status(&status_raw)?;
    let role_raw: Option<String> = row
        .try_get("role")
        .map_err(|_| internal_error("stored project role is malformed", &"role decode"))?;
    Ok(Some((status, parse_project_role(role_raw.as_deref())?)))
}

/// Locks a project row and loads the account's membership role inside a transaction.
pub(crate) async fn lock_project_access(
    connection: &mut PgConnection,
    project_id: Uuid,
    account_id: Uuid,
) -> ApiResult<Option<(ProjectStatus, Option<ProjectRole>)>> {
    let row =
        sqlx::query("SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL FOR UPDATE")
            .bind(project_id)
            .fetch_optional(&mut *connection)
            .await
            .map_err(|error| crate::api::http::database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| internal_error("stored project status is malformed", &"status decode"))?;
    let status = parse_project_status(&status_raw)?;
    let membership_row = sqlx::query(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(account_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(|error| crate::api::http::database_error(&error))?;
    let role_raw: Option<String> = match membership_row {
        Some(row) => Some(
            row.try_get("role")
                .map_err(|_| internal_error("stored project role is malformed", &"role decode"))?,
        ),
        None => None,
    };
    Ok(Some((status, parse_project_role(role_raw.as_deref())?)))
}

/// Enforces PAT scope/read-only/project allowlist for a project-scoped action.
pub(crate) fn check_pat_project(
    principal: &Principal,
    project_id: Uuid,
    required_scopes: &[&str],
    mutating: bool,
) -> ApiResult<()> {
    if principal.kind != PrincipalKind::Pat {
        return Ok(());
    }
    if !principal
        .project_ids
        .iter()
        .any(|allowed| allowed.as_uuid() == project_id)
    {
        return Err(ApiError::not_found());
    }
    if mutating && principal.read_only {
        return Err(crate::api::http::insufficient_scope_error(
            "Token is read-only.",
        ));
    }
    if !principal_has_any_scope(principal, required_scopes) {
        return Err(crate::api::http::insufficient_scope_error(
            "Token lacks the required scope.",
        ));
    }
    Ok(())
}

/// Maps an [`AccessPolicy`] decision to the contract error envelope.
pub(crate) fn apply_policy_decision(access: ProjectAccess) -> ApiResult<()> {
    match access {
        ProjectAccess::Allow => Ok(()),
        ProjectAccess::Hidden => Err(ApiError::not_found()),
        ProjectAccess::Forbidden => Err(forbidden_error()),
        ProjectAccess::Archived => Err(archived_error()),
    }
}

/// Applies the central role/visibility/archive matrix.
pub(crate) fn apply_policy(
    actor: &Actor<'_>,
    role: Option<ProjectRole>,
    status: ProjectStatus,
    capability: Capability,
) -> ApiResult<()> {
    apply_policy_decision(AccessPolicy::authorize(
        actor.global_role,
        role,
        status,
        capability,
    ))
}

/// Authorizes a capability on a project (without a transaction).
pub(crate) async fn authorize_project(
    state: &AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    capability: Capability,
    required_scopes: &[&str],
) -> ApiResult<ProjectStatus> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| crate::api::http::database_error(&error))?;
    authorize_project_conn(
        &mut connection,
        actor,
        project_id,
        capability,
        required_scopes,
    )
    .await
}

/// Authorizes a capability on a project using an existing connection.
pub(crate) async fn authorize_project_conn(
    connection: &mut PgConnection,
    actor: &Actor<'_>,
    project_id: Uuid,
    capability: Capability,
    required_scopes: &[&str],
) -> ApiResult<ProjectStatus> {
    let Some((status, role)) =
        load_project_access(connection, project_id, actor.account_id).await?
    else {
        return Err(ApiError::not_found());
    };
    check_pat_project(
        actor.principal,
        project_id,
        required_scopes,
        capability.is_mutating(),
    )?;
    apply_policy(actor, role, status, capability)?;
    Ok(status)
}

/// Authorizes a capability on a project after locking its row inside a transaction.
pub(crate) async fn lock_and_authorize_project(
    connection: &mut PgConnection,
    actor: &Actor<'_>,
    project_id: Uuid,
    capability: Capability,
    required_scopes: &[&str],
) -> ApiResult<ProjectStatus> {
    let Some((status, role)) =
        lock_project_access(connection, project_id, actor.account_id).await?
    else {
        return Err(ApiError::not_found());
    };
    check_pat_project(
        actor.principal,
        project_id,
        required_scopes,
        capability.is_mutating(),
    )?;
    apply_policy(actor, role, status, capability)?;
    Ok(status)
}

/// Serialize with project edits before taking the task lock. Use a fresh
/// statement for the membership: the one that waited may have an old snapshot.
pub(crate) async fn lock_task_authorized(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &Actor<'_>,
    task_id: Uuid,
    capability: Capability,
    required_scopes: &[&str],
) -> ApiResult<TaskRecord> {
    let task =
        crate::queue::tx::lock_admission_task(tx, task_id, actor.allowed_team_ids().as_deref())
            .await
            .map_err(map_queue_error)?;
    authorize_project_conn(
        tx.as_mut(),
        actor,
        task.project_id,
        capability,
        required_scopes,
    )
    .await?;
    Ok(task)
}

/// Loads a task and authorizes a capability on its project.
pub(crate) async fn load_task_authorized(
    state: &AppState,
    actor: &Actor<'_>,
    task_id: Uuid,
    capability: Capability,
    required_scopes: &[&str],
) -> ApiResult<(TaskRecord, ProjectStatus)> {
    let service = QueueService::new(state.pool().clone());
    let task = service
        .get_task(task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    let status =
        authorize_project(state, actor, task.project_id, capability, required_scopes).await?;
    if !actor.allows_team(task.team_id) {
        return Err(ApiError::not_found());
    }
    Ok((task, status))
}

/// Loaded run plus owning task.
pub(crate) struct RunAccess {
    /// Persisted run.
    pub run: RunRecord,
    /// Owning task.
    pub task: TaskRecord,
}

/// Loads a run and its task, authorizing a capability on the owning project.
pub(crate) async fn load_run_authorized(
    state: &AppState,
    actor: &Actor<'_>,
    run_id: Uuid,
    capability: Capability,
    required_scopes: &[&str],
) -> ApiResult<RunAccess> {
    let service = QueueService::new(state.pool().clone());
    let run = service
        .get_run(run_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    let task = service
        .get_task(run.task_id)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(ApiError::not_found)?;
    authorize_project(state, actor, task.project_id, capability, required_scopes).await?;
    actor.require_run_teams(&task, &run)?;
    Ok(RunAccess { run, task })
}

/// Maps a [`QueueError`] to the shared [`ApiError`] envelope.
pub(crate) fn map_queue_error(error: QueueError) -> ApiError {
    error.into()
}

/// Attaches request correlation metadata to an audit record.
pub(crate) fn with_request_context(
    mut record: AuditRecord,
    context: &RequestContext,
) -> AuditRecord {
    record = record.with_request_id(context.request_id);
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    record
}

/// Records an audit event inside a transaction so state and audit commit atomically.
pub(crate) async fn record_audit_in_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    context: &RequestContext,
    record: AuditRecord,
) -> ApiResult<()> {
    let record = with_request_context(record, context);
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map(|_| ())
        .map_err(|error| audit_error(&error))
}
