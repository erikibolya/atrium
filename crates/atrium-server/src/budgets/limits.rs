//! Budget limit persistence and replacement service (project, UTC daily and per-task limits).

use std::collections::{BTreeMap, BTreeSet};

use atrium_contracts::budgets::{
    BudgetLimitView, BudgetLimitsView, EVENT_BUDGET_UPDATED, TaskBudgetLimitView,
};
use atrium_contracts::ids::{ProjectId, TaskId};
use atrium_core::budget::{BudgetLimit, BudgetLimits};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::budgets::error::{
    BudgetActor, BudgetError, append_budget_event_in_tx, record_budget_audit_in_tx,
    timestamp_from_datetime,
};

/// Audit action recorded when budget limits change.
pub const AUDIT_BUDGET_LIMITS_UPDATED: &str = "budget.limits_updated";

/// One persisted per-task limit row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskBudgetLimitRecord {
    /// Task the limit applies to.
    pub task_id: Uuid,
    /// Cost/token limits.
    pub limit: BudgetLimit,
}

/// Complete persisted budget limit configuration for one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetLimitsRecord {
    /// Owning project.
    pub project_id: Uuid,
    /// Project lifetime total limit.
    pub project: BudgetLimit,
    /// UTC daily bucket limit.
    pub daily: BudgetLimit,
    /// Per-task limits ordered by task id.
    pub tasks: Vec<TaskBudgetLimitRecord>,
    /// Aggregate optimistic revision carried on the project-scope row.
    pub revision: u64,
    /// Last update timestamp.
    pub updated_at: OffsetDateTime,
}

impl BudgetLimitsRecord {
    /// Returns the core scope limits for one task (or unlimited task scope when `task_id` is none).
    #[must_use]
    pub fn limits_for_task(&self, task_id: Option<Uuid>) -> BudgetLimits {
        let task = task_id
            .and_then(|id| {
                self.tasks
                    .iter()
                    .find(|entry| entry.task_id == id)
                    .map(|entry| entry.limit)
            })
            .unwrap_or_default();
        BudgetLimits::new(self.project, self.daily, task)
    }

    /// Converts the record into the wire view.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::CorruptRow`] if the stored timestamp is out of range.
    pub fn to_view(&self) -> Result<BudgetLimitsView, BudgetError> {
        Ok(BudgetLimitsView {
            project_id: ProjectId::from_uuid(self.project_id),
            project: BudgetLimitView {
                limit_micros: self.project.limit_micros,
                limit_tokens: self.project.limit_tokens,
            },
            daily: BudgetLimitView {
                limit_micros: self.daily.limit_micros,
                limit_tokens: self.daily.limit_tokens,
            },
            tasks: self
                .tasks
                .iter()
                .map(|entry| TaskBudgetLimitView {
                    task_id: TaskId::from_uuid(entry.task_id),
                    limit_micros: entry.limit.limit_micros,
                    limit_tokens: entry.limit.limit_tokens,
                })
                .collect(),
            revision: self.revision,
            updated_at: timestamp_from_datetime(self.updated_at)?,
        })
    }
}

/// Input for replacing the complete budget limit configuration of one project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceBudgetLimitsInput {
    /// Project lifetime total limit.
    pub project_limit: BudgetLimit,
    /// UTC daily bucket limit.
    pub daily_limit: BudgetLimit,
    /// Per-task limits (validated unique and inside the project).
    pub task_limits: Vec<TaskBudgetLimitRecord>,
    /// Optional `expected_revision` body guard.
    pub expected_revision: Option<u64>,
    /// Optional `If-Match` header guard.
    pub if_match: Option<u64>,
}

fn optional_u64(value: Option<i64>) -> Result<Option<u64>, BudgetError> {
    value
        .map(|inner| u64::try_from(inner).map_err(|_| BudgetError::CorruptRow))
        .transpose()
}

fn optional_i64(value: Option<u64>) -> Result<Option<i64>, BudgetError> {
    value
        .map(|inner| {
            i64::try_from(inner)
                .map_err(|_| BudgetError::Validation("Budget limit is out of range."))
        })
        .transpose()
}

fn limit_from_columns(
    limit_micros: Option<i64>,
    limit_tokens: Option<i64>,
) -> Result<BudgetLimit, BudgetError> {
    Ok(BudgetLimit {
        limit_micros: optional_u64(limit_micros)?,
        limit_tokens: optional_u64(limit_tokens)?,
    })
}

/// Loads the persisted budget limit configuration for one project inside a connection.
///
/// # Errors
///
/// Returns [`BudgetError::NotFound`] when the project does not exist, or a storage error.
pub async fn fetch_limits_in_conn(
    conn: &mut PgConnection,
    project_id: Uuid,
) -> Result<BudgetLimitsRecord, BudgetError> {
    let rows = sqlx::query(
        "SELECT project_id, task_id, scope, limit_micros, limit_tokens, revision, updated_at \
         FROM budget_limits WHERE project_id = $1 ORDER BY scope, task_id NULLS FIRST, id",
    )
    .bind(project_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut project: Option<BudgetLimit> = None;
    let mut daily = BudgetLimit::UNLIMITED;
    let mut tasks: BTreeMap<Uuid, BudgetLimit> = BTreeMap::new();
    let mut revision: u64 = 1;
    let mut updated_at: Option<OffsetDateTime> = None;
    for row in &rows {
        let scope: String = row.try_get("scope")?;
        let limit = limit_from_columns(row.try_get("limit_micros")?, row.try_get("limit_tokens")?)?;
        match scope.as_str() {
            "project" => {
                project = Some(limit);
                let raw_revision: i64 = row.try_get("revision")?;
                revision = u64::try_from(raw_revision).map_err(|_| BudgetError::CorruptRow)?;
                updated_at = Some(row.try_get("updated_at")?);
            }
            "daily" => daily = limit,
            "task" => {
                let task_id: Option<Uuid> = row.try_get("task_id")?;
                let task_id = task_id.ok_or(BudgetError::CorruptRow)?;
                tasks.insert(task_id, limit);
            }
            _ => return Err(BudgetError::CorruptRow),
        }
    }
    if updated_at.is_none() {
        let project_updated: Option<OffsetDateTime> =
            sqlx::query_scalar("SELECT updated_at FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_optional(&mut *conn)
                .await?;
        let Some(project_updated) = project_updated else {
            return Err(BudgetError::NotFound("project"));
        };
        updated_at = Some(project_updated);
    }
    Ok(BudgetLimitsRecord {
        project_id,
        project: project.unwrap_or(BudgetLimit::UNLIMITED),
        daily,
        tasks: tasks
            .into_iter()
            .map(|(task_id, limit)| TaskBudgetLimitRecord { task_id, limit })
            .collect(),
        revision,
        updated_at: updated_at.unwrap_or(OffsetDateTime::UNIX_EPOCH),
    })
}

fn changed_fields(
    current: &BudgetLimitsRecord,
    input: &ReplaceBudgetLimitsInput,
) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if current.project != input.project_limit {
        fields.push("project_limit");
    }
    if current.daily != input.daily_limit {
        fields.push("daily_limit");
    }
    let current_tasks: BTreeMap<Uuid, BudgetLimit> = current
        .tasks
        .iter()
        .map(|entry| (entry.task_id, entry.limit))
        .collect();
    let input_tasks: BTreeMap<Uuid, BudgetLimit> = input
        .task_limits
        .iter()
        .map(|entry| (entry.task_id, entry.limit))
        .collect();
    if current_tasks != input_tasks {
        fields.push("task_limits");
    }
    fields
}

/// Replaces the complete budget limit configuration for one project inside a transaction.
///
/// Locks the project row, enforces the archived-project check, optimistic revision guards,
/// task/project membership and non-negative/bigint bounds, then writes limits, a `budget.updated`
/// event and an audit row in the same transaction.
///
/// # Errors
///
/// Returns validation, not-found, archived conflict, revision conflict or storage errors.
#[allow(clippy::too_many_lines)]
pub async fn replace_limits_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    input: &ReplaceBudgetLimitsInput,
    now: OffsetDateTime,
    updated_by: Option<Uuid>,
    actor: &BudgetActor,
) -> Result<BudgetLimitsRecord, BudgetError> {
    let status_row = sqlx::query("SELECT status FROM projects WHERE id = $1 FOR UPDATE")
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(status_row) = status_row else {
        return Err(BudgetError::NotFound("project"));
    };
    let status: String = status_row.try_get("status")?;
    if status != "active" {
        return Err(BudgetError::Conflict("Project is archived and read-only."));
    }

    let current = fetch_limits_in_conn(tx.as_mut(), project_id).await?;
    if input
        .expected_revision
        .is_some_and(|revision| revision != current.revision)
        || input
            .if_match
            .is_some_and(|revision| revision != current.revision)
    {
        return Err(BudgetError::RevisionConflict {
            current: current.revision,
        });
    }

    let mut task_ids = BTreeSet::new();
    for entry in &input.task_limits {
        if !task_ids.insert(entry.task_id) {
            return Err(BudgetError::Validation(
                "Task limit entries must have unique task ids.",
            ));
        }
        if !entry.limit.has_any() {
            return Err(BudgetError::Validation(
                "Per-task limit entries must specify at least one limit.",
            ));
        }
    }
    if !task_ids.is_empty() {
        let expected: Vec<Uuid> = task_ids.iter().copied().collect();
        let found: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = $1 AND id = ANY($2)")
                .bind(project_id)
                .bind(&expected)
                .fetch_all(tx.as_mut())
                .await?;
        let found: BTreeSet<Uuid> = found.into_iter().collect();
        if found.len() != expected.len() || !expected.iter().all(|id| found.contains(id)) {
            return Err(BudgetError::Validation(
                "Task limit references a task outside the project.",
            ));
        }
    }

    let changed = changed_fields(&current, input);
    let new_revision = current
        .revision
        .checked_add(1)
        .ok_or(BudgetError::Internal("budget revision"))?;
    let revision_i64 =
        i64::try_from(new_revision).map_err(|_| BudgetError::Internal("budget revision"))?;
    let project_uuid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO budget_limits \
            (id, project_id, task_id, scope, limit_micros, limit_tokens, revision, updated_by, \
             created_at, updated_at) \
         VALUES ($1, $2, NULL, 'project', $3, $4, $5, $6, $7, $7) \
         ON CONFLICT (project_id, scope) WHERE task_id IS NULL \
         DO UPDATE SET limit_micros = EXCLUDED.limit_micros, \
             limit_tokens = EXCLUDED.limit_tokens, \
             revision = EXCLUDED.revision, \
             updated_by = EXCLUDED.updated_by, \
             updated_at = EXCLUDED.updated_at",
    )
    .bind(project_uuid)
    .bind(project_id)
    .bind(optional_i64(input.project_limit.limit_micros)?)
    .bind(optional_i64(input.project_limit.limit_tokens)?)
    .bind(revision_i64)
    .bind(updated_by)
    .bind(now)
    .execute(tx.as_mut())
    .await?;

    sqlx::query("DELETE FROM budget_limits WHERE project_id = $1 AND scope IN ('daily', 'task')")
        .bind(project_id)
        .execute(tx.as_mut())
        .await?;

    if input.daily_limit.has_any() {
        sqlx::query(
            "INSERT INTO budget_limits \
                (id, project_id, task_id, scope, limit_micros, limit_tokens, revision, updated_by, \
                 created_at, updated_at) \
             VALUES ($1, $2, NULL, 'daily', $3, $4, 1, $5, $6, $6)",
        )
        .bind(Uuid::now_v7())
        .bind(project_id)
        .bind(optional_i64(input.daily_limit.limit_micros)?)
        .bind(optional_i64(input.daily_limit.limit_tokens)?)
        .bind(updated_by)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }

    let mut sorted_tasks: Vec<TaskBudgetLimitRecord> = input.task_limits.clone();
    sorted_tasks.sort_by_key(|entry| entry.task_id);
    for entry in &sorted_tasks {
        sqlx::query(
            "INSERT INTO budget_limits \
                (id, project_id, task_id, scope, limit_micros, limit_tokens, revision, updated_by, \
                 created_at, updated_at) \
             VALUES ($1, $2, $3, 'task', $4, $5, 1, $6, $7, $7)",
        )
        .bind(Uuid::now_v7())
        .bind(project_id)
        .bind(entry.task_id)
        .bind(optional_i64(entry.limit.limit_micros)?)
        .bind(optional_i64(entry.limit.limit_tokens)?)
        .bind(updated_by)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }

    let payload = json!({
        "scope": "project",
        "revision": new_revision,
        "project_limit_micros": input.project_limit.limit_micros,
        "project_limit_tokens": input.project_limit.limit_tokens,
        "daily_limit_micros": input.daily_limit.limit_micros,
        "daily_limit_tokens": input.daily_limit.limit_tokens,
        "task_limit_count": sorted_tasks.len(),
        "changed_fields": changed,
    });
    append_budget_event_in_tx(
        tx,
        EVENT_BUDGET_UPDATED,
        project_id,
        None,
        None,
        actor.queue_actor,
        payload,
        now,
    )
    .await?;

    let metadata: Value = json!({
        "revision": new_revision,
        "changed_fields": changed,
        "project_limit_micros": input.project_limit.limit_micros,
        "project_limit_tokens": input.project_limit.limit_tokens,
        "daily_limit_micros": input.daily_limit.limit_micros,
        "daily_limit_tokens": input.daily_limit.limit_tokens,
        "task_limit_count": sorted_tasks.len(),
    });
    record_budget_audit_in_tx(
        tx,
        actor,
        AUDIT_BUDGET_LIMITS_UPDATED,
        project_id,
        "project",
        project_id,
        metadata,
    )
    .await?;

    Ok(BudgetLimitsRecord {
        project_id,
        project: input.project_limit,
        daily: input.daily_limit,
        tasks: sorted_tasks,
        revision: new_revision,
        updated_at: now,
    })
}

/// PostgreSQL-backed budget limits service.
#[derive(Debug, Clone)]
pub struct BudgetLimitService {
    pool: PgPool,
}

impl BudgetLimitService {
    /// Creates a service over the shared connection pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Fetches the budget limit configuration for one project.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::NotFound`] for an unknown project or a storage error.
    pub async fn get_limits(&self, project_id: Uuid) -> Result<BudgetLimitsRecord, BudgetError> {
        let mut conn = self.pool.acquire().await?;
        fetch_limits_in_conn(&mut conn, project_id).await
    }

    /// Returns the core scope limits for one task in a project.
    ///
    /// # Errors
    ///
    /// Returns [`BudgetError::NotFound`] for an unknown project or a storage error.
    pub async fn limits_for_task(
        &self,
        project_id: Uuid,
        task_id: Option<Uuid>,
    ) -> Result<BudgetLimits, BudgetError> {
        let record = self.get_limits(project_id).await?;
        Ok(record.limits_for_task(task_id))
    }

    /// Replaces the complete budget configuration and reconciles open budget waits in one
    /// transaction.
    ///
    /// # Errors
    ///
    /// Returns validation, not-found, conflict, revision conflict or storage errors.
    pub async fn replace_limits(
        &self,
        project_id: Uuid,
        input: &ReplaceBudgetLimitsInput,
        now: OffsetDateTime,
        updated_by: Option<Uuid>,
        actor: &BudgetActor,
    ) -> Result<BudgetLimitsRecord, BudgetError> {
        let mut tx = self.pool.begin().await?;
        let record =
            replace_limits_in_tx(&mut tx, project_id, input, now, updated_by, actor).await?;
        crate::budgets::gate::reconcile_waits_in_tx(&mut tx, project_id, now, actor).await?;
        tx.commit().await?;
        Ok(record)
    }
}
