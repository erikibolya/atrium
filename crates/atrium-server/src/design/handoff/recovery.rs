//! Restore the original evidence without a renderer when the files themselves
//! return. This also covers generated variants and unresolved Git operations.

use super::{check, release_estimate, set_pending};
use crate::artifacts::ArtifactStore;
use crate::queue::contention::Candidate;
use crate::queue::tx::{enqueue_admitted_run_task_in_tx, try_lock_run_admission};
use crate::queue::{EnqueueRunTaskRequest, QueueActor, QueueError, TaskRecord, load_task_in_tx};
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

/// The caller holds the task. Release a queued estimate or the desk of a
/// finished builder. The run stays available for human review and Git; a
/// recovered review cannot start a second model on this assignment.
pub(crate) async fn suspend(
    tx: &mut Transaction<'_, Postgres>,
    task: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let status: Option<String> = sqlx::query_scalar("SELECT status FROM tasks WHERE id=$1")
        .bind(task)
        .fetch_optional(tx.as_mut())
        .await?;
    match status.as_deref() {
        Some("ready") => release_estimate(tx, task, now).await?,
        Some("review") => {
            sqlx::query(
                "UPDATE runs SET design_agent_released_at=$2 WHERE id IN (
                    SELECT r.id FROM runs r WHERE r.task_id=$1
                    AND r.status IN ('waiting_for_approval','running') AND r.design_agent_released_at IS NULL
                    AND NOT EXISTS(SELECT FROM worker_commands c WHERE c.run_id=r.id AND c.status IN ('claimed','running'))
                    AND EXISTS(SELECT FROM worker_commands c WHERE c.run_id=r.id AND c.kind='run_task' AND c.status='completed')
                    ORDER BY r.id FOR UPDATE SKIP LOCKED)")
                .bind(task).bind(now).execute(tx.as_mut()).await?;
        }
        _ => {}
    }
    Ok(())
}

/// Recovery already owns the task. A claim/cancellation can own the command,
/// and a budget writer can own the project and need the task next. In either
/// case commit the evidence and let the next tick make the paid admission.
pub(crate) async fn try_lock_admission(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
) -> Result<bool, QueueError> {
    if !try_lock_run_admission(tx, task.id).await? {
        return Ok(false);
    }
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM projects WHERE id=$1 AND status='active'
            AND deleted_at IS NULL FOR NO KEY UPDATE SKIP LOCKED)",
    )
    .bind(task.project_id)
    .fetch_one(tx.as_mut())
    .await?)
}

/// Reuse an existing command or replace a suspended attempt. A wait/block
/// belongs to the implementation and cannot roll back the render receipt.
pub(super) async fn readmit(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if !try_lock_admission(tx, task).await? {
        return Ok(());
    }
    match enqueue_admitted_run_task_in_tx(
        tx,
        &EnqueueRunTaskRequest {
            task_id: task.id,
            idempotency_key: None,
            payload: json!({}),
            priority: None,
            actor: QueueActor::System,
            now,
        },
    )
    .await
    {
        Ok(_) | Err(QueueError::BudgetUnavailable(_)) => Ok(()),
        Err(error) => Err(error),
    }
}

/// A failed render has not changed the publication. Resume the queued
/// implementation only if the previous evidence and today's budget allow it.
/// A busy task is left to the normal planner, without waiting in reverse order.
pub(crate) async fn after_failed_rebuild(
    tx: &mut Transaction<'_, Postgres>,
    store: &ArtifactStore,
    variant: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let task:Option<Uuid>=sqlx::query_scalar(
        "SELECT t.id FROM tasks t JOIN design_handoffs h ON h.id=t.design_handoff_id
           AND h.implementation_task_id=t.id AND h.project_id=t.project_id
         JOIN projects p ON p.id=t.project_id AND p.status='active' AND p.deleted_at IS NULL
         WHERE h.variant_id=$1 AND t.deleted_at IS NULL AND t.status='ready' AND t.pending_approver_id IS NULL
           AND EXISTS(SELECT FROM worker_commands c WHERE c.task_id=t.id AND c.status='queued' AND c.kind='run_task')
         FOR UPDATE OF t SKIP LOCKED")
        .bind(variant).fetch_optional(tx.as_mut()).await?;
    if let Some(id) = task
        && let Some(task) = load_task_in_tx(tx, id).await?
        && check(tx, Some(store), &task, None, now)
            .await?
            .reason()
            .is_none()
    {
        readmit(tx, &task, now).await?;
    }
    Ok(())
}

/// Called only after checking the original publication, physical bytes,
/// cached hashes, live links, selection and source under the same locks.
pub(super) async fn resume_original(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    if !set_pending(tx, task, id, false, now).await? {
        return Err(QueueError::Conflict(
            "The design handoff changed during recovery.",
        ));
    }
    // Invalidate in-flight observations even when restore and observation
    // share a millisecond. Leave an admitted Ready verification pin intact.
    sqlx::query(
        "WITH renewed AS (
             UPDATE goal_acceptance_plans a SET requested_at=$3,requested_revision=t.revision+1
             FROM tasks t WHERE a.task_id=$1 AND t.id=a.task_id AND t.status='blocked'
               AND a.accepted_at IS NULL AND a.requested_at IS NOT NULL RETURNING a.task_id
         )
         UPDATE tasks SET design_review_refs=jsonb_set(design_review_refs,'{pending_rebuild}','false'),
            revision=revision+CASE WHEN EXISTS(SELECT FROM renewed) THEN 1 ELSE 0 END,
            updated_at=CASE WHEN EXISTS(SELECT FROM renewed) THEN $3 ELSE updated_at END
         WHERE id=$1 AND design_handoff_id=$2")
        .bind(task.id).bind(id).bind(now).execute(tx.as_mut()).await?;
    Ok(())
}

/// Review has no Ready candidate and can hold a desk indefinitely. Inspect
/// it before taking the capacity snapshot. Recheck previously held tasks
/// without starting work, changing a decision or retrying a render.
pub(crate) async fn reconcile(
    tx: &mut Transaction<'_, Postgres>,
    projects: &[Uuid],
    store: Option<&ArtifactStore>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let Some(store) = store else { return Ok(()) };
    let ids:Vec<Uuid>=sqlx::query_scalar(
        "SELECT t.id FROM tasks t LEFT JOIN design_handoffs h ON h.id=t.design_handoff_id
           AND h.implementation_task_id=t.id AND h.project_id=t.project_id
         LEFT JOIN design_implementation_holds hold ON hold.task_id=t.id
         WHERE t.project_id=ANY($1) AND t.deleted_at IS NULL
           AND ((t.status='review' AND h.id IS NOT NULL)
             OR (h.pending_rebuild AND t.status IN ('backlog','ready','blocked'))
             OR (hold.broken_link AND t.status IN ('ready','review')))
           AND NOT EXISTS(SELECT FROM project_loops l WHERE l.project_id=t.project_id
               AND (l.state<>'active' OR l.only_generation_job_id IS NOT NULL OR l.only_task_id<>t.id))
           AND NOT EXISTS(SELECT FROM worker_commands c WHERE c.task_id=t.id AND c.status IN ('claimed','running'))
           AND NOT EXISTS(SELECT FROM preview_rebuild_jobs b WHERE b.variant_id=h.variant_id AND b.state IN ('queued','running'))
         ORDER BY t.id FOR UPDATE OF t SKIP LOCKED")
        .bind(projects).fetch_all(tx.as_mut()).await?;
    for id in ids {
        let Some(task) = load_task_in_tx(tx, id).await? else {
            continue;
        };
        // A cancellation can already own the command and need this task.
        // Leave the hold intact; the next tick can safely reconsider it.
        if task.status == atrium_core::TaskStatus::Ready && !try_lock_run_admission(tx, id).await? {
            continue;
        }
        let mut candidate = Candidate::begin(tx).await?;
        let result = async {
            let evidence = check(&mut candidate.tx, Some(store), &task, None, now).await?;
            if evidence.reason().is_some() {
                suspend(&mut candidate.tx, id, now).await?;
            }
            Ok(())
        }
        .await;
        candidate.finish(result).await?;
    }
    Ok(())
}
