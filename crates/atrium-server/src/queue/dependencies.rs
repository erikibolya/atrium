//! Durable task dependency edge validation, persistence and claim-gate helpers.
//!
//! Semantics mirror old `AgentAtrium`: a task is claimable only when every dependency row resolves
//! to a non-deleted task whose status is `done`. `ready`, `running`, `review`, `blocked`,
//! `cancelled`, soft-deleted and missing prerequisites all fail the predicate. Soft-deleting a
//! task through the API removes edges that reference it (same cleanup as old `TaskDeleteService`),
//! so deleted prerequisites do not strand dependents; dangling edges inserted directly still hold
//! work back rather than releasing it.

use std::collections::{BTreeSet, HashMap};

use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::error::QueueError;
use crate::queue::model::TaskRecord;

/// Maximum direct dependencies accepted per task (aligned with the wire contract cap).
pub const MAX_TASK_DEPENDENCIES: usize = 100;

/// Loads `task_id -> [depends_on_task_id]` for the requested tasks in deterministic order.
///
/// # Errors
///
/// Returns database errors when the dependency query fails.
pub async fn load_task_dependency_map(
    conn: &mut PgConnection,
    task_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<Uuid>>, QueueError> {
    let mut map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    if task_ids.is_empty() {
        return Ok(map);
    }
    let rows = sqlx::query(
        "SELECT task_id, depends_on_task_id FROM task_dependencies \
         WHERE task_id = ANY($1) \
         ORDER BY task_id ASC, created_at ASC, depends_on_task_id ASC",
    )
    .bind(task_ids)
    .fetch_all(conn)
    .await?;
    for row in &rows {
        let task_id: Uuid = row.try_get("task_id")?;
        let depends_on: Uuid = row.try_get("depends_on_task_id")?;
        map.entry(task_id).or_default().push(depends_on);
    }
    Ok(map)
}

/// Loads one task's direct dependency ids.
///
/// # Errors
///
/// Returns database errors when the dependency query fails.
pub async fn load_task_dependency_ids(
    conn: &mut PgConnection,
    task_id: Uuid,
) -> Result<Vec<Uuid>, QueueError> {
    let rows = sqlx::query_scalar(
        "SELECT depends_on_task_id FROM task_dependencies \
         WHERE task_id = $1 ORDER BY created_at ASC, depends_on_task_id ASC",
    )
    .bind(task_id)
    .fetch_all(conn)
    .await?;
    Ok(rows)
}

/// Hydrates `TaskRecord.depends_on_task_ids` for a batch of records in one query.
///
/// # Errors
///
/// Returns database errors when the dependency query fails.
pub async fn hydrate_task_dependencies(
    conn: &mut PgConnection,
    tasks: &mut [TaskRecord],
) -> Result<(), QueueError> {
    let task_ids: Vec<Uuid> = tasks.iter().map(|task| task.id).collect();
    let mut map = load_task_dependency_map(conn, &task_ids).await?;
    for task in tasks {
        task.depends_on_task_ids = map.remove(&task.id).unwrap_or_default();
    }
    Ok(())
}

/// Hydrates the dependency ids on one task record.
///
/// # Errors
///
/// Returns database errors when the dependency query fails.
pub async fn hydrate_task_dependency(
    conn: &mut PgConnection,
    task: &mut TaskRecord,
) -> Result<(), QueueError> {
    task.depends_on_task_ids = load_task_dependency_ids(conn, task.id).await?;
    Ok(())
}

/// Validates dependency ids for a task in a project: uniqueness, bounds, self-reference,
/// existence/non-deletion, same-project isolation and cycles.
///
/// # Errors
///
/// Returns [`QueueError::Validation`] for invalid/self/cross-project/missing/duplicate
/// dependencies and [`QueueError::Conflict`] when the new edges would create a cycle.
pub async fn validate_task_dependency_ids(
    conn: &mut PgConnection,
    project_id: Uuid,
    task_id: Option<Uuid>,
    dependencies: &[Uuid],
) -> Result<(), QueueError> {
    if dependencies.len() > MAX_TASK_DEPENDENCIES {
        return Err(QueueError::Validation(
            "At most 100 task dependencies are allowed.",
        ));
    }
    let mut seen = BTreeSet::new();
    for dependency in dependencies {
        if !seen.insert(*dependency) {
            return Err(QueueError::Validation(
                "Task dependency ids must be unique.",
            ));
        }
        if task_id == Some(*dependency) {
            return Err(QueueError::Validation("A task cannot depend on itself."));
        }
    }
    if dependencies.is_empty() {
        return Ok(());
    }
    let rows =
        sqlx::query("SELECT id, project_id FROM tasks WHERE id = ANY($1) AND deleted_at IS NULL")
            .bind(dependencies)
            .fetch_all(&mut *conn)
            .await?;
    if rows.len() != dependencies.len() {
        return Err(QueueError::Validation(
            "Task dependencies must exist in the same project.",
        ));
    }
    for row in &rows {
        let dependency_project: Uuid = row.try_get("project_id")?;
        if dependency_project != project_id {
            return Err(QueueError::Validation(
                "Task dependencies must exist in the same project.",
            ));
        }
    }
    if let Some(task_id) = task_id {
        let creates_cycle: bool = sqlx::query_scalar(
            "WITH RECURSIVE reachable(id) AS ( \
                 SELECT unnest($1::uuid[]) \
                 UNION \
                 SELECT d.depends_on_task_id FROM task_dependencies d \
                 JOIN reachable r ON d.task_id = r.id \
             ) \
             SELECT EXISTS(SELECT 1 FROM reachable WHERE id = $2)",
        )
        .bind(dependencies)
        .bind(task_id)
        .fetch_one(&mut *conn)
        .await?;
        if creates_cycle {
            return Err(QueueError::Conflict(
                "Task dependency change would create a cycle.",
            ));
        }
    }
    Ok(())
}

/// Validates and replaces a task's direct dependency edges transactionally.
///
/// Returns the persisted dependency ids in canonical order.
///
/// # Errors
///
/// Returns validation/conflict errors from [`validate_task_dependency_ids`] or database errors.
pub async fn sync_task_dependencies_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    project_id: Uuid,
    dependencies: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, QueueError> {
    validate_task_dependency_ids(tx.as_mut(), project_id, Some(task_id), dependencies).await?;
    sqlx::query("DELETE FROM task_dependencies WHERE task_id = $1")
        .bind(task_id)
        .execute(tx.as_mut())
        .await?;
    for dependency in dependencies {
        sqlx::query(
            "INSERT INTO task_dependencies (task_id, depends_on_task_id, project_id, created_at) \
             VALUES ($1, $2, $3, $4)",
        )
        .bind(task_id)
        .bind(dependency)
        .bind(project_id)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }
    load_task_dependency_ids(tx.as_mut(), task_id).await
}

/// Returns `true` when every direct dependency of `task_id` is a non-deleted `done` task.
///
/// A task with no dependency rows is satisfied. Any missing/deleted/cancelled/non-done
/// prerequisite returns `false`.
///
/// # Errors
///
/// Returns database errors when the dependency query fails.
pub async fn task_dependencies_satisfied(
    conn: &mut PgConnection,
    task_id: Uuid,
) -> Result<bool, QueueError> {
    let satisfied: bool = sqlx::query_scalar(
        "SELECT NOT EXISTS ( \
             SELECT 1 FROM task_dependencies d \
             LEFT JOIN tasks dep \
                    ON dep.id = d.depends_on_task_id AND dep.deleted_at IS NULL \
             WHERE d.task_id = $1 \
               AND (dep.id IS NULL OR dep.status <> 'done') \
         )",
    )
    .bind(task_id)
    .fetch_one(conn)
    .await?;
    Ok(satisfied)
}

/// Removes all dependency edges that mention a soft-deleted task.
///
/// Called from the task delete transaction so deleted prerequisites release dependents, matching
/// old `AgentAtrium` cleanup semantics.
///
/// # Errors
///
/// Returns database errors when the cleanup fails.
pub async fn remove_task_dependency_edges_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> Result<u64, QueueError> {
    let result =
        sqlx::query("DELETE FROM task_dependencies WHERE task_id = $1 OR depends_on_task_id = $1")
            .bind(task_id)
            .execute(tx.as_mut())
            .await?;
    Ok(result.rows_affected())
}
