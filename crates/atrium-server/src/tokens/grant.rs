//! A request can spend time waiting for a worker, project, or command. The
//! credential authenticated at the start must still authorize the operation.

use crate::auth::Clock;
use crate::queue::QueueError;
use crate::tokens::{agent_scope_selection_valid, constant_time_equals, scopes_satisfy};
use atrium_contracts::Scope;
use sqlx::PgConnection;
use std::sync::Arc;
use time::OffsetDateTime;
use uuid::Uuid;

/// Persist only the digest in a request. Rotation replaces the secret under
/// the same id, so a lookup by token id alone cannot authenticate a write.
struct TokenGrant {
    scopes: Vec<Scope>,
    expires_at: Option<OffsetDateTime>,
}

pub(crate) struct Credential {
    pub(crate) worker: Uuid,
    token: Uuid,
    digest: String,
    teams: Vec<Uuid>,
    clock: Arc<dyn Clock>,
}

#[derive(Clone, Copy)]
pub(crate) enum Check {
    Observe,
    Claim,
    Delivery,
}

/// Checkout publishes a project branch. The token and these project grants
/// stay locked until the claim or worker result commits. Time can still pass.
pub(crate) struct CheckoutGrant {
    pub(crate) projects: Vec<Uuid>,
    pub(crate) clock: Arc<dyn Clock>,
    expires_at: Option<OffsetDateTime>,
}

impl CheckoutGrant {
    pub(crate) fn deadline(&self, lease_end: OffsetDateTime) -> OffsetDateTime {
        self.expires_at.map_or(lease_end, |end| end.min(lease_end))
    }

    pub(crate) fn expired(&self) -> bool {
        self.expires_at.is_some_and(|end| end <= self.clock.now())
    }
}

impl Credential {
    pub(crate) fn new(
        worker: Uuid,
        token: Uuid,
        digest: String,
        mut teams: Vec<Uuid>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        teams.sort_unstable();
        Self {
            worker,
            token,
            digest,
            teams,
            clock,
        }
    }

    pub(crate) fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    pub(crate) fn project_wide(&self) -> bool {
        self.teams.is_empty()
    }

    pub(crate) async fn permits_assignment(
        &self,
        conn: &mut PgConnection,
        command: Uuid,
        check: Check,
    ) -> Result<bool, QueueError> {
        if self.project_wide() {
            return Ok(true);
        }
        Ok(command_in_teams(conn, command, &self.teams, matches!(check, Check::Delivery)).await?)
    }

    async fn grant(
        &self,
        conn: &mut PgConnection,
        check: Option<Check>,
    ) -> Result<Option<TokenGrant>, QueueError> {
        // Control requests already own the worker lock. A revoked worker
        // may still receive a drain instruction with a valid heartbeat token.
        let (worker, lock) = match check {
            None => ("", " FOR SHARE OF a"),
            Some(check) => (
                "JOIN workers w ON w.id=a.worker_id AND w.revoked_at IS NULL",
                match check {
                    Check::Observe => "",
                    Check::Claim => " FOR UPDATE OF a SKIP LOCKED",
                    Check::Delivery => " FOR UPDATE OF a NOWAIT",
                },
            ),
        };
        let sql = format!(
            "SELECT a.token_hash,a.scopes,a.expires_at FROM agent_tokens a {worker}
             WHERE a.id=$1 AND a.worker_id=$2 AND a.revoked_at IS NULL{lock}"
        );
        let row: Option<(String, Vec<String>, Option<OffsetDateTime>)> =
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .bind(self.token)
                .bind(self.worker)
                .fetch_optional(conn)
                .await?;
        let Some((stored, values, expires_at)) = row else {
            return Ok(None);
        };
        if !constant_time_equals(stored.as_bytes(), self.digest.as_bytes())
            || expires_at.is_some_and(|end| end <= self.now())
        {
            return Ok(None);
        }
        let Ok(scopes) = values
            .iter()
            .map(|value| Scope::parse(value))
            .collect::<Result<Vec<_>, _>>()
        else {
            return Ok(None);
        };
        Ok(agent_scope_selection_valid(&scopes).then_some(TokenGrant { scopes, expires_at }))
    }

    /// Registration and capacity reports are worker-wide. A worker with no
    /// remaining projects still needs to receive cancellation instructions.
    pub(crate) async fn control_scopes(
        &self,
        conn: &mut PgConnection,
    ) -> Result<Option<Vec<Scope>>, QueueError> {
        Ok(self.grant(conn, None).await?.map(|grant| grant.scopes))
    }

    /// Limit both recovery and dispatch to the intersection of the original
    /// and still-authorized projects. A busy grant can be skipped when looking
    /// for work, but delivery must distinguish contention from revocation.
    pub(crate) async fn lock_checkout(
        &self,
        conn: &mut PgConnection,
        worker: Uuid,
        projects: &[Uuid],
        check: Check,
    ) -> Result<Option<CheckoutGrant>, QueueError> {
        if self.worker != worker || !self.project_wide() || projects.is_empty() {
            return Ok(None);
        }
        let lock = match check {
            Check::Claim => "SKIP LOCKED",
            Check::Delivery => "NOWAIT",
            Check::Observe => return Ok(None),
        };
        let Some(grant) = self.grant(conn, Some(check)).await? else {
            return Ok(None);
        };
        if !scopes_satisfy(&grant.scopes, "worker:execute") {
            return Ok(None);
        }
        // The parent token is locked FOR UPDATE before this new statement:
        // no team restriction can appear between this read and commit.
        let sql = format!(
            "SELECT p.project_id FROM agent_token_projects p
             JOIN workers w ON w.id=$3 AND w.revoked_at IS NULL
             WHERE p.token_id=$1 AND p.project_id=ANY($2)
               AND NOT EXISTS (SELECT FROM agent_token_teams WHERE token_id=$1)
             ORDER BY p.project_id FOR SHARE OF p,w {lock}"
        );
        let projects = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(self.token)
            .bind(projects)
            .bind(worker)
            .fetch_all(conn)
            .await?;
        if projects.is_empty() || grant.expires_at.is_some_and(|end| end <= self.now()) {
            return Ok(None);
        }
        Ok(Some(CheckoutGrant {
            projects,
            clock: self.clock.clone(),
            expires_at: grant.expires_at,
        }))
    }

    /// Registration and revocation also need the worker row. Avoid waiting in
    /// reverse lock order. A busy grant defers a claim; a result must be
    /// retried, never mistaken for a permanent withdrawal of permissions.
    pub(crate) async fn scopes(
        &self,
        conn: &mut PgConnection,
        project: Uuid,
        check: Check,
    ) -> Result<Vec<Scope>, QueueError> {
        let Some(grant) = self.grant(conn, Some(check)).await? else {
            return Ok(vec![]);
        };
        let project_lock = match check {
            Check::Observe => "",
            Check::Claim => " FOR SHARE SKIP LOCKED",
            Check::Delivery => " FOR SHARE NOWAIT",
        };
        // A separate statement sees any team added before locking its parent
        // token. FOR UPDATE excludes new FK bindings through commit. Compare
        // the entire ordered list; a skipped row cannot broaden the grant.
        let sql = format!(
            "SELECT EXISTS(SELECT FROM agent_token_projects WHERE token_id=$1 AND project_id=$2{project_lock})
                AND NOT EXISTS(SELECT FROM agent_token_teams WHERE token_id=$1 AND team_id<>ALL($3))
                AND ARRAY(SELECT team_id FROM agent_token_teams WHERE token_id=$1
                          ORDER BY team_id{project_lock})=$3::uuid[]"
        );
        let allowed: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(self.token)
            .bind(project)
            .bind(&self.teams)
            .fetch_one(conn)
            .await?;
        Ok(
            if allowed && grant.expires_at.is_none_or(|end| end > self.now()) {
                grant.scopes
            } else {
                vec![]
            },
        )
    }
}

/// A team restriction applies to the current task and to *both* recorded
/// assignments, even when the task was moved after its worker claimed it.
pub(crate) async fn command_in_teams(
    conn: &mut PgConnection,
    command: Uuid,
    teams: &[Uuid],
    lock: bool,
) -> Result<bool, sqlx::Error> {
    let lock = if lock { " FOR SHARE OF t,r NOWAIT" } else { "" };
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM worker_commands c
           JOIN tasks t ON t.id=c.task_id AND t.project_id=c.project_id
           JOIN runs r ON r.id=c.run_id AND r.task_id=t.id
           WHERE c.id=$1 AND c.kind IN ('run_task','merge_run') AND t.deleted_at IS NULL
            AND t.team_id=ANY($2) AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $2{lock})"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(command)
        .bind(teams)
        .fetch_one(conn)
        .await
}

pub(crate) fn capture_execution(scopes: &[Scope]) -> bool {
    ["worker:claim", "worker:execute", "worker:result"]
        .into_iter()
        .all(|scope| scopes_satisfy(scopes, scope))
}
