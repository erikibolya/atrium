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
    // Hidden Design records must never be either end of a new edge.
    // An empty replacement above can still remove historical mistakes.
    let valid: bool = sqlx::query_scalar(
        "SELECT count(*)=cardinality($1) AND NOT EXISTS(
            SELECT FROM tasks WHERE id=$3 AND kind='design_study'
         ) FROM tasks WHERE id=ANY($1::uuid[]) AND project_id=$2
           AND deleted_at IS NULL AND kind <> 'design_study'",
    )
    .bind(dependencies)
    .bind(project_id)
    .bind(task_id)
    .fetch_one(&mut *conn)
    .await?;
    if !valid {
        return Err(QueueError::Validation(
            "Dependencies must link board tasks in the same project.",
        ));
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
        "SELECT NOT EXISTS (SELECT FROM open_task_dependencies WHERE task_id=$1)",
    )
    .bind(task_id)
    .fetch_one(conn)
    .await?;
    Ok(satisfied)
}

/// Free estimates which would otherwise prevent a prerequisite from starting.
/// The supervisor sweeps active, unrestricted queues; a competing admission can
/// do the same for its own project before recording a wait. Skip busy rows in
/// every lock class, including when a worker already has the command lock.
///
/// Only suspend a command for which we actually released a live estimate.
/// Never alter a lease, a model phase, a preview, or an expired admission.
pub(crate) async fn defer_waiting_estimates(
    tx: &mut Transaction<'_, Postgres>,
    admission: Option<(Uuid, Uuid)>,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "WITH waiting AS MATERIALIZED (
            SELECT c.id AS command_id, b.id AS reservation_id
            FROM worker_commands c
            JOIN projects p ON p.id=c.project_id AND p.status='active' AND p.deleted_at IS NULL
            JOIN project_loops l ON l.project_id=p.id AND l.state='active'
                AND l.only_task_id IS NULL AND l.only_generation_job_id IS NULL
                AND (l.deadline_at IS NULL OR l.deadline_at>$1)
            JOIN tasks t ON t.id=c.task_id AND t.project_id=p.id AND t.status='ready'
                AND t.deleted_at IS NULL AND t.pending_approver_id IS NULL
            JOIN budget_reservations b ON b.task_id=t.id AND b.project_id=p.id
                AND b.status='active' AND b.phase='run' AND b.run_id IS NULL
                AND b.design_generation_job_id IS NULL AND b.capture_command_id IS NULL
                AND b.reservation_key LIKE 'run-estimate:' || t.id::text || ':rev:%'
                AND (b.expires_at IS NULL OR b.expires_at>$1)
            WHERE c.kind='run_task' AND c.status='queued' AND c.run_id IS NULL
                AND c.attempt=0 AND c.claimed_at IS NULL AND c.lease_id IS NULL
                AND ($2::uuid IS NULL OR p.id=$2) AND c.task_id IS DISTINCT FROM $3
                AND EXISTS (SELECT FROM open_task_dependencies d WHERE d.task_id=t.id)
                AND NOT EXISTS (SELECT FROM project_schedules s WHERE s.project_id=p.id AND s.enabled
                    AND NOT atrium_schedule_open(s.timezone,s.windows,s.manual_override_until,$1))
            ORDER BY c.id,b.id FOR UPDATE OF c SKIP LOCKED
                FOR NO KEY UPDATE OF p,t,b SKIP LOCKED FOR SHARE OF l SKIP LOCKED
         ), released AS (
            UPDATE budget_reservations b SET status='released',released_reason='released',
                released_at=$1,updated_at=$1
            FROM waiting w WHERE b.id=w.reservation_id RETURNING w.command_id
         )
         UPDATE worker_commands c SET dependency_deferred_at=$1,updated_at=$1
         WHERE c.id IN (SELECT command_id FROM released)",
    )
    .bind(now)
    .bind(admission.map(|a| a.0))
    .bind(admission.map(|a| a.1))
    .execute(tx.as_mut())
    .await?;
    Ok(result.rows_affected() != 0)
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
