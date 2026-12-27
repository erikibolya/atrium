//! A single sweep runs before claims for every project. Keep the deadline
//! fixed and advance by the last examined key, including a busy command.
//! Each kind owns its reconciliation and receipt in the same savepoint.

use super::{
    DEFAULT_LEASE_TTL, PendingRecovery, QueueService, expire_command_in_tx, lock_command_in_tx,
};
use crate::queue::error::lock_unavailable;
use crate::queue::evidence::Guard;
use crate::queue::{QueueActor, QueueError, RecoveredCommand};
use atrium_core::FailureReason;
use sqlx::{Acquire, Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

const BATCH_SIZE: i64 = 25;
type Position = (OffsetDateTime, Uuid);
type Expired = (OffsetDateTime, Uuid, String);

impl QueueService {
    async fn expired_batch(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: OffsetDateTime,
        after: Option<Position>,
    ) -> Result<Vec<Expired>, QueueError> {
        Ok(sqlx::query_as(
            "SELECT d.deadline,c.id,c.kind FROM worker_commands c
             CROSS JOIN LATERAL (
                 SELECT CASE WHEN c.status='queued' THEN c.created_at+interval '3 minutes'
                   ELSE command_lease_deadline(c.lease_expires_at,c.lease_renewed_at,
                      CASE WHEN c.kind IN ('run_task','merge_run') THEN $2::interval ELSE $3::interval END)
                 END AS deadline
             ) d
             WHERE ((c.status IN ('claimed','running') AND
                       c.kind IN ('run_task','merge_run','design.generate','design.render'))
                    OR (c.kind='capture.chat' AND c.status IN ('queued','running')))
               AND d.deadline<=$1
               AND ($4::timestamptz IS NULL OR (d.deadline,c.id)>($4,$5))
             ORDER BY d.deadline,c.id LIMIT $6 FOR UPDATE OF c SKIP LOCKED",
        )
        .bind(now)
        .bind(self.config.lease_ttl)
        .bind(DEFAULT_LEASE_TTL)
        .bind(after.map(|p| p.0))
        .bind(after.map(|p| p.1))
        .bind(BATCH_SIZE)
        .fetch_all(tx.as_mut())
        .await?)
    }

    pub(super) async fn recover_leases(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<RecoveredCommand>, QueueError> {
        let mut after = None;
        let mut recovered = Vec::new();
        let mut rechecking = false;
        loop {
            let mut tx = self.pool.begin().await?;
            let batch = self.expired_batch(&mut tx, now, after).await?;
            let Some(&(deadline, id, _)) = batch.last() else {
                tx.commit().await?;
                return Ok(recovered);
            };
            let mut pending = Vec::new();
            let mut guards = Vec::new();
            // A lease can also depend on a busy reservation, parent goal,
            // artifact, earlier attempt or rebuild. Bound each lock wait in
            // this sweep only. PostgreSQL uses zero to disable the timeout.
            crate::queue::contention::limit_lock_wait(&mut tx).await?;
            for (_, id, kind) in batch {
                let mut lease = tx.begin().await?;
                match Box::pin(self.recover_one(
                    &mut lease,
                    id,
                    &kind,
                    self.config.current(now),
                    &mut guards,
                ))
                .await
                {
                    Ok(outcome) => {
                        lease.commit().await?;
                        if let Some(item) = outcome {
                            guards.extend(item.guard);
                            pending.push(item.outcome);
                        }
                    }
                    Err(QueueError::Database(error)) if lock_unavailable(&error) => {
                        // Preserve all state, including any receipt and budget.
                        // The next sweep starts from the beginning.
                        lease.rollback().await?;
                    }
                    Err(error) => return Err(error),
                }
            }
            // A later lease can wait after an earlier retry has written its
            // event. Discard the whole tentative batch, then reconcile once
            // at the new time, keeping the scan deadline and cursor fixed.
            if Guard::all_available(&guards, || self.config.current(now)).await? {
                tx.commit().await?;
                recovered.extend(pending);
            } else {
                tx.rollback().await?;
                if !rechecking {
                    rechecking = true;
                    continue;
                }
                // Repeated storage changes must not starve later projects.
                // These leases remain untouched for the next sweep.
            }
            rechecking = false;
            after = Some((deadline, id));
        }
    }

    async fn recover_one(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        command: Uuid,
        kind: &str,
        now: OffsetDateTime,
        guards: &mut Vec<Guard>,
    ) -> Result<Option<PendingRecovery<RecoveredCommand>>, QueueError> {
        let store = self.config.artifact_store.as_ref();
        match kind {
            "run_task" | "merge_run" => {
                let locked = lock_command_in_tx(tx, command, self.config.lease_ttl)
                    .await?
                    .ok_or(QueueError::CorruptRow("locked command"))?;
                let reason = if locked
                    .record
                    .lease_expires_at
                    .is_some_and(|expiry| expiry > now)
                {
                    FailureReason::LeaseLost
                } else {
                    FailureReason::LeaseExpired
                };
                return expire_command_in_tx(tx, store, &locked, reason, QueueActor::System, now)
                    .await;
            }
            "design.generate" => {
                guards.extend(
                    crate::design::generation::expire_generation_in_tx(tx, command, store, now)
                        .await?,
                );
            }
            "design.render" => {
                guards.extend(
                    crate::design::worker::expire_render_in_tx(tx, command, store, now).await?,
                );
            }
            "capture.chat" => {
                // Keep proof for late usage. Only a new user request may
                // start another potentially billable inference.
                sqlx::query(
                    "UPDATE worker_commands SET status='failed',finished_at=$2,updated_at=$2 WHERE id=$1",
                ).bind(command).bind(now).execute(tx.as_mut()).await?;
                sqlx::query(
                    "UPDATE budget_reservations SET status='released',released_reason='expired',
                       released_at=$2,updated_at=$2 WHERE capture_command_id=$1 AND status='active'",
                ).bind(command).bind(now).execute(tx.as_mut()).await?;
            }
            _ => return Err(QueueError::CorruptRow("expired command kind")),
        }
        Ok(None)
    }
}
