//! Principal-to-policy glue shared by projects/memberships/roles/agents handlers.

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use atrium_contracts::projects::ProjectStatus;
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::audit::{AuditActor, AuditRecord, AuditRepository};
use crate::auth::Principal;
use crate::auth::RequestContext;
use crate::authz::{AccessPolicy, Capability, ProjectAccess};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::projects::http::{archived_error, audit_error, forbidden_error, internal_error};
use crate::projects::store::{self, ProjectRow, StoreError};

/// Authenticated account actor with its global role.
pub struct Actor<'a> {
    pub principal: &'a Principal,
    pub account_id: Uuid,
    pub global_role: GlobalRole,
}

impl Actor<'_> {
    /// Builds the audit actor for this account, including PAT token id when present.
    pub fn audit_actor(&self) -> AuditActor {
        let mut actor = AuditActor::user(self.account_id);
        if let Some(token_id) = self.principal.token_id {
            actor = actor.with_token_id(token_id.as_uuid());
        }
        actor
    }
}

/// Requires an active account-backed principal (sessions today, PATs after P1-05).
///
/// Agent tokens have no account context and are rejected on user/product routes with
/// `403 insufficient_scope`; disabled accounts are rejected with a 401-class error.
pub fn require_actor(principal: &Principal) -> ApiResult<Actor<'_>> {
    let Some(account) = principal.account() else {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Account-backed authentication is required.",
        ));
    };
    if account.status != AccountStatus::Active {
        let code = match principal.kind {
            PrincipalKind::Session => ErrorCode::SessionExpired,
            PrincipalKind::Pat | PrincipalKind::AgentToken => ErrorCode::InvalidToken,
        };
        let message = match code {
            ErrorCode::SessionExpired => "Session expired or invalid.",
            _ => "Invalid or expired token.",
        };
        return Err(ApiError::new(code, message));
    }
    Ok(Actor {
        principal,
        account_id: account.id,
        global_role: account.global_role,
    })
}

/// Returns the stored `snake_case` key for a project membership role.
pub const fn project_role_str(role: atrium_contracts::projects::ProjectRole) -> &'static str {
    use atrium_contracts::projects::ProjectRole;
    match role {
        ProjectRole::Manager => "manager",
        ProjectRole::Member => "member",
        ProjectRole::Viewer => "viewer",
        ProjectRole::Tester => "tester",
    }
}

/// Maps an [`AccessPolicy`] decision to the contract HTTP error envelope.
pub fn apply_project_access(access: ProjectAccess) -> ApiResult<()> {
    match access {
        ProjectAccess::Allow => Ok(()),
        ProjectAccess::Hidden => Err(ApiError::not_found()),
        ProjectAccess::Forbidden => Err(forbidden_error()),
        ProjectAccess::Archived => Err(archived_error()),
    }
}

/// Authorizes a capability on an already-loaded visible/possibly-visible project.
pub fn authorize(
    actor: &Actor<'_>,
    project_role: Option<atrium_contracts::projects::ProjectRole>,
    status: ProjectStatus,
    capability: Capability,
) -> ApiResult<()> {
    apply_project_access(AccessPolicy::authorize(
        actor.global_role,
        project_role,
        status,
        capability,
    ))
}

fn role_from_store(error: StoreError) -> ApiError {
    match error {
        StoreError::Database(error) => crate::projects::http::database_error(&error),
        StoreError::CorruptRow => internal_error("stored project data is malformed", &error),
    }
}

/// Loads a project and membership for a read, enforcing visibility and capability.
pub async fn authorize_read(
    connection: &mut PgConnection,
    project_id: Uuid,
    actor: &Actor<'_>,
    capability: Capability,
) -> ApiResult<ProjectRow> {
    let Some((project, role)) =
        store::fetch_project_with_role(connection, project_id, actor.account_id)
            .await
            .map_err(role_from_store)?
    else {
        return Err(ApiError::not_found());
    };
    authorize(actor, role, project.status, capability)?;
    Ok(project)
}

/// Locks a project row and re-checks visibility/role/archive state inside a mutation transaction.
pub async fn lock_and_authorize(
    connection: &mut PgConnection,
    project_id: Uuid,
    actor: &Actor<'_>,
    capability: Capability,
) -> ApiResult<ProjectRow> {
    let Some(project) = store::lock_project(connection, project_id)
        .await
        .map_err(role_from_store)?
    else {
        return Err(ApiError::not_found());
    };
    let role = store::fetch_membership_role(connection, project_id, actor.account_id)
        .await
        .map_err(role_from_store)?;
    authorize(actor, role, project.status, capability)?;
    Ok(project)
}

/// Locks a non-deleted project row and checks visibility plus a manager-level capability without
/// applying the archived read-only conflict.
///
/// Used by lifecycle transitions that intentionally operate on archived projects (restore) or
/// remove the project altogether (soft delete); callers validate the allowed source status.
pub async fn lock_and_authorize_lifecycle(
    connection: &mut PgConnection,
    project_id: Uuid,
    actor: &Actor<'_>,
    capability: Capability,
) -> ApiResult<ProjectRow> {
    let Some(project) = store::lock_project(connection, project_id)
        .await
        .map_err(role_from_store)?
    else {
        return Err(ApiError::not_found());
    };
    let role = store::fetch_membership_role(connection, project_id, actor.account_id)
        .await
        .map_err(role_from_store)?;
    if !AccessPolicy::can_view_project(actor.global_role, role) {
        return Err(ApiError::not_found());
    }
    if !AccessPolicy::can(actor.global_role, role, capability) {
        return Err(forbidden_error());
    }
    Ok(project)
}

/// Attaches request correlation metadata to an audit record.
pub fn with_request_context(mut record: AuditRecord, context: &RequestContext) -> AuditRecord {
    record = record.with_request_id(context.request_id);
    if let Some(ip_address) = context.ip_address.as_deref() {
        record = record.with_ip_address(ip_address);
    }
    if let Some(user_agent) = context.user_agent.as_deref() {
        record = record.with_user_agent(user_agent);
    }
    record
}

/// Records an audit event inside the mutation transaction so state and audit commit atomically.
pub async fn record_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &RequestContext,
    record: AuditRecord,
) -> ApiResult<()> {
    let record = with_request_context(record, context);
    AuditRepository::record_in_tx(tx, &record)
        .await
        .map(|_| ())
        .map_err(|error| audit_error(&error))
}
