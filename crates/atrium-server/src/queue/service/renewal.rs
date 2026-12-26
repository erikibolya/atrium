//! A lease can only extend capacity already granted to the same run or
//! generation attempt. Render and merge do not start model calls.

use super::{
    CommandKind, CommandLeaseRow, Delivery, Kind, QueueError, cover_run_lease_in_tx, handoff,
    lock_task_in_tx,
};
use crate::artifacts::ArtifactStore;
use crate::budgets::{ai, gate::lock_project_budget_serialization_in_tx};
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) enum Funding<'a> {
    Run {
        task: Uuid,
        run: Uuid,
        phase: Option<&'a str>,
    },
    Generation(Uuid),
    Unmetered,
}

impl<'a> Funding<'a> {
    pub(super) async fn load(
        tx: &mut Transaction<'_, Postgres>,
        command: &CommandLeaseRow,
        phase: Option<&'a str>,
    ) -> Result<Self, QueueError> {
        Ok(match command.kind {
            Kind::Task(CommandKind::RunTask) => Self::Run {
                task: command.task_id.ok_or(QueueError::LeaseLost)?,
                run: command.run_id.ok_or(QueueError::LeaseLost)?,
                phase,
            },
            Kind::Generation => {
                Self::Generation(crate::design::generation::active_job(tx, command).await?)
            }
            Kind::Render => {
                crate::design::worker::active_job(tx, command).await?;
                Self::Unmetered
            }
            Kind::Task(CommandKind::MergeRun) => Self::Unmetered,
        })
    }

    /// Before either model phase check the proof that authorized this run.
    /// Heartbeat-only renewals do not launch a new model.
    pub(super) async fn check_evidence(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        command: &CommandLeaseRow,
        store: Option<&ArtifactStore>,
        delivery: Delivery<'_>,
    ) -> Result<handoff::Evidence, QueueError> {
        let Self::Run {
            task,
            run,
            phase: Some(_),
        } = self
        else {
            return Ok(handoff::Evidence::Eligible(None));
        };
        // A competing admission may release expired reservations before
        // reconciling task waits. Serialize before taking the task lock.
        lock_project_budget_serialization_in_tx(tx, command.project_id).await?;
        let task = lock_task_in_tx(tx, *task)
            .await?
            .ok_or(QueueError::LeaseLost)?;
        handoff::check(tx, store, &task, Some(*run), delivery.now()).await
    }

    pub(super) async fn hold(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        command: &CommandLeaseRow,
        now: OffsetDateTime,
    ) -> Result<Option<ai::ClaimHold>, QueueError> {
        Ok(match *self {
            Self::Run { task, run, phase } => {
                ai::run_phase_hold_in_tx(
                    tx,
                    command.project_id,
                    task,
                    run,
                    phase.unwrap_or("agent"),
                    now,
                )
                .await?
            }
            Self::Generation(job) => {
                ai::design_claim_hold_in_tx(tx, command.project_id, job, command.id, now).await?
            }
            Self::Unmetered => Some(ai::ClaimHold { expires_at: None }),
        })
    }

    pub(super) async fn cover(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        command: &CommandLeaseRow,
        expires_at: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<(), QueueError> {
        match *self {
            Self::Run { task, run, phase } => {
                cover_run_lease_in_tx(
                    tx,
                    command.project_id,
                    task,
                    run,
                    phase.unwrap_or("agent"),
                    expires_at,
                    now,
                )
                .await?;
            }
            Self::Generation(job) => {
                ai::extend_design_generation_reservation_for_lease_in_tx(
                    tx,
                    command.project_id,
                    job,
                    command.id,
                    expires_at,
                    now,
                )
                .await?;
            }
            Self::Unmetered => {}
        }
        Ok(())
    }
}
