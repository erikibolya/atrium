//! Shared token-management authorization helpers.
//!
//! PAT self-service and agent-token administration require an active account-backed principal
//! (session or PAT; agent tokens are never allowed). PAT callers need the `token:manage` scope
//! (or `ops:admin`) and read-only PATs cannot mutate. Project checks reuse the central
//! [`AccessPolicy`] visibility and capability matrix instead of duplicating role rules.

use atrium_contracts::auth::{AccountStatus, GlobalRole, PrincipalKind};
use atrium_contracts::projects::{ProjectRole, ProjectStatus};
use atrium_contracts::validation::ValidationIssue;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::AppState;
use crate::audit::{AuditAction, AuditActor, AuditOutcome, AuditRecord};
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, Capability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::tokens::http::{audit_with_context, insufficient_scope, internal_error};
use crate::tokens::scopes::principal_has_any_scope;

/// Active account actor performing token management.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TokenActor<'a> {
    pub principal: &'a Principal,
    pub account_id: Uuid,
    pub global_role: GlobalRole,
}

impl TokenActor<'_> {
    pub(crate) const fn is_global_admin(&self) -> bool {
        AccessPolicy::is_global_admin(self.global_role)
    }

    /// Builds the audit actor for this account, including the authenticating PAT id if present.
    pub(crate) fn audit_actor(&self) -> AuditActor {
        let mut actor = AuditActor::user(self.account_id);
        if let Some(token_id) = self.principal.token_id {
            actor = actor.with_token_id(token_id.as_uuid());
        }
        actor
    }
}

/// Project access result for token management operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectCheck {
    /// Project exists and is visible/authorized for the requested capability.
    Allowed,
    /// Project does not exist or the actor cannot see it (`404 not_found`).
    NotVisible,
    /// Project is visible but the actor lacks the required capability (`403 forbidden`).
    Forbidden,
}

/// Requires an active account-backed principal (session or PAT) for token routes.
pub(crate) fn require_account_actor(principal: &Principal) -> ApiResult<TokenActor<'_>> {
    if matches!(principal.kind, PrincipalKind::AgentToken) {
        return Err(insufficient_scope("Agent tokens cannot manage tokens."));
    }
    let Some(account) = principal.account() else {
        return Err(insufficient_scope(
            "Account-backed authentication is required.",
        ));
    };
    if account.status != AccountStatus::Active {
        return Err(match principal.kind {
            PrincipalKind::Session => {
                ApiError::new(ErrorCode::SessionExpired, "Session expired or invalid.")
            }
            _ => ApiError::new(ErrorCode::InvalidToken, "Invalid or expired token."),
        });
    }
    Ok(TokenActor {
        principal,
        account_id: account.id,
        global_role: account.global_role,
    })
}

/// Requires an active account actor allowed to manage tokens, enforcing PAT scope/read-only.
pub(crate) fn require_token_manager(
    principal: &Principal,
    mutation: bool,
) -> ApiResult<TokenActor<'_>> {
    let actor = require_account_actor(principal)?;
    if matches!(principal.kind, PrincipalKind::Pat) {
        if mutation && principal.read_only {
            return Err(insufficient_scope("Token is read-only."));
        }
        if !principal_has_any_scope(principal, &["token:manage", "ops:admin"]) {
            return Err(insufficient_scope("Token lacks the required scope."));
        }
    }
    Ok(actor)
}

/// Loads a project's status and the account's membership role.
///
/// # Errors
///
/// Returns a redacted internal error when PostgreSQL fails or stored enums are corrupt.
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
    .map_err(|error| crate::tokens::http::map_sqlx_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| internal_error("stored project data is malformed", &"status decode"))?;
    let status = match status_raw.as_str() {
        "active" => ProjectStatus::Active,
        "archived" => ProjectStatus::Archived,
        _ => {
            return Err(internal_error(
                "stored project data is malformed",
                &"status enum",
            ));
        }
    };
    let role_raw: Option<String> = row.try_get("role").map_err(|_| {
        internal_error(
            "stored project data is malformed",
            &"membership role decode",
        )
    })?;
    let role = match role_raw.as_deref() {
        None => None,
        Some("manager") => Some(ProjectRole::Manager),
        Some("member") => Some(ProjectRole::Member),
        Some("viewer") => Some(ProjectRole::Viewer),
        Some("tester") => Some(ProjectRole::Tester),
        Some(_) => {
            return Err(internal_error(
                "stored project data is malformed",
                &"role enum",
            ));
        }
    };
    Ok(Some((status, role)))
}

/// Checks visibility (and optionally a capability) for a project using [`AccessPolicy`].
///
/// Returns `NotVisible` without revealing whether the project exists.
pub(crate) async fn check_project(
    connection: &mut PgConnection,
    project_id: Uuid,
    actor: &TokenActor<'_>,
    capability: Option<Capability>,
) -> ApiResult<ProjectCheck> {
    let Some((_status, role)) =
        load_project_access(connection, project_id, actor.account_id).await?
    else {
        return Ok(ProjectCheck::NotVisible);
    };
    if !AccessPolicy::can_view_project(actor.global_role, role) {
        return Ok(ProjectCheck::NotVisible);
    }
    if let Some(capability) = capability
        && !AccessPolicy::can(actor.global_role, role, capability)
    {
        return Ok(ProjectCheck::Forbidden);
    }
    Ok(ProjectCheck::Allowed)
}

/// Checks that every project id is visible (for PAT self-service allowlists).
///
/// Returns `404 not_found` for the first unknown or invisible project without revealing which.
pub(crate) async fn ensure_projects_visible(
    connection: &mut PgConnection,
    actor: &TokenActor<'_>,
    project_ids: &[Uuid],
) -> ApiResult<()> {
    for project_id in project_ids {
        if check_project(connection, *project_id, actor, None).await? != ProjectCheck::Allowed {
            return Err(ApiError::not_found());
        }
    }
    Ok(())
}

/// Checks that the actor may administer agent tokens for all listed projects.
///
/// Global owner/admin accounts pass; other accounts must be `manager` on every project (checked
/// through [`AccessPolicy`]'s `AgentManage` capability). Invisible projects return
/// [`ProjectCheck::NotVisible`]; visible projects lacking capability return
/// [`ProjectCheck::Forbidden`].
pub(crate) async fn check_agent_token_projects(
    connection: &mut PgConnection,
    actor: &TokenActor<'_>,
    project_ids: &[Uuid],
) -> ApiResult<ProjectCheck> {
    let mut outcome = ProjectCheck::Allowed;
    for project_id in project_ids {
        let check = check_project(
            connection,
            *project_id,
            actor,
            Some(Capability::AgentManage),
        )
        .await?;
        match check {
            ProjectCheck::Allowed => {}
            ProjectCheck::NotVisible => return Ok(ProjectCheck::NotVisible),
            ProjectCheck::Forbidden => outcome = ProjectCheck::Forbidden,
        }
    }
    Ok(outcome)
}

/// Validates that every token team allowlist id belongs to one of the token's allowed projects.
pub(crate) async fn validate_token_team_allowlist(
    connection: &mut PgConnection,
    project_ids: &[Uuid],
    team_ids: &[Uuid],
) -> ApiResult<()> {
    for team_id in team_ids {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM teams WHERE id = $1 AND project_id = ANY($2))",
        )
        .bind(team_id)
        .bind(project_ids)
        .fetch_one(&mut *connection)
        .await
        .map_err(|error| crate::tokens::http::map_sqlx_error(&error))?;
        if !exists {
            return Err(crate::tokens::http::validation_failed(vec![
                ValidationIssue::body(
                    "/team_ids",
                    "invalid_reference",
                    "Every team id must belong to one of the allowed projects.",
                ),
            ]));
        }
    }
    Ok(())
}

/// Audits a denied token creation attempt without ever including token secrets.
pub(crate) async fn record_creation_denied(
    state: &AppState,
    actor: &TokenActor<'_>,
    context: &RequestContext,
    kind: &'static str,
    reason: &'static str,
    project_ids: &[Uuid],
) -> ApiResult<()> {
    let project_ids: Vec<String> = project_ids.iter().map(Uuid::to_string).collect();
    let record = AuditRecord::new(actor.audit_actor(), AuditAction::TokenCreated)
        .with_outcome(AuditOutcome::Denied)
        .with_target_ref("account", actor.account_id)
        .with_metadata(serde_json::json!({
            "kind": kind,
            "reason": reason,
            "project_ids": project_ids,
        }));
    let record = audit_with_context(record, context);
    state
        .auth()
        .audit()
        .record(&record)
        .await
        .map(|_| ())
        .map_err(|error| internal_error("token audit write failed", &error))
}

/// Audits a denied rotate/revoke attempt on an existing token.
pub(crate) async fn record_token_action_denied(
    state: &AppState,
    actor: &TokenActor<'_>,
    context: &RequestContext,
    action: AuditAction,
    kind: &'static str,
    token_id: Uuid,
    reason: &'static str,
) -> ApiResult<()> {
    let record = AuditRecord::new(actor.audit_actor(), action)
        .with_outcome(AuditOutcome::Denied)
        .with_target_ref("token", token_id)
        .with_metadata(serde_json::json!({
            "kind": kind,
            "token_id": token_id.to_string(),
            "reason": reason,
        }));
    let record = audit_with_context(record, context);
    state
        .auth()
        .audit()
        .record(&record)
        .await
        .map(|_| ())
        .map_err(|error| internal_error("token audit write failed", &error))
}
