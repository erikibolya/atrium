//! A missing worker grant cannot authorize a failure report. An operator
//! can close a single interrupted job after inspecting the stopped service.
use super::{
    EVENT_UPDATE_FAILED, QueueActor, UPDATE_JOB_COLUMNS, UpdateError, UpdateJobRow,
    UpdateJobService, UpdateJobView, transition, worker_has_leases,
};
use atrium_contracts::updates::AbandonUpdateRequest;
use atrium_contracts::validation::Validate;
use sqlx::{Postgres, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

impl UpdateJobService {
    // Caller has identified an active job in the Ops snapshot or locked it for abandon.
    // Use stored status and both timestamps, even when health already displays offline.
    pub(crate) async fn recovery_ready_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        worker: Uuid,
        now: OffsetDateTime,
        offline_after: Duration,
    ) -> Result<bool, UpdateError> {
        let offline: bool = sqlx::query_scalar(
            "SELECT status='offline' AND revoked_at IS NULL
                    AND registered_at <= $2
                    AND (last_heartbeat_at IS NULL OR last_heartbeat_at <= $2)
               FROM workers WHERE id=$1",
        )
        .bind(worker)
        .bind(now.saturating_sub(offline_after))
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(UpdateError::NotFound)?;
        Ok(offline && !worker_has_leases(tx.as_mut(), worker, now).await?)
    }

    pub(in crate::updates) async fn abandon_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        job_id: Uuid,
        confirmation: &AbandonUpdateRequest,
        operator: Uuid,
        now: OffsetDateTime,
        offline_after: Duration,
    ) -> Result<UpdateJobView, UpdateError> {
        confirmation.validate().map_err(UpdateError::Validation)?;
        let worker = confirmation.worker_id.as_uuid();
        // Same lock order as scheduling, reports, claims and revocation. A
        // disconnected worker may still be running, so also require explicit
        // stop confirmation and a fresh check for both kinds of lease.
        sqlx::query("SELECT id FROM workers WHERE id=$1 FOR UPDATE")
            .bind(worker)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(UpdateError::NotFound)?;
        let select = format!(
            "SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs
              WHERE id=$1 AND worker_id=$2 FOR UPDATE"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(select))
            .bind(job_id)
            .bind(worker)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(UpdateError::NotFound)?;
        let job = UpdateJobRow::from_row(&row)?;
        if job.status != confirmation.expected_status
            || job.attempt != confirmation.attempt
            || job.sha256 != confirmation.sha256.as_str()
        {
            return Err(UpdateError::Conflict(
                "Reload the update before continuing.",
            ));
        }
        if !Self::recovery_ready_in_tx(tx, worker, now, offline_after).await? {
            return Err(UpdateError::Conflict(
                "The worker must be offline and have no live leases.",
            ));
        }

        // Preserve every installation field, even when the last successful
        // receipt was installed. Never synthesize a worker acknowledgement.
        let update = format!(
            "UPDATE worker_update_jobs
                SET status='failed', last_error_code='operator_abandoned',
                    last_error_message='An operator closed the interrupted update.',
                    finished_at=GREATEST(updated_at,$2), updated_at=GREATEST(updated_at,$2)
              WHERE id=$1 RETURNING {UPDATE_JOB_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(update))
            .bind(job_id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await?;
        let updated = UpdateJobRow::from_row(&row)?;
        transition::record(
            tx,
            &row,
            QueueActor::User(operator),
            EVENT_UPDATE_FAILED,
            updated.updated_at,
        )
        .await?;
        updated.to_view()
    }
}
