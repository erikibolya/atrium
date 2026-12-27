//! A generation can have many historical commands. Only its current attempt
//! may advance the job or be cancelled; old leases can still report usage.
use super::{
    CommandLeaseRow, CommandStatus, CoreJobState, GENERATION_JOB_SELECT, GenerationJobRecord,
    OffsetDateTime, Postgres, QueueError, Transaction, Uuid, generation_key,
    map_generation_job_row,
};

// The receipt survives cancellation, settlement and lease expiry. Its key
// contains both IDs, so it also distinguishes two attempts of the same job.
const FUNDED: &str = "EXISTS (
    SELECT FROM budget_reservations b
    WHERE b.project_id=j.project_id AND b.task_id IS NOT DISTINCT FROM j.task_id
      AND b.design_generation_job_id=j.id AND b.phase='design' AND b.run_id IS NULL
      AND b.reservation_key='design-generate:'||j.id::text||':command:'||c.id::text)";

pub(super) fn job_id(command: &CommandLeaseRow) -> Option<Uuid> {
    let (id, _) = command
        .idempotency_key
        .strip_prefix("design.generate:")?
        .split_once(":attempt:")?;
    Uuid::parse_str(id).ok()
}

/// Candidate discovery and the locked lookup must agree. In particular a
/// restricted loop has to find the original funded command even if another
/// study's ID has replaced the pointer. Neither check grants a lease.
pub(crate) fn matches_attempt() -> String {
    let key = "c.idempotency_key='design.generate:'||j.id::text||':attempt:'||
        (j.attempt::bigint+CASE WHEN j.state='queued' THEN 1 ELSE 0 END)::text";
    format!(
        "c.kind='design.generate' AND c.project_id=j.project_id
         AND c.task_id IS NOT DISTINCT FROM j.task_id AND c.run_id IS NULL AND (
            (j.command_id=c.id AND {key} AND c.payload->>'job_id'=j.id::text)
            OR ((j.command_id=c.id OR {key}) AND {FUNDED})
         )"
    )
}

/// The command is already locked. Its key and the job pointer normally
/// agree. If one is damaged, require the other plus the original reservation.
/// The damaged binding can settle a receipt but can never pass `plan::command`.
pub(super) async fn owner(
    tx: &mut Transaction<'_, Postgres>,
    command: &CommandLeaseRow,
) -> Result<Option<GenerationJobRecord>, QueueError> {
    let binding = matches_attempt();
    let sql = format!(
        "SELECT {GENERATION_JOB_SELECT} FROM design_generation_jobs j
         WHERE (j.id=$2 OR j.command_id=$1) AND j.state=$3 AND EXISTS (
            SELECT FROM worker_commands c WHERE c.id=$1 AND {binding}
         ) FOR UPDATE OF j"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(command.id)
        .bind(job_id(command))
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
            Err(QueueError::CorruptRow("ambiguous generation command"))
        };
    };
    let mut job =
        map_generation_job_row(row).map_err(|_| QueueError::CorruptRow("design_generation_job"))?;
    if job.command_id != Some(command.id) {
        job.command_bound = false;
        // Only a terminal write will persist this correction. A rejected
        // renewal, upload or event cannot change the job.
        job.command_id = Some(command.id);
    }
    Ok(Some(job))
}

/// A projection taken while locking the job can predate a wait on the study
/// or the current reservation. Pin the receipts again before detaching a
/// failed attempt, reserving another call, retiring a key or issuing a lease.
/// A late settlement takes its old command before the project, so never
/// wait for historical rows while holding the project.
pub(super) async fn lock_admission(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
) -> Result<bool, QueueError> {
    if !job.command_bound {
        return Ok(false);
    }
    let queued = job.state == CoreJobState::Queued;
    if queued && let Some(id) = job.command_id {
        // The worker has already locked this command and project. Only a
        // genuine expiry may arrive here with a previously released hold.
        let receipt = sqlx::query(
            "SELECT id FROM budget_reservations
             WHERE reservation_key=$1 AND project_id=$2 AND design_generation_job_id=$3
               AND task_id IS NOT DISTINCT FROM $4 AND phase='design' AND run_id IS NULL
               AND (status='active' OR (status='released' AND released_reason='expired'))
             FOR UPDATE",
        )
        .bind(super::design_generation_reservation_key(job.id, id))
        .bind(job.project_id)
        .bind(job.id)
        .bind(job.task_id)
        .fetch_optional(tx.as_mut())
        .await?;
        if receipt.is_none() {
            return Ok(false);
        }
    }
    if job.attempt > 0 {
        let previous: Option<Uuid> = sqlx::query_scalar(
            "SELECT command_id FROM design_generation_claims
             WHERE job_id=$1 AND attempt=$2 AND command_status='failed'
               AND reservation_status<>'active' FOR SHARE NOWAIT",
        )
        .bind(job.id)
        .bind(i64::from(job.attempt))
        .fetch_optional(tx.as_mut())
        .await?;
        if previous.is_none() || (!queued && previous != job.command_id) {
            return Ok(false);
        }
    }
    if !queued {
        return Ok(true);
    }
    // The audit rows are immutable. Every other dispatch for this next
    // attempt must still have its own cancelled command and released funds.
    Ok(sqlx::query_scalar(
        "SELECT NOT EXISTS (
            SELECT FROM design_generation_dispatches d
            WHERE d.job_id=$1 AND d.command_ref IS DISTINCT FROM $2::uuid::text
              AND NOT EXISTS (
                SELECT FROM design_generation_closed_dispatches r
                WHERE r.job_id=d.job_id AND r.command_ref=d.command_ref FOR SHARE NOWAIT
              ))",
    )
    .bind(job.id)
    .bind(job.command_id)
    .fetch_one(tx.as_mut())
    .await?)
}

/// A damaged pointer can name a different study in the same project. Look
/// up the unique attempt key independently, and require the funding receipt
/// before deviating from a verified pointer. A damaged key can still be
/// quarantined when the pointer and the receipt agree. Do not clear the lease
/// proof: the cancelled worker may yet report its actual spend.
pub(super) async fn cancel(
    tx: &mut Transaction<'_, Postgres>,
    job: &GenerationJobRecord,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, QueueError> {
    let attempt = match job.state {
        CoreJobState::Queued => job.attempt.saturating_add(1),
        CoreJobState::Running => job.attempt,
        _ => return Ok(job.command_id.filter(|_| job.command_bound)),
    };
    // Writers already hold study and job. A worker locks the command first.
    let binding = matches_attempt();
    let sql = format!(
        "SELECT c.id FROM design_generation_jobs j JOIN worker_commands c
           ON (c.id=j.command_id OR c.idempotency_key=$2)
         WHERE j.id=$1 AND {binding}
           AND (c.idempotency_key=$2 OR c.status IN ('queued','claimed','running'))
         ORDER BY (c.idempotency_key=$2) DESC LIMIT 1 FOR UPDATE OF c NOWAIT"
    );
    let command: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(job.id)
        .bind(generation_key(job.id, attempt))
        .fetch_optional(tx.as_mut())
        .await?;
    if let Some(id) = command {
        sqlx::query(
            "UPDATE worker_commands SET status='cancelled', finished_at=$1, updated_at=$1
             WHERE id=$2 AND status IN ('queued','claimed','running')",
        )
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await?;
    }
    Ok(command)
}
