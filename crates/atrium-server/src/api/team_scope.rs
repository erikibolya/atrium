//! Team restrictions shared by HTTP and MCP. Filter collections in SQL before
//! pagination. Restrict links on response copies only: the queue must always
//! evaluate the complete dependency graph.
use std::collections::HashSet;

use atrium_contracts::runs::RunView;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use super::{
    access::Actor,
    http::{database_error, lock_error},
};
use crate::error::{ApiError, ApiResult};
use crate::queue::{RunRecord, TaskRecord, rows::RUN_COLUMNS};

/// Board and metrics snapshots use the last visible event as their watermark.
pub(crate) async fn latest_project_seq_in_tx(
    conn: &mut PgConnection,
    project: Uuid,
    teams: Option<&[Uuid]>,
) -> ApiResult<u64> {
    let seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(e.seq),0) FROM events e WHERE e.project_id=$1
         AND ($2::uuid[] IS NULL OR EXISTS(
            SELECT 1 FROM tasks t LEFT JOIN runs r ON r.id=e.run_id AND r.task_id=t.id
            WHERE t.id=e.task_id AND t.project_id=$1 AND t.team_id=ANY($2) AND t.deleted_at IS NULL
            AND (e.run_id IS NULL OR (r.id IS NOT NULL
                AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $2))))",
    )
    .bind(project)
    .bind(teams)
    .fetch_one(conn)
    .await
    .map_err(|error| database_error(&error))?;
    u64::try_from(seq).map_err(|_| ApiError::internal_error())
}

impl Actor<'_> {
    pub(crate) fn require_team(&self, team: Option<Uuid>) -> ApiResult<()> {
        if self.allows_team(team) {
            Ok(())
        } else {
            Err(ApiError::not_found())
        }
    }

    pub(crate) fn require_run_teams(&self, task: &TaskRecord, run: &RunRecord) -> ApiResult<()> {
        if !run.in_team_scope(task, self.allowed_team_ids().as_deref()) {
            return Err(ApiError::not_found());
        }
        Ok(())
    }

    pub(crate) fn runs_query(&self, project: Uuid) -> QueryBuilder<Postgres> {
        let mut query = QueryBuilder::new(format!(
            "SELECT {RUN_COLUMNS} FROM runs WHERE task_id IN \
             (SELECT id FROM tasks WHERE deleted_at IS NULL AND project_id = "
        ));
        query.push_bind(project);
        if let Some(teams) = self.allowed_team_ids() {
            query
                .push(" AND team_id = ANY(")
                .push_bind(teams.clone())
                .push("))")
                .push(" AND array_remove(ARRAY[agent_team_id,reviewer_team_id], NULL) <@ ")
                .push_bind(teams);
        } else {
            query.push(")");
        }
        query
    }

    /// The retry carries a copy of the triggering run's hypothesis. Check
    /// the original run in one query per page before returning that copy.
    pub(crate) async fn scope_run_views(
        &self,
        conn: impl sqlx::PgExecutor<'_>,
        runs: &mut [RunView],
    ) -> ApiResult<()> {
        let Some(teams) = self.allowed_team_ids() else {
            return Ok(());
        };
        let triggers: Vec<_> = runs
            .iter()
            .filter_map(|run| {
                run.escalation
                    .as_ref()?
                    .trigger_run_id
                    .map(atrium_contracts::RunId::as_uuid)
            })
            .collect();
        let mut visible = HashSet::new();
        if !triggers.is_empty() {
            let rows = sqlx::query_as::<_, (Uuid, Uuid)>(
                "SELECT r.id,r.task_id FROM runs r JOIN tasks t ON t.id=r.task_id
                 WHERE r.id=ANY($1) AND t.team_id=ANY($2) AND t.deleted_at IS NULL
                   AND array_remove(ARRAY[r.agent_team_id,r.reviewer_team_id],NULL) <@ $2",
            )
            .bind(triggers)
            .bind(teams)
            .fetch_all(conn)
            .await
            .map_err(|e| database_error(&e))?;
            visible.extend(rows);
        }
        for run in runs {
            if run.escalation.as_ref().is_some_and(|e| {
                e.trigger_run_id
                    .is_none_or(|id| !visible.contains(&(id.as_uuid(), run.task_id.as_uuid())))
            }) {
                run.escalation = None;
            }
        }
        Ok(())
    }

    /// Resolve an explicit task selector before listing its children, runs or events.
    pub(crate) async fn task_project(&self, pool: &PgPool, task: Uuid) -> ApiResult<Uuid> {
        sqlx::query_scalar(
            "SELECT project_id FROM tasks WHERE id=$1 AND deleted_at IS NULL
             AND ($2::uuid[] IS NULL OR team_id=ANY($2))",
        )
        .bind(task)
        .bind(self.allowed_team_ids())
        .fetch_optional(pool)
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)
    }

    pub(crate) async fn require_task_links(
        &self,
        conn: &mut PgConnection,
        project: Uuid,
        parent: Option<Uuid>,
        dependencies: &[Uuid],
    ) -> ApiResult<()> {
        let Some(teams) = self.allowed_team_ids() else {
            return Ok(());
        };
        let ids: HashSet<_> = parent
            .into_iter()
            .chain(dependencies.iter().copied())
            .collect();
        if ids.is_empty() {
            return Ok(());
        }
        // A concurrent edit can hold a linked task while waiting for the
        // project lock we own. Never wait in the opposite order.
        let visible = visible_links(conn, project, &teams, &ids, true).await?;
        if visible != ids {
            return Err(ApiError::not_found());
        }
        Ok(())
    }

    pub(crate) async fn scope_task_views(
        &self,
        conn: &mut PgConnection,
        tasks: &mut [TaskRecord],
    ) -> ApiResult<()> {
        let Some(teams) = self.allowed_team_ids() else {
            return Ok(());
        };
        let Some(first) = tasks.first() else {
            return Ok(());
        };
        let project = first.project_id;
        let mut links = HashSet::new();
        for task in tasks.iter() {
            if task.project_id != project || !self.allows_team(task.team_id) {
                return Err(ApiError::not_found());
            }
            links.extend(task.parent_id);
            links.extend(task.depends_on_task_ids.iter().copied());
        }
        if links.is_empty() {
            return Ok(());
        }
        let visible = visible_links(conn, project, &teams, &links, false).await?;
        for task in tasks {
            task.parent_id = task.parent_id.filter(|id| visible.contains(id));
            task.depends_on_task_ids.retain(|id| visible.contains(id));
        }
        Ok(())
    }

    pub(crate) async fn scope_task_response(
        &self,
        pool: &PgPool,
        task: &mut TaskRecord,
    ) -> ApiResult<()> {
        if !self.principal.team_ids.is_empty() {
            let mut conn = pool
                .acquire()
                .await
                .map_err(|error| database_error(&error))?;
            self.scope_task_views(&mut conn, std::slice::from_mut(task))
                .await?;
        }
        Ok(())
    }

    /// Closing a child can also close its parent goals. Keep the chain stable
    /// through the transition, without waiting on a conflicting parent edit.
    async fn require_ancestors(&self, conn: &mut PgConnection, task: &TaskRecord) -> ApiResult<()> {
        let mut parent = task.parent_id;
        for _ in 0..128 {
            let Some(id) = parent else { return Ok(()) };
            let (team, next): (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
                "SELECT team_id,parent_id FROM tasks WHERE id=$1 AND project_id=$2
                 AND deleted_at IS NULL FOR SHARE NOWAIT",
            )
            .bind(id)
            .bind(task.project_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(|error| lock_error(&error))?
            .ok_or_else(ApiError::not_found)?;
            self.require_team(team)?;
            parent = next;
        }
        if parent.is_some() {
            return Err(ApiError::not_found());
        }
        Ok(())
    }

    /// Include runs waiting for approval, even with no live command. Lock all
    /// affected rows before testing their teams so a move cannot race cancel.
    pub(crate) async fn require_cancel_scope(
        &self,
        conn: &mut PgConnection,
        task: &TaskRecord,
    ) -> ApiResult<()> {
        let Some(teams) = self.allowed_team_ids() else {
            return Ok(());
        };
        self.require_team(task.team_id)?;
        self.require_ancestors(conn, task).await?;
        let hidden: bool = sqlx::query_scalar(
            "WITH affected AS MATERIALIZED (
               SELECT agent_team_id, reviewer_team_id FROM runs WHERE task_id=$1 AND
                 (status IN ('starting','running','waiting_for_approval') OR EXISTS(
                   SELECT 1 FROM worker_commands c WHERE c.run_id=runs.id AND c.status IN ('queued','claimed','running')))
               ORDER BY id FOR UPDATE
             )
             SELECT EXISTS(SELECT 1 FROM affected
               WHERE NOT (array_remove(ARRAY[agent_team_id,reviewer_team_id],NULL) <@ $2))
             OR EXISTS(SELECT 1 FROM worker_commands c WHERE c.task_id=$1
               AND c.status IN ('queued','claimed','running') AND c.kind NOT IN ('run_task','merge_run'))",
        ).bind(task.id).bind(teams).fetch_one(conn).await.map_err(|error|database_error(&error))?;
        if hidden {
            return Err(ApiError::not_found());
        }
        Ok(())
    }

    /// Deletion also removes inbound dependencies, reconciles ancestor goals and
    /// removes artifact metadata for historical runs. Require access to each.
    pub(crate) async fn require_delete_scope(
        &self,
        conn: &mut PgConnection,
        task: &TaskRecord,
    ) -> ApiResult<()> {
        let Some(teams) = self.allowed_team_ids() else {
            return Ok(());
        };
        self.require_team(task.team_id)?;
        self.require_ancestors(conn, task).await?;
        self.require_task_links(conn, task.project_id, None, &task.depends_on_task_ids)
            .await?;
        let hidden: bool = sqlx::query_scalar(
            "WITH linked AS MATERIALIZED (
                SELECT t.team_id FROM tasks t WHERE t.parent_id=$1 OR t.id IN
                    (SELECT task_id FROM task_dependencies WHERE depends_on_task_id=$1)
                ORDER BY t.id FOR SHARE NOWAIT
             ), history AS MATERIALIZED (
                SELECT agent_team_id,reviewer_team_id FROM runs WHERE task_id=$1 ORDER BY id FOR SHARE NOWAIT
             )
             SELECT EXISTS(SELECT 1 FROM linked WHERE team_id IS NULL OR team_id <> ALL($2))
                OR EXISTS(SELECT 1 FROM history WHERE NOT
                    (array_remove(ARRAY[agent_team_id,reviewer_team_id], NULL) <@ $2))",
        )
        .bind(task.id)
        .bind(teams)
        .fetch_one(conn)
        .await
        .map_err(|error| lock_error(&error))?;
        if hidden {
            return Err(ApiError::not_found());
        }
        Ok(())
    }
}

async fn visible_links(
    conn: &mut PgConnection,
    project: Uuid,
    teams: &[Uuid],
    ids: &HashSet<Uuid>,
    lock: bool,
) -> ApiResult<HashSet<Uuid>> {
    let mut query = QueryBuilder::new("SELECT id FROM tasks WHERE project_id=");
    query
        .push_bind(project)
        .push(" AND team_id=ANY(")
        .push_bind(teams)
        .push(") AND id=ANY(")
        .push_bind(ids.iter().copied().collect::<Vec<_>>())
        .push(") AND deleted_at IS NULL");
    if lock {
        query.push(" ORDER BY id FOR SHARE NOWAIT");
    }
    let rows = query
        .build_query_scalar::<Uuid>()
        .fetch_all(conn)
        .await
        .map_err(|error| lock_error(&error))?;
    Ok(rows.into_iter().collect())
}
