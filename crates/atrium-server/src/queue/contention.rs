//! A busy project must not prevent unrelated work in a shared queue.
use super::QueueError;
use super::error::lock_unavailable;
use sqlx::{Acquire, Postgres, Transaction};

/// Bound indirect lock waits, including foreign keys. PostgreSQL uses zero
/// to disable the timeout. The setting expires with this transaction.
pub(crate) async fn limit_lock_wait(tx: &mut Transaction<'_, Postgres>) -> Result<(), QueueError> {
    sqlx::query("SET LOCAL lock_timeout = '1ms'")
        .execute(tx.as_mut())
        .await?;
    Ok(())
}

/// Keep all writes for one candidate together, including derived records
/// such as reservations, holds, and audit events. The outer transaction
/// still owns the tick or the worker receipt.
pub(crate) struct Candidate<'a> {
    pub tx: Transaction<'a, Postgres>,
    previous_timeout: String,
}

impl<'a> Candidate<'a> {
    pub async fn begin(parent: &'a mut Transaction<'_, Postgres>) -> Result<Self, QueueError> {
        let mut tx = parent.begin().await?;
        let previous_timeout = sqlx::query_scalar("SHOW lock_timeout")
            .fetch_one(tx.as_mut())
            .await?;
        limit_lock_wait(&mut tx).await?;
        Ok(Self {
            tx,
            previous_timeout,
        })
    }

    /// Only PostgreSQL lock contention may defer work. ROLLBACK TO also
    /// restores the previous lock timeout; RELEASE keeps SET LOCAL changes.
    pub async fn finish<T>(
        mut self,
        result: Result<T, QueueError>,
    ) -> Result<Option<T>, QueueError> {
        match result {
            Ok(value) => {
                sqlx::query("SELECT set_config('lock_timeout', $1, true)")
                    .bind(self.previous_timeout)
                    .execute(self.tx.as_mut())
                    .await?;
                self.tx.commit().await?;
                Ok(Some(value))
            }
            Err(QueueError::Database(error)) if lock_unavailable(&error) => {
                self.tx.rollback().await?;
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}
