//! A manual render has no model reservation. Its independent request ID,
//! server-issued attempt key and command pointer let the server locate a
//! damaged dispatch in either direction. A lease still requires all three.
use crate::design::model::{JOB_SELECT, RenderJobRecord, map_job_row};
use crate::queue::delivery::CommandLeaseRow;
use crate::queue::{CommandStatus, QueueError};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

// Each rebuild dispatch has its own render job; manual retries reuse one
// job and request ID. Never follow an earlier attempt's pointer in preference
// to the actual command key. The caller locks the other row first.
const ATTEMPT: &str = "c.idempotency_key='design.render:'||design_render_jobs.id::text||':attempt:'||
    (design_render_jobs.infrastructure_attempts::bigint+design_render_jobs.task_attempts+1)::text
    OR (c.idempotency_key=design_render_jobs.idempotency_key AND c.idempotency_key LIKE 'preview.rebuild:%')";

fn matches() -> String {
    format!(
        "c.kind='design.render' AND c.run_id IS NULL
         AND c.project_id=design_render_jobs.project_id
         AND c.task_id IS NOT DISTINCT FROM design_render_jobs.task_id AND (
            (({ATTEMPT}) AND (design_render_jobs.command_id=c.id
                OR c.payload->>'request_id'=design_render_jobs.request_id::text))
            OR (design_render_jobs.command_id=c.id AND c.payload->>'request_id'=design_render_jobs.request_id::text
                AND c.status IN ('queued','claimed','running'))
         )"
    )
}

pub(super) async fn load_job_by_command(
    tx: &mut Transaction<'_, Postgres>,
    command: &CommandLeaseRow,
) -> Result<Option<RenderJobRecord>, QueueError> {
    let manual = command
        .idempotency_key
        .strip_prefix("design.render:")
        .and_then(|key| key.split_once(":attempt:"))
        .and_then(|(id, _)| Uuid::parse_str(id).ok());
    let binding = matches();
    let sql = format!(
        "SELECT {JOB_SELECT} FROM design_render_jobs
         WHERE (command_id=$1 OR id=$2 OR idempotency_key=$3) AND state=$4
           AND EXISTS (SELECT FROM worker_commands c WHERE c.id=$1 AND {binding})
         FOR UPDATE"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command.id)
        .bind(manual)
        .bind(&command.idempotency_key)
        .bind(if command.status == CommandStatus::Queued {
            "queued"
        } else {
            "running"
        })
        .fetch_all(tx.as_mut())
        .await?;
    let [row] = rows.as_slice() else {
        return if rows.is_empty() {
            Ok(None)
        } else {
            Err(QueueError::CorruptRow("ambiguous render command"))
        };
    };
    let mut job = map_job_row(row).map_err(|_| QueueError::CorruptRow("design_render_job"))?;
    if job.command_id != Some(command.id) {
        job.command_bound = false;
        // Only a terminal write may persist this correction.
        job.command_id = Some(command.id);
    }
    Ok(Some(job))
}

/// Task cancellation has already stopped the commands belonging to that
/// task. A historical automatic render may still be active. A concurrent
/// worker has the opposite lock order; leave the entire write for a retry.
pub(in crate::design) async fn owned_render_command(
    tx: &mut Transaction<'_, Postgres>,
    job: Uuid,
) -> Result<Option<Uuid>, QueueError> {
    let binding = matches();
    let sql = format!(
        "SELECT c.id FROM design_render_jobs JOIN worker_commands c
           ON (c.id=design_render_jobs.command_id OR {ATTEMPT})
         WHERE design_render_jobs.id=$1 AND {binding}
         ORDER BY ({ATTEMPT}) DESC LIMIT 1 FOR UPDATE OF c NOWAIT"
    );
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(job)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(QueueError::from)
}
