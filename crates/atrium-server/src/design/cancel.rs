//! Close Design work owned by a cancelled task. The queue owns the command
//! transition and user audit; Design owns the resulting system transitions.

use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;

use super::generation::{GENERATION_JOB_SELECT, fail_generation_job_in_tx, map_generation_job_row};
use super::model::{JOB_SELECT, STUDY_SELECT, map_job_row, map_study_row};
use super::worker::fail_job_in_tx;
use crate::preview::rebuild::{lock_preview_rebuild_for_design_job, record_rebuild_failure_in_tx};
use crate::queue::{QueueError, TaskRecord};

// A concurrent Design edit can already hold the study/job and need the
// command or task. Do not wait in reverse order or commit partial cancellation.
fn design_lock_error(error: sqlx::Error) -> QueueError {
    if error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .as_deref()
        == Some("55P03")
    {
        QueueError::Conflict("Design work is being updated. Retry cancellation.")
    } else {
        error.into()
    }
}

pub(crate) async fn cancel_task_jobs_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let studies = format!(
        "SELECT {STUDY_SELECT} FROM design_studies WHERE task_id=$1 AND project_id=$2 FOR UPDATE NOWAIT"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(studies))
        .bind(task.id)
        .bind(task.project_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(design_lock_error)?;
    for row in rows {
        let study = map_study_row(&row).map_err(|_| QueueError::CorruptRow("design_study"))?;
        // Include pending dispatch and infrastructure retries with no live command.
        let generations = format!(
            "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs \
             WHERE study_id=$1 AND project_id=$2 AND (task_id=$3 OR task_id IS NULL) \
             AND (state IN ('queued','running') OR (state='failed' AND retryable)) \
             FOR UPDATE NOWAIT"
        );
        let jobs = sqlx::query(sqlx::AssertSqlSafe(generations))
            .bind(study.id)
            .bind(task.project_id)
            .bind(task.id)
            .fetch_all(tx.as_mut())
            .await
            .map_err(design_lock_error)?;
        for row in jobs {
            let job = map_generation_job_row(&row)
                .map_err(|_| QueueError::CorruptRow("design_generation_job"))?;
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
            .await
            .map_err(design_lock_error)?;
        for row in jobs {
            let job = map_job_row(&row).map_err(|_| QueueError::CorruptRow("design_render_job"))?;
            if let Some(rebuild) = lock_preview_rebuild_for_design_job(tx, job.id).await? {
                // A preview rebuild must leave the approved round/variants intact.
                record_rebuild_failure_in_tx(
                    tx,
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
                fail_job_in_tx(
                    tx,
                    &job,
                    &study,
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
        }
    }
    Ok(())
}
