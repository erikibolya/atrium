//! Goal acceptance is separate from specialist review and merge. All writers lock the task first.
use atrium_contracts::orchestrator::{GoalCheck, OrchestratorPlanPayload};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::{QueueError, TaskRecord};

pub(crate) const MISSING: &str = "goal_evidence_missing";
pub(crate) const INCOMPLETE: &str = "goal_scope_incomplete";
pub(crate) const EXTERNAL: &str = "goal_external_dependency";
pub(crate) const FAILED: &str = "goal_check_failed";
pub(crate) const DUPLICATE: &str = "goal_duplicate_pending";

fn original(task: &TaskRecord) -> Value {
    json!({"title":task.title,"description":task.description,"acceptance_criteria":task.acceptance_criteria})
}

pub(crate) async fn save_plan(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    plan: Option<(&OrchestratorPlanPayload, Uuid)>,
    children: &[Uuid],
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let (version, checks, duplicate) = if let Some((plan, run_id)) = plan {
        (
            run_id,
            json!(plan.checks),
            plan.duplicate_of.map(atrium_contracts::TaskId::as_uuid),
        )
    } else {
        // Direct assignments and manually split goals retain their entire original request.
        // The verifier must have an explicit test for this version; no generic green fallback.
        let check = GoalCheck {
            key: "original".into(),
            source: task.title.clone(),
            initial: "Before the requested change".into(),
            expected: task
                .acceptance_criteria
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| task.title.clone()),
            test: "Verify the complete original request on the merged build, including any external operation.".into(),
            owners: (0..children.len()).collect(),
            service: None,
        };
        (Uuid::now_v7(), json!([check]), None)
    };
    sqlx::query(
        "INSERT INTO goal_acceptance_plans
            (version,task_id,project_id,plan_run_id,original,checks,children,duplicate_of,created_at)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(version)
    .bind(task.id)
    .bind(task.project_id)
    .bind(plan.map(|(_, id)| id))
    .bind(original(task))
    .bind(checks)
    .bind(children)
    .bind(duplicate)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

pub(crate) async fn has_plan(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<bool, QueueError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM goal_acceptance_plans WHERE task_id=$1 AND accepted_at IS NULL)",
    )
    .bind(id)
    .fetch_one(tx.as_mut())
    .await?)
}

/// Bind the verification request to the last integrated revision, never the planner's branch
/// for a work plan. Cancellation/deletion cannot shrink the original set of obligations.
pub(crate) async fn request(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<&'static str, QueueError> {
    let rows: Vec<(Uuid, bool, Option<String>)> = sqlx::query_as(
        "SELECT t.id, t.status='done' AND t.deleted_at IS NULL, COALESCE(a.build_commit,r.merge_commit)
         FROM tasks t LEFT JOIN LATERAL (SELECT merge_commit, finished_at FROM runs WHERE task_id=t.id AND status='succeeded'
             AND merge_commit IS NOT NULL ORDER BY finished_at DESC,id DESC LIMIT 1) r ON true
         LEFT JOIN LATERAL (SELECT build_commit, requested_at FROM goal_acceptance_plans WHERE task_id=t.id AND accepted_at IS NOT NULL
              ORDER BY accepted_at DESC LIMIT 1) a ON true
         WHERE t.parent_id=$1 ORDER BY COALESCE(a.requested_at,r.finished_at),t.id",
    )
    .bind(task.id)
    .fetch_all(tx.as_mut())
    .await?;
    let children: Vec<_> = rows.iter().map(|r| r.0).collect();
    if !has_plan(tx, task.id).await? {
        save_plan(tx, task, None, &children, now).await?;
    }
    let (intact, external, plan_run, duplicate): (bool, bool, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT original=$2 AND children @> $3 AND children <@ $3,
          EXISTS(SELECT FROM jsonb_array_elements(checks) c WHERE c ? 'service'),plan_run_id,duplicate_of
         FROM goal_acceptance_plans WHERE task_id=$1 AND accepted_at IS NULL",
    )
    .bind(task.id)
    .bind(original(task))
    .bind(&children)
    .fetch_one(tx.as_mut())
    .await?;
    if !intact || rows.iter().any(|r| !r.1) {
        return Ok(INCOMPLETE);
    }
    let build: Option<String> = if let Some(id) = duplicate {
        let accepted: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(
                (SELECT build_commit FROM goal_acceptance_plans WHERE task_id=t.id AND accepted_at IS NOT NULL
                 ORDER BY accepted_at DESC LIMIT 1),
                (SELECT merge_commit FROM runs WHERE task_id=t.id AND status='succeeded'
                 AND merge_commit IS NOT NULL ORDER BY finished_at DESC,id DESC LIMIT 1))
             FROM tasks t WHERE t.id=$1 AND project_id=$2 AND team_id IS NOT DISTINCT FROM $3
             AND status='done' AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(task.project_id)
        .bind(task.team_id)
        .fetch_optional(tx.as_mut())
        .await?
        .flatten();
        if accepted.is_none() {
            return Ok(DUPLICATE);
        }
        accepted
    } else if rows.is_empty() {
        sqlx::query_scalar(
            "SELECT CASE WHEN id=$2 THEN head_commit ELSE merge_commit END FROM runs
           WHERE task_id=$1 AND status='succeeded' AND (id=$2 OR ($2 IS NULL AND merge_commit IS NOT NULL))
           ORDER BY finished_at DESC,id DESC LIMIT 1",
        )
        .bind(task.id)
        .bind(plan_run)
        .fetch_optional(tx.as_mut())
        .await?
        .flatten()
    } else if rows.iter().all(|r| r.2.is_some()) {
        rows.last().and_then(|r| r.2.clone())
    } else {
        None
    };
    let required: std::collections::BTreeSet<_> = rows
        .iter()
        .filter_map(|row| row.2.as_deref())
        .filter(|sha| Some(*sha) != build.as_deref())
        .collect();
    sqlx::query(
        "UPDATE goal_acceptance_plans a SET build_commit=$2,requested_at=$3,
                 required_commits=$4, requested_revision=t.revision+1 FROM tasks t
                 WHERE a.task_id=$1 AND t.id=$1 AND a.accepted_at IS NULL",
    )
    .bind(task.id)
    .bind(build)
    .bind(now)
    .bind(required.into_iter().collect::<Vec<_>>())
    .execute(tx.as_mut())
    .await?;
    Ok(if external { EXTERNAL } else { MISSING })
}

/// A pending duplicate has its own checks, but they must run on the original's
/// integrated build. Completion of the original wakes only its direct waiters.
pub(crate) async fn wake_duplicates(
    tx: &mut Transaction<'_, Postgres>,
    original: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    use crate::queue::{
        NewEvent, QueueActor, append_event_in_tx, lock_task_in_tx, record_audit_in_tx,
    };
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT a.task_id FROM goal_acceptance_plans a JOIN tasks t ON t.id=a.task_id
         WHERE a.duplicate_of=$1 AND a.accepted_at IS NULL AND t.status='blocked'
         AND t.needs_attention_reason=$2 AND t.deleted_at IS NULL ORDER BY a.task_id",
    )
    .bind(original)
    .bind(DUPLICATE)
    .fetch_all(tx.as_mut())
    .await?;
    for id in ids {
        let Some(task) = lock_task_in_tx(tx, id).await? else {
            continue;
        };
        if task.status != atrium_core::TaskStatus::Blocked
            || task.needs_attention_reason.as_deref() != Some(DUPLICATE)
        {
            continue;
        }
        let reason = request(tx, &task, now).await?;
        if reason == DUPLICATE {
            continue;
        }
        sqlx::query(
            "UPDATE tasks SET revision=revision+1,updated_at=$2,needs_attention_reason=$3 WHERE id=$1",
        )
        .bind(id)
        .bind(now)
        .bind(reason)
        .execute(tx.as_mut())
        .await?;
        let payload = json!({"reason":reason,"duplicate_of":original});
        let action = "task.acceptance_requested";
        let event = NewEvent::new(
            action,
            Some(task.project_id),
            QueueActor::System,
            payload.clone(),
            now,
        )
        .with_links(Some(id), None, None)
        .with_resource("task", id.to_string(), Some(task.revision + 1));
        append_event_in_tx(tx, &event).await?;
        record_audit_in_tx(
            tx,
            QueueActor::System,
            action,
            Some(task.project_id),
            "task",
            id,
            payload,
        )
        .await?;
    }
    Ok(())
}
