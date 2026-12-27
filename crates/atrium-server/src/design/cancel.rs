//! Close Design work owned by a cancelled task. The queue owns the command
//! transition and user audit; Design owns the resulting system transitions.

use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use super::generation::{
    GENERATION_JOB_SELECT, fail_generation_job_in_tx, generation_revision_matches,
    invalidate_generation_job_in_tx, map_generation_job_row,
};
use super::model::{JOB_SELECT, StudyRecord, map_job_row};
use super::service::load_study;
use super::worker::{Failure, fail_job_in_tx, manual_current, owned_render_command};
use crate::preview::rebuild::{lock_preview_rebuild_for_design_job, record_rebuild_failure_in_tx};
use crate::queue::{QueueActor, QueueError, TaskRecord};

// A concurrent edit can already hold the study/job and need the command
// or task. Preserve NOWAIT's SQLSTATE until the caller can roll back this
// candidate or return a conflict at the HTTP boundary.
pub(crate) async fn cancel_task_jobs_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let studies = sqlx::query_scalar(
        "SELECT id FROM design_studies WHERE task_id=$1 AND project_id=$2 FOR UPDATE NOWAIT",
    )
    .bind(task.id)
    .bind(task.project_id)
    .fetch_all(tx.as_mut())
    .await?;
    for id in studies {
        let study = load_study(tx.as_mut(), task.project_id, id)
            .await?
            .ok_or(QueueError::CorruptRow("design_study"))?;
        cancel_task_generations(tx, task, &study, now).await?;
        cancel_task_renders(tx, task, &study, now).await?;
    }
    Ok(())
}

async fn cancel_task_generations(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    // Include pending dispatch and infrastructure retries with no live command.
    let generations = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j \
             WHERE study_id=$1 AND project_id=$2 AND (task_id=$3 OR task_id IS NULL) \
             AND (state IN ('queued','running') OR (state='failed' AND retryable)) \
             FOR UPDATE NOWAIT"
    );
    let jobs = sqlx::query(sqlx::AssertSqlSafe(generations))
        .bind(study.id)
        .bind(task.project_id)
        .bind(task.id)
        .fetch_all(tx.as_mut())
        .await?;
    for row in jobs {
        let job = map_generation_job_row(&row)
            .map_err(|_| QueueError::CorruptRow("design_generation_job"))?;
        if !generation_revision_matches(&job, study) {
            invalidate_generation_job_in_tx(
                tx,
                &job,
                "cancelled",
                "Backing task was cancelled.",
                QueueActor::System,
                None,
                now,
            )
            .await?;
            continue;
        }
        fail_generation_job_in_tx(
            tx,
            &job,
            "cancelled",
            Some("infrastructure"),
            false,
            "Backing task was cancelled.",
            true,
            None,
            now,
        )
        .await?;
    }
    Ok(())
}

async fn cancel_task_renders(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    study: &StudyRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let renders = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs \
             WHERE study_id=$1 AND project_id=$2 AND task_id=$3 \
             AND state IN ('queued','running') FOR UPDATE NOWAIT"
    );
    let jobs = sqlx::query(sqlx::AssertSqlSafe(renders))
        .bind(study.id)
        .bind(task.project_id)
        .bind(task.id)
        .fetch_all(tx.as_mut())
        .await?;
    for row in jobs {
        let mut job = map_job_row(&row).map_err(|_| QueueError::CorruptRow("design_render_job"))?;
        job.command_id = owned_render_command(tx, job.id).await?;
        if let Some(rebuild) = lock_preview_rebuild_for_design_job(tx, &job).await? {
            // A preview rebuild must leave the approved round/variants intact.
            record_rebuild_failure_in_tx(
                tx,
                &mut super::artifacts::Inspection::locked(None),
                &job,
                &rebuild,
                "cancelled",
                Some("infrastructure"),
                false,
                "Backing task was cancelled.",
                true,
                None,
                now,
            )
            .await?;
        } else {
            let failure = if manual_current(tx, &job, study).await? {
                Failure::Cancelled
            } else {
                Failure::Superseded
            };
            fail_job_in_tx(
                tx,
                &job,
                study,
                "cancelled",
                Some("infrastructure"),
                false,
                "Backing task was cancelled.",
                failure,
                None,
                now,
            )
            .await?;
        }
    }
    Ok(())
}

pub(super) enum LegacyRender<'a> {
    Succeeded,
    Cancelled(&'a str),
    Failed {
        class: &'a str,
        code: &'a str,
        message: &'a str,
        retryable: bool,
    },
}

/// Older studies can have an automatic render mirroring their generation.
/// A damaged link cannot authorize any action on another study's command.
/// Human edits and worker settlement use the same lock order and identity.
pub(super) async fn settle_legacy_render(
    tx: &mut Transaction<'_, Postgres>,
    study: Uuid,
    outcome: LegacyRender<'_>,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs
         WHERE study_id=$1 AND auto_generated AND state IN ('queued','running')
         FOR UPDATE NOWAIT"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(study)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else { return Ok(()) };
    let job = map_job_row(&row).map_err(|_| QueueError::CorruptRow("design_render_job"))?;
    let command = owned_render_command(tx, job.id).await?;
    let (state, status, class, code, message, retryable) = match outcome {
        LegacyRender::Succeeded if super::service::checked_render_plan(&job).is_some() => {
            ("succeeded", "completed", None, None, None, false)
        }
        LegacyRender::Succeeded => (
            "failed",
            "failed",
            Some("configuration"),
            Some("config_invalid"),
            Some("The original automatic render could not be verified."),
            false,
        ),
        LegacyRender::Cancelled(reason) => (
            "cancelled",
            "cancelled",
            Some("infrastructure"),
            Some("cancelled"),
            Some(reason),
            false,
        ),
        LegacyRender::Failed {
            class,
            code,
            message,
            retryable,
        } => (
            "failed",
            "failed",
            Some(class),
            Some(code),
            Some(message),
            retryable,
        ),
    };
    if let Some(id) = command {
        sqlx::query(
            "UPDATE worker_commands SET status=$2, finished_at=$3, updated_at=$3, lease_token_hash=NULL
             WHERE id=$1 AND kind='design.render' AND status IN ('queued','claimed','running')",
        )
        .bind(id)
        .bind(status)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
    }
    sqlx::query(
        "UPDATE design_render_jobs SET command_id=$2, state=$3, failure_class=$4, failure_code=$5,
         failure_message=$6, retryable=$7, finished_at=$8, updated_at=$8 WHERE id=$1",
    )
    .bind(job.id)
    .bind(command)
    .bind(state)
    .bind(class)
    .bind(code)
    .bind(message)
    .bind(retryable)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}
