//! A request can wait for a task, proof, audit or budget after authenticating.
//! Keep just the digest of the credential that authorized the original write.
//! The policy check on entry is still required, including the route's scopes.

use super::{apply_policy, parse_project_role, parse_project_status, require_actor};
use crate::AppState;
use crate::api::http::{conflict_error, forbidden_error, lock_error};
use crate::auth::{Principal, SessionRepository, invalid_token_error, session_expired_error};
use crate::authz::{AccessPolicy, Capability};
use crate::error::{ApiError, ApiResult};
use crate::queue::TaskRecord;
use crate::tokens::constant_time_equals;
use atrium_contracts::auth::PrincipalKind;
use axum::http::HeaderMap;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) struct MutationCredential<'a> {
    principal: &'a Principal,
    digest: String,
}

/// Row locks protect the account, credential and grants for this transaction.
/// The clock must still be read after any subsequent cleanup writes.
pub(crate) struct LockedCredential {
    expires: Option<OffsetDateTime>,
    invalid: fn() -> ApiError,
}

impl LockedCredential {
    pub(crate) fn current(&self, state: &AppState) -> ApiResult<OffsetDateTime> {
        let now = state.auth().now();
        if self.expires.is_some_and(|end| end <= now) {
            return Err((self.invalid)());
        }
        Ok(now)
    }
}

/// Locked together with the role. A membership can start requiring approval
/// without its role changing, even between two children of the same split.
pub(crate) struct WriteAccess {
    pub(crate) checked_at: OffsetDateTime,
    pub(crate) credential: LockedCredential,
    project: Uuid,
    author: Uuid,
    approver: Option<Uuid>,
}

impl WriteAccess {
    pub(crate) fn submission(&self, task: &TaskRecord) -> ApiResult<()> {
        if task.project_id != self.project || task.created_by != Some(self.author) {
            return Err(ApiError::not_found());
        }
        if self.approver != task.pending_approver_id {
            return Err(conflict_error(
                "Task approval requirements changed. Review the submission and try again.",
            ));
        }
        Ok(())
    }

    pub(crate) fn edit(&self, task: &TaskRecord) -> ApiResult<()> {
        if task.project_id != self.project {
            return Err(ApiError::not_found());
        }
        if self.approver.is_some() && !task.is_pending_submission_by(self.author) {
            return Err(forbidden_error());
        }
        Ok(())
    }
}

impl<'a> MutationCredential<'a> {
    pub(crate) fn new(principal: &'a Principal, headers: &HeaderMap) -> ApiResult<Self> {
        if principal.kind == PrincipalKind::AgentToken {
            return Err(forbidden_error());
        }
        let digest = principal.credential_digest(headers)?;
        Ok(Self { principal, digest })
    }

    /// Called after the final write, under the project lock. Lock in reverse
    /// order only with NOWAIT. Do not refresh user activity from here.
    pub(crate) async fn check(
        &self,
        state: &AppState,
        conn: &mut PgConnection,
        project: Uuid,
        capability: Capability,
    ) -> ApiResult<OffsetDateTime> {
        Ok(self
            .access(state, conn, project, capability)
            .await?
            .checked_at)
    }

    pub(crate) async fn access(
        &self,
        state: &AppState,
        conn: &mut PgConnection,
        project: Uuid,
        capability: Capability,
    ) -> ApiResult<WriteAccess> {
        let actor = require_actor(self.principal)?;
        let locked = self.lock_identity(state, conn, Some(project)).await?;
        let status: String = sqlx::query_scalar(
            "SELECT status FROM projects WHERE id=$1 AND deleted_at IS NULL FOR SHARE NOWAIT",
        )
        .bind(project)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| lock_error(&e))?
        .ok_or_else(ApiError::not_found)?;
        let membership = lock_membership(conn, project, actor.account_id).await?;
        apply_policy(
            &actor,
            parse_project_role(membership.as_ref().map(|(role, _)| role.as_str()))?,
            parse_project_status(&status)?,
            capability,
        )?;
        Ok(WriteAccess {
            checked_at: locked.current(state)?,
            credential: locked,
            project,
            author: actor.account_id,
            approver: membership.and_then(|(_, approver)| approver),
        })
    }

    /// For an already-authorized global action (project creation or Ops).
    /// Check the exact original grants, including a global token's empty list.
    pub(crate) async fn check_global(
        &self,
        state: &AppState,
        conn: &mut PgConnection,
    ) -> ApiResult<OffsetDateTime> {
        self.lock_identity(state, conn, None).await?.current(state)
    }

    /// Archive and deletion have already changed visibility inside the
    /// transaction. The caller holds the project row and must keep the original
    /// grants until this check, even for a permanent deletion.
    pub(crate) async fn lifecycle(
        &self,
        state: &AppState,
        conn: &mut PgConnection,
        project: Uuid,
    ) -> ApiResult<LockedCredential> {
        let actor = require_actor(self.principal)?;
        let locked = self.lock_identity(state, conn, Some(project)).await?;
        let membership = lock_membership(conn, project, actor.account_id).await?;
        let role = parse_project_role(membership.as_ref().map(|(role, _)| role.as_str()))?;
        if !AccessPolicy::can_view_project(actor.global_role, role) {
            return Err(ApiError::not_found());
        }
        if !AccessPolicy::can(actor.global_role, role, Capability::ProjectArchive) {
            return Err(forbidden_error());
        }
        locked.current(state)?;
        Ok(locked)
    }

    async fn lock_identity(
        &self,
        state: &AppState,
        conn: &mut PgConnection,
        project: Option<Uuid>,
    ) -> ApiResult<LockedCredential> {
        let actor = require_actor(self.principal)?;
        let invalid = if self.principal.kind == PrincipalKind::Session {
            session_expired_error
        } else {
            invalid_token_error
        };
        let role: String = sqlx::query_scalar(
            "SELECT global_role FROM accounts WHERE id=$1 AND status='active' FOR SHARE NOWAIT",
        )
        .bind(actor.account_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| lock_error(&e))?
        .ok_or_else(invalid)?;
        if crate::projects::parse_global_role(&role) != Some(actor.global_role) {
            return Err(forbidden_error());
        }
        let deadline = if let Some(session) = self.principal.session.as_ref() {
            SessionRepository::finish_activity(conn, session.session_id)
                .await
                .map_err(|error| lock_error(&error))?;
            let (stored,csrf,expires): (String,String,OffsetDateTime) = sqlx::query_as(
                "SELECT token_hash,csrf_token_hash,LEAST(expires_at,last_seen_at+$3::interval)
                 FROM sessions WHERE id=$1 AND account_id=$2 AND revoked_at IS NULL FOR SHARE NOWAIT",
            )
            .bind(session.session_id)
            .bind(actor.account_id)
            .bind(state.auth().config().session_idle_timeout)
            .fetch_optional(&mut *conn).await.map_err(|e|lock_error(&e))?
            .ok_or_else(invalid)?;
            if !constant_time_equals(stored.as_bytes(), self.digest.as_bytes())
                || !constant_time_equals(csrf.as_bytes(), session.csrf_token_hash.as_bytes())
            {
                return Err(invalid());
            }
            Some(expires)
        } else {
            self.pat_deadline(conn, actor.account_id, project).await?
        };
        Ok(LockedCredential {
            expires: deadline,
            invalid,
        })
    }

    async fn pat_deadline(
        &self,
        conn: &mut PgConnection,
        account: Uuid,
        project: Option<Uuid>,
    ) -> ApiResult<Option<OffsetDateTime>> {
        let id = self
            .principal
            .token_id
            .ok_or_else(invalid_token_error)?
            .as_uuid();
        let (stored, scopes, read_only, expires): (
            String,
            Vec<String>,
            bool,
            Option<OffsetDateTime>,
        ) = sqlx::query_as(
            "SELECT token_hash, scopes, read_only, expires_at FROM personal_access_tokens
                 WHERE id=$1 AND account_id=$2 AND revoked_at IS NULL FOR UPDATE NOWAIT",
        )
        .bind(id)
        .bind(account)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| lock_error(&e))?
        .ok_or_else(invalid_token_error)?;
        if !constant_time_equals(stored.as_bytes(), self.digest.as_bytes()) {
            return Err(invalid_token_error());
        }
        if read_only
            || !scopes.iter().map(String::as_str).eq(self
                .principal
                .scopes
                .iter()
                .map(atrium_contracts::Scope::as_str))
        {
            return Err(forbidden_error());
        }
        // The parent token lock excludes new grants. Take a new snapshot
        // and protect existing grants against deletion until commit.
        let (projects,teams):(Vec<Uuid>,Vec<Uuid>)=sqlx::query_as(
            "SELECT ARRAY(SELECT project_id FROM personal_access_token_projects WHERE token_id=$1 ORDER BY project_id FOR SHARE NOWAIT),
                    ARRAY(SELECT team_id FROM personal_access_token_teams WHERE token_id=$1 ORDER BY team_id FOR SHARE NOWAIT)"
        ).bind(id).fetch_one(conn).await.map_err(|e|lock_error(&e))?;
        if project.is_some_and(|id| !projects.contains(&id))
            || !projects
                .iter()
                .copied()
                .eq(self.principal.project_ids.iter().map(|p| p.as_uuid()))
            || !teams
                .iter()
                .copied()
                .eq(self.principal.team_ids.iter().map(|t| t.as_uuid()))
        {
            return Err(ApiError::not_found());
        }
        Ok(expires)
    }
}

async fn lock_membership(
    conn: &mut PgConnection,
    project: Uuid,
    account: Uuid,
) -> ApiResult<Option<(String, Option<Uuid>)>> {
    sqlx::query_as(
        "SELECT role, task_approver_id FROM project_memberships WHERE project_id=$1 AND account_id=$2 FOR SHARE NOWAIT",
    ).bind(project).bind(account).fetch_optional(conn).await.map_err(|e|lock_error(&e))
}
