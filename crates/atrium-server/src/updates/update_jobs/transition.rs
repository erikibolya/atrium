//! Persist transition evidence using only scalar columns. Revoking a worker
//! must not depend on decoding an older release manifest.
use super::EVENT_UPDATE_FAILED;
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{QueueActor, QueueError};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

/// Caller holds the same worker row lock as scheduling. Use a separate statement
/// after taking that lock so a concurrent scheduler's committed job is visible.
pub(crate) async fn settle_revoked_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    worker_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let updated = sqlx::query(
        "UPDATE worker_update_jobs SET status='failed', last_error_code='worker_revoked',
                last_error_message='Worker registration was revoked.',
                finished_at=GREATEST(updated_at,$2), updated_at=GREATEST(updated_at,$2)
         WHERE worker_id=$1 AND status IN ('requested','verified','draining','installed')
         RETURNING id, worker_id, status, target_version, expected_commit, installed_version,
                   drained, restart_scheduled, last_error_code, drain_deadline_at, attempt, finished_at",
    )
    .bind(worker_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await?;
    // The partial unique index permits one active job per worker.
    if let Some(row) = updated {
        record(
            tx,
            &row,
            QueueActor::System,
            EVENT_UPDATE_FAILED,
            row.try_get("finished_at")?,
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn record(
    tx: &mut Transaction<'_, Postgres>,
    row: &PgRow,
    actor: QueueActor,
    event_type: &str,
    now: OffsetDateTime,
) -> Result<(), QueueError> {
    let job_id: Uuid = row.try_get("id")?;
    let worker_id: Uuid = row.try_get("worker_id")?;
    let metadata = json!({
        "job_id": job_id,
        "worker_id": worker_id,
        "status": row.try_get::<&str, _>("status")?,
        "target_version": row.try_get::<&str, _>("target_version")?,
        "expected_commit": row.try_get::<&str, _>("expected_commit")?,
        "installed_version": row.try_get::<Option<&str>, _>("installed_version")?,
        "drained": row.try_get::<Option<bool>, _>("drained")?,
        "restart_scheduled": row.try_get::<Option<bool>, _>("restart_scheduled")?,
        "error_code": row.try_get::<Option<&str>, _>("last_error_code")?,
    });
    let mut payload = metadata.clone();
    let deadline: Option<OffsetDateTime> = row.try_get("drain_deadline_at")?;
    payload["drain_deadline_at_ms"] = json!(deadline.map(|v| v.unix_timestamp_nanos() / 1_000_000));
    payload["attempt"] = json!(row.try_get::<i32, _>("attempt")?);
    let event = NewEvent::new(event_type, None, actor, payload, now)
        .with_links(None, None, Some(worker_id))
        .with_resource("worker_update_job", job_id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        event_type,
        None,
        "worker_update_job",
        job_id,
        metadata,
    )
    .await
}
