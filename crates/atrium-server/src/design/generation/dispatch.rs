//! Bounded traversal of the two queues within a serialized supervisor tick.
//! Read only ordering keys and scope ids. Admission rechecks every gate under
//! lock, so the cursor can safely outlive a cancellation, deletion or restart.
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::queue::QueueError;

// A lost pointer can hide a queued command. Let claim quarantine that
// command. Legitimate pre-claim expiry frees its key for a new dispatch.
pub(super) const PENDING: &str = "((j.state='queued' AND j.command_id IS NULL
    AND NOT EXISTS (SELECT FROM worker_commands c WHERE c.status='queued'
        AND c.kind='design.generate' AND c.project_id=j.project_id
        AND c.idempotency_key='design.generate:'||j.id::text||':attempt:'||(j.attempt::bigint+1)::text))
    OR (j.state='failed' AND j.retryable AND j.failure_class='infrastructure'
        AND j.infrastructure_attempts < $1))";

// Inspect at most two batches of ids per queue, with one lookahead key.
const SCAN_LIMIT: usize = 100;
type Candidate = (OffsetDateTime, Uuid, Uuid, Option<Uuid>);
type Position = (OffsetDateTime, Uuid, OffsetDateTime, Uuid);

pub(super) struct Page {
    selected: bool,
    position: Option<Position>,
    rows: Vec<Candidate>,
    examined: usize,
}

impl Page {
    pub(super) async fn load(
        tx: &mut Transaction<'_, Postgres>,
        selected: bool,
        max_attempts: i32,
        now: OffsetDateTime,
    ) -> Result<Self, QueueError> {
        let mut position: Option<Position> = sqlx::query_as(
            "SELECT after_created_at,after_id,through_created_at,through_id
             FROM design_dispatch_cursors WHERE selected=$1",
        )
        .bind(selected)
        .fetch_optional(tx.as_mut())
        .await?;
        let query = format!(
            "SELECT j.created_at,j.id,j.project_id,j.task_id FROM design_generation_jobs j
             JOIN projects p ON p.id=j.project_id AND p.status='active' AND p.deleted_at IS NULL
             LEFT JOIN project_loops pl ON pl.project_id=j.project_id
             WHERE {PENDING}
               AND (j.created_at,j.id) > (coalesce($3::timestamptz,'-infinity'),$4::uuid)
               AND (j.created_at,j.id) <= (coalesce($5::timestamptz,'infinity'),$6::uuid)
               AND (pl.only_generation_job_id IS NOT NULL)=$7
               AND (pl.project_id IS NULL OR (pl.state='active' AND pl.only_task_id IS NULL
                    AND (pl.deadline_at IS NULL OR pl.deadline_at>$2)
                    AND (pl.only_generation_job_id IS NULL OR (pl.only_generation_job_id=j.id
                      AND pl.generation_attempts_used=j.attempt AND j.state='queued'
                      AND pl.deadline_at IS NOT NULL))))
               AND NOT EXISTS (SELECT FROM project_schedules ps WHERE ps.project_id=j.project_id
                    AND ps.enabled AND NOT atrium_schedule_open(ps.timezone,ps.windows,ps.manual_override_until,$2))
             ORDER BY j.created_at,j.id LIMIT $8",
        );
        let rows = loop {
            let rows = sqlx::query_as(sqlx::AssertSqlSafe(query.as_str()))
                .bind(max_attempts)
                .bind(now)
                .bind(position.map(|p| p.0))
                .bind(position.map(|p| p.1))
                .bind(position.map(|p| p.2))
                .bind(position.map(|p| p.3))
                .bind(selected)
                .bind(i64::try_from(SCAN_LIMIT + 1).unwrap_or(i64::MAX))
                .fetch_all(tx.as_mut())
                .await?;
            if !rows.is_empty() || position.is_none() {
                break rows;
            }
            // The entire tail was removed, paused or dispatched elsewhere.
            // Wrap immediately so an available preview can start this tick.
            clear(tx, selected).await?;
            position = None;
        };
        Ok(Self {
            selected,
            position,
            rows,
            examined: 0,
        })
    }

    pub(super) fn next(&mut self) -> Option<(Uuid, Uuid, Option<Uuid>)> {
        if self.examined >= SCAN_LIMIT {
            return None;
        }
        let &(_, id, project, task) = self.rows.get(self.examined)?;
        self.examined += 1;
        Some((id, project, task))
    }

    /// Persist the last examined key, including waits and busy rows. The
    /// supervisor already holds its advisory lock. No write for short queues.
    pub(super) async fn finish(
        self,
        tx: &mut Transaction<'_, Postgres>,
        max_attempts: i32,
    ) -> Result<(), QueueError> {
        if self.examined == self.rows.len() {
            if self.position.is_some() {
                clear(tx, self.selected).await?;
            }
            return Ok(());
        }
        let (after, id, ..) = self.rows[self.examined - 1];
        let (through, last_id) = if let Some((_, _, through, last)) = self.position {
            (through, last)
        } else {
            // Freeze an upper bound once per pass. The lookahead key is a
            // safe lower bound if the last pending job just disappeared.
            let (time, last, ..) = self.rows[self.examined];
            let end: Option<(OffsetDateTime, Uuid)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT created_at,id FROM design_generation_jobs j WHERE {PENDING}
                 ORDER BY created_at DESC,id DESC LIMIT 1",
            )))
            .bind(max_attempts)
            .fetch_optional(tx.as_mut())
            .await?;
            end.unwrap_or((time, last)).max((time, last))
        };
        sqlx::query(
            "INSERT INTO design_dispatch_cursors(selected,after_created_at,after_id,through_created_at,through_id)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT(selected) DO UPDATE SET
               after_created_at=excluded.after_created_at,after_id=excluded.after_id",
        )
        .bind(self.selected)
        .bind(after)
        .bind(id)
        .bind(through)
        .bind(last_id)
        .execute(tx.as_mut())
        .await?;
        Ok(())
    }
}

async fn clear(tx: &mut Transaction<'_, Postgres>, selected: bool) -> Result<(), QueueError> {
    sqlx::query("DELETE FROM design_dispatch_cursors WHERE selected=$1")
        .bind(selected)
        .execute(tx.as_mut())
        .await?;
    Ok(())
}
