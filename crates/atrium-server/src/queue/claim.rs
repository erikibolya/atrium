//! A claim may need several transactions. Keep the exclusion list local to
//! one worker request: a temporarily busy command keeps its priority, budget
//! and attempt number for the next request.

use super::error::lock_unavailable;
use super::{ClaimedCommand, QueueConfig, QueueError};
use crate::tokens::grant::{Check, Credential, capture_execution};
use crate::tokens::scopes_satisfy;
use serde_json::Value;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

/// Only prompt preparation sees the verified Capture excerpts. The raw
/// queue result carries neither the excerpts nor the artifact store.
pub(crate) struct ClaimInputs<'a> {
    pub claim: ClaimedCommand,
    pub teams: Option<&'a [Uuid]>,
    pub evidence: &'a super::evidence::Evidence,
}

/// Prepare the value the caller will receive before publishing the lease.
/// The HTTP implementation also records the exact prompts for both roles.
#[async_trait::async_trait]
pub(crate) trait PrepareClaim: Sync {
    type Output: Send;
    async fn prepare(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        inputs: ClaimInputs<'_>,
    ) -> Result<Self::Output, QueueError>;
}

pub(super) struct RawClaim;

#[async_trait::async_trait]
impl PrepareClaim for RawClaim {
    type Output = ClaimedCommand;
    async fn prepare(
        &self,
        _: &mut Transaction<'_, Postgres>,
        inputs: ClaimInputs<'_>,
    ) -> Result<ClaimedCommand, QueueError> {
        Ok(inputs.claim)
    }
}

/// All queues compete for the same worker slots. Read capabilities and
/// operating state under the capacity lock, then count leases in a separate
/// statement so a concurrent claim that just committed is visible.
pub(crate) struct WorkerSlot {
    pub(crate) name: String,
    pub(crate) capabilities: Value,
    pub(crate) stale_build: bool,
    heartbeat_until: OffsetDateTime,
}

impl WorkerSlot {
    pub(crate) async fn lock(
        tx: &mut Transaction<'_, Postgres>,
        id: Uuid,
        now: OffsetDateTime,
        config: &QueueConfig,
    ) -> Result<Option<Self>, QueueError> {
        let row = sqlx::query(
            "SELECT name, capabilities, capacity_slots, capacity_override, revoked_at,
                    stale_build, status, last_heartbeat_at FROM workers WHERE id=$1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::NotFound("worker"))?;
        if row
            .try_get::<Option<OffsetDateTime>, _>("revoked_at")?
            .is_some()
        {
            return Err(QueueError::WorkerRevoked);
        }
        // Recovery skips busy workers. A row can still say 'idle' even when
        // its heartbeat is too old, or the heartbeat can expire during IO.
        let Some(heartbeat) = row.try_get::<Option<OffsetDateTime>, _>("last_heartbeat_at")? else {
            return Ok(None);
        };
        let heartbeat_until = heartbeat.saturating_add(config.worker_offline_after);
        let capacity = super::effective_capacity_limit(
            u32::try_from(row.try_get::<i32, _>("capacity_slots")?).unwrap_or(0),
            row.try_get::<Option<i32>, _>("capacity_override")?
                .and_then(|value| u32::try_from(value).ok()),
        );
        if now >= heartbeat_until
            || capacity == 0
            || !matches!(
                row.try_get::<&str, _>("status")?,
                "idle" | "busy" | "degraded"
            )
        {
            return Ok(None);
        }
        // Scheduling an update takes the same worker lock. A separate read
        // sees a job committed while this claim waited for the worker.
        let available: bool = sqlx::query_scalar(
            "SELECT count(*) < $5 AND NOT EXISTS(SELECT FROM active_worker_updates WHERE worker_id=$1)
              FROM worker_commands
              WHERE worker_id=$1 AND status IN ('claimed','running')
                AND command_lease_deadline(lease_expires_at,lease_renewed_at,
                    CASE WHEN kind='capture.chat' THEN $4::interval ELSE $3::interval END)>$2",
        )
        .bind(id)
        .bind(now)
        .bind(config.lease_ttl)
        .bind(super::DEFAULT_LEASE_TTL)
        .bind(i64::from(capacity))
        .fetch_one(tx.as_mut())
        .await?;
        if !available {
            return Ok(None);
        }
        Ok(Some(Self {
            name: row.try_get("name")?,
            capabilities: row.try_get("capabilities")?,
            stale_build: row.try_get("stale_build")?,
            heartbeat_until,
        }))
    }

    pub(crate) fn supports(&self, kind: &str) -> bool {
        self.capabilities
            .get("command_kinds")
            .and_then(Value::as_array)
            .is_none_or(|kinds| {
                kinds.is_empty() || kinds.iter().any(|value| value.as_str() == Some(kind))
            })
    }
}

/// Scope of the loop permission to recheck immediately before a claim commits.
/// A task link on a Design job never grants the worker a task-only permission.
#[derive(Clone, Copy)]
pub(crate) enum ClaimTarget {
    Task(Option<Uuid>),
    Generation { job: Uuid, prior_attempt: u32 },
    Render,
    Capture,
}

impl ClaimTarget {
    pub(crate) async fn authorized(
        self,
        tx: &mut Transaction<'_, Postgres>,
        credential: &Credential,
        project: Uuid,
        check: Check,
    ) -> Result<bool, QueueError> {
        if !matches!(self, Self::Task(_)) && !credential.project_wide() {
            return Ok(false);
        }
        let scopes = credential.scopes(tx.as_mut(), project, check).await?;
        Ok(match self {
            Self::Capture => capture_execution(&scopes),
            _ => scopes_satisfy(&scopes, "worker:claim"),
        })
    }

    /// Keep all tentative writes (including attempts, receipts, and events)
    /// invisible until the grant, original funding window, loop and deploy
    /// state agree. Internal queue callers supply a fixed evaluation time.
    pub(crate) async fn permitted(
        self,
        tx: &mut Transaction<'_, Postgres>,
        slot: &WorkerSlot,
        credential: Option<&Credential>,
        project: Uuid,
        issued_at: OffsetDateTime,
        valid_until: OffsetDateTime,
    ) -> Result<bool, QueueError> {
        if let Some(credential) = credential
            && !self
                .authorized(tx, credential, project, Check::Claim)
                .await?
        {
            return Ok(false);
        }
        let valid_until = valid_until.min(slot.heartbeat_until);
        let current = || credential.map_or(issued_at, Credential::now);
        let valid = |time: OffsetDateTime| time < valid_until && time.date() == issued_at.date();
        let now = current();
        if !valid(now) {
            return Ok(false);
        }
        let active = match self {
            Self::Generation { job, prior_attempt } => {
                super::tx::loop_permits_generation_in_tx(tx, project, job, prior_attempt, now)
                    .await?
            }
            Self::Task(task) => super::tx::loop_permits_claim_in_tx(tx, project, task, now).await?,
            Self::Render | Self::Capture => {
                super::tx::loop_permits_claim_in_tx(tx, project, None, now).await?
            }
        };
        Ok(active && deploy_permits_dispatch(tx).await? && valid(current()))
    }
}

/// Close the gap between the initial drain check and publishing a new
/// lease. A deploy must see the lease or the claim must yield to the deploy.
/// The supervisor locks the singleton before projects; never wait for it.
pub(crate) async fn deploy_permits_dispatch(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar(
        "SELECT NOT deploy_draining FROM supervisor_state WHERE id=1 FOR SHARE SKIP LOCKED",
    )
    .fetch_optional(tx.as_mut())
    .await?
    .unwrap_or(false))
}

pub(crate) enum ClaimAttempt<T> {
    Claimed(Box<T>),
    Stale,
    Empty,
}

pub(crate) struct ClaimScan {
    shared: bool,
    examined: Vec<Uuid>,
}

impl ClaimScan {
    /// Each attempt owns its transaction, including the worker capacity lock.
    /// Failed transactions roll back before we issue a lease for another job.
    pub(crate) async fn run<T, F>(
        projects: &[Uuid],
        mut once: impl FnMut(Self) -> F,
    ) -> Result<Option<T>, QueueError>
    where
        F: Future<Output = (Self, Result<ClaimAttempt<T>, QueueError>)>,
    {
        let mut scan = Self {
            shared: projects.len() > 1,
            examined: Vec::new(),
        };
        for _ in 0..10_000 {
            let before = scan.examined.len();
            // Evidence, model lookup and budget checks can make the admission
            // future too large for a small worker thread stack.
            let result;
            (scan, result) = Box::pin(once(scan)).await;
            match result {
                Ok(ClaimAttempt::Claimed(claim)) => return Ok(Some(*claim)),
                Ok(ClaimAttempt::Empty) => return Ok(None),
                Ok(ClaimAttempt::Stale) => {}
                Err(QueueError::Database(error))
                    if scan.shared && scan.examined.len() > before && lock_unavailable(&error) => {}
                Err(error) => return Err(error),
            }
        }
        Err(QueueError::Internal("claim loop exceeded bound"))
    }

    pub(crate) fn examined(&self) -> &[Uuid] {
        &self.examined
    }

    /// Apply the timeout after choosing a command. An occupied evidence or
    /// reservation row can then defer this candidate without losing its place.
    pub(crate) async fn selected(
        &mut self,
        tx: &mut Transaction<'_, Postgres>,
        command: Uuid,
    ) -> Result<(), QueueError> {
        self.examined.push(command);
        if self.shared {
            super::contention::limit_lock_wait(tx).await?;
        }
        Ok(())
    }
}
