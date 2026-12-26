//! A request can wait for a task, proof, audit or budget after authenticating.
//! Keep just the digest of the credential that authorized the original write.
//! The policy check on entry is still required, including the route's scopes.

use super::{apply_policy, parse_project_role, parse_project_status, require_actor};
use crate::AppState;
use crate::api::http::{forbidden_error, lock_error};
use crate::auth::{
    Principal, SESSION_COOKIE_NAME, bearer_digest, cookie_value, hash_secret, invalid_token_error,
    session_expired_error,
};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};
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

impl<'a> MutationCredential<'a> {
    pub(crate) fn new(principal: &'a Principal, headers: &HeaderMap) -> ApiResult<Self> {
        let digest = match principal.kind {
            PrincipalKind::Session => hash_secret(
                &cookie_value(headers, SESSION_COOKIE_NAME).ok_or_else(session_expired_error)?,
            ),
            PrincipalKind::Pat => bearer_digest(headers)?,
            PrincipalKind::AgentToken => return Err(forbidden_error()),
        };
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
        let status: String = sqlx::query_scalar(
            "SELECT status FROM projects WHERE id=$1 AND deleted_at IS NULL FOR SHARE NOWAIT",
        )
        .bind(project)
        .fetch_optional(&mut *conn)
        .await
        .map_err(|e| lock_error(&e))?
        .ok_or_else(ApiError::not_found)?;
        let membership: Option<String> = sqlx::query_scalar(
            "SELECT role FROM project_memberships WHERE project_id=$1 AND account_id=$2 FOR SHARE NOWAIT",
        ).bind(project).bind(actor.account_id).fetch_optional(conn).await.map_err(|e|lock_error(&e))?;
        apply_policy(
            &actor,
            parse_project_role(membership.as_deref())?,
            parse_project_status(&status)?,
            capability,
        )?;
        let now = state.auth().now();
        if deadline.is_some_and(|end| end <= now) {
            return Err(invalid());
        }
        Ok(now)
    }

    async fn pat_deadline(
        &self,
        conn: &mut PgConnection,
        account: Uuid,
        project: Uuid,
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
        if !projects.contains(&project)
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
