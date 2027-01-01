//! Shared lease proof for task, merge and Design deliveries. Capture has a
//! separate private protocol and cannot use any of these endpoints.

use super::{CommandCompletionStatus, CommandKind, CommandStatus, CompletionOutcome, QueueError};
use crate::auth::verify_hashed_secret;
use crate::tokens::grant::{Check, Credential};
use crate::tokens::scopes_satisfy_any;
use serde_json::Value;
use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

pub(crate) const EVENT_SCOPES: &[&str] = &["worker:events", "worker:event"];
pub(crate) const UPLOAD_SCOPES: &[&str] = &["worker:execute", "worker:result"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Task(CommandKind),
    Generation,
    Render,
}

impl Kind {
    pub(crate) fn parse(text: &str) -> Result<Self, QueueError> {
        match text {
            "design.generate" => Ok(Self::Generation),
            "design.render" => Ok(Self::Render),
            _ => CommandKind::parse(text)
                .map(Self::Task)
                .ok_or(QueueError::LeaseLost),
        }
    }
}

/// The service API uses a fixed evaluation time and accepts task commands
/// only. HTTP requests carry the precise credential and kind checked on entry.
#[derive(Clone, Copy)]
pub(crate) enum Delivery<'a> {
    Internal(OffsetDateTime),
    Worker(&'a Credential, Kind),
}

impl Delivery<'_> {
    pub(crate) fn now(self) -> OffsetDateTime {
        match self {
            Self::Internal(now) => now,
            Self::Worker(credential, _) => credential.now(),
        }
    }
}

/// Preserve the original deadline and credential through any tentative
/// renewal or completion. Reading the updated row would validate our own write.
pub(crate) struct CommandLeaseRow {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) task_id: Option<Uuid>,
    pub(crate) run_id: Option<Uuid>,
    pub(crate) kind: Kind,
    pub(crate) status: CommandStatus,
    pub(crate) worker_id: Option<Uuid>,
    pub(crate) lease_id: Option<Uuid>,
    pub(crate) deadline: Option<OffsetDateTime>,
    task_policy_allows_delivery: bool,
    lease_token_hash: Option<String>,
    pub(crate) attempt: u32,
    result: Option<Value>,
    finished_at: Option<OffsetDateTime>,
    pub(crate) idempotency_key: String,
    pub(crate) payload_text: String,
}

impl CommandLeaseRow {
    pub(crate) async fn lock(
        conn: &mut PgConnection,
        id: Uuid,
        ttl: Duration,
    ) -> Result<Self, QueueError> {
        let row = sqlx::query(
            "SELECT id, project_id, task_id, run_id, kind, status, worker_id, lease_id,
                    command_lease_deadline(lease_expires_at,lease_renewed_at,$2) AS deadline,
                    lease_token_hash, attempt, result, finished_at, idempotency_key,
                    CASE WHEN kind IN ('run_task','merge_run') THEN (
                        SELECT t.kind FROM tasks t WHERE t.id=worker_commands.task_id
                            AND t.project_id=worker_commands.project_id
                    ) END AS task_kind,
                    CASE WHEN kind IN ('design.generate','design.render') THEN payload::text
                         ELSE '' END AS payload
               FROM worker_commands WHERE id=$1 FOR UPDATE",
        )
        .bind(id)
        .bind(ttl)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(QueueError::LeaseLost)?;
        // Check already-issued leases too. The eligibility check only affects
        // active work; keep terminal receipts and late usage available.
        let kind = Kind::parse(row.try_get("kind")?)?;
        let task_id = row.try_get("task_id")?;
        let task_kind = row
            .try_get::<Option<&str>, _>("task_kind")?
            .and_then(super::model::parse_task_kind);
        let task_policy_allows_delivery = match (kind, task_kind, task_id) {
            (Kind::Task(CommandKind::MergeRun), task, _) => {
                task.is_some_and(atrium_core::TaskKind::automerge_permitted)
            }
            (
                Kind::Task(CommandKind::RunTask),
                Some(atrium_core::TaskKind::DesignStudy),
                Some(task),
            ) => !super::tx::design_has_study(conn, task).await?,
            (Kind::Task(CommandKind::RunTask), task, _) => task.is_some(),
            _ => true,
        };
        Ok(Self {
            id,
            task_policy_allows_delivery,
            project_id: row.try_get("project_id")?,
            task_id,
            run_id: row.try_get("run_id")?,
            kind,
            status: CommandStatus::parse(row.try_get("status")?)
                .ok_or(QueueError::CorruptRow("command status"))?,
            worker_id: row.try_get("worker_id")?,
            lease_id: row.try_get("lease_id")?,
            deadline: row.try_get("deadline")?,
            lease_token_hash: row.try_get("lease_token_hash")?,
            attempt: u32::try_from(row.try_get::<i32, _>("attempt")?)
                .map_err(|_| QueueError::CorruptRow("command attempt"))?,
            result: row.try_get("result")?,
            finished_at: row.try_get("finished_at")?,
            idempotency_key: row.try_get("idempotency_key")?,
            payload_text: row.try_get("payload")?,
        })
    }

    pub(crate) fn prove(&self, worker: Uuid, lease: Uuid, token: &str) -> Result<(), QueueError> {
        if self.worker_id != Some(worker)
            || self.lease_id != Some(lease)
            || token.trim().is_empty()
            || !self
                .lease_token_hash
                .as_deref()
                .is_some_and(|hash| verify_hashed_secret(token, hash))
        {
            return Err(QueueError::LeaseLost);
        }
        Ok(())
    }

    pub(crate) fn active(&self, now: OffsetDateTime) -> bool {
        self.task_policy_allows_delivery
            && self.status.is_active()
            && self.deadline.is_some_and(|end| end > now)
    }

    /// Design retries always allocate a fresh command. An already issued
    /// command cannot supply a second lease or advance the job's counter.
    pub(crate) fn matches_design_attempt(&self, attempt: u32) -> bool {
        self.run_id.is_none()
            && if self.status == CommandStatus::Queued {
                self.attempt == 0
                    && self.worker_id.is_none()
                    && self.lease_id.is_none()
                    && self.lease_token_hash.is_none()
                    && self.result.is_none()
            } else {
                self.status.is_active() && attempt != 0 && self.attempt == attempt
            }
    }

    pub(crate) async fn check_registration(
        &self,
        conn: &mut PgConnection,
    ) -> Result<(), QueueError> {
        let current: Option<bool> =
            sqlx::query_scalar("SELECT revoked_at IS NULL FROM workers WHERE id=$1")
                .bind(self.worker_id)
                .fetch_optional(conn)
                .await?;
        match current {
            Some(true) => Ok(()),
            Some(false) => Err(QueueError::WorkerRevoked),
            None => Err(QueueError::LeaseLost),
        }
    }

    /// Uploads and telemetry have no late accounting path.
    pub(crate) async fn authorize_active(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        credential: &Credential,
        needed: &[&str],
        check: Check,
    ) -> Result<OffsetDateTime, QueueError> {
        let now = self
            .authorize(tx, Delivery::Worker(credential, self.kind), needed, check)
            .await?;
        if !self.active(now) {
            return Err(QueueError::LeaseLost);
        }
        Ok(now)
    }

    pub(crate) async fn authorize(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        delivery: Delivery<'_>,
        needed: &[&str],
        check: Check,
    ) -> Result<OffsetDateTime, QueueError> {
        match delivery {
            Delivery::Internal(_) if !matches!(self.kind, Kind::Task(_)) => {
                return Err(QueueError::LeaseLost);
            }
            Delivery::Internal(_) => {}
            Delivery::Worker(credential, expected) => {
                if self.kind != expected
                    || self.worker_id != Some(credential.worker)
                    || !credential
                        .permits_assignment(tx.as_mut(), self.id, check)
                        .await?
                {
                    return Err(QueueError::LeaseLost);
                }
                let scopes = credential
                    .scopes(tx.as_mut(), self.project_id, check)
                    .await?;
                if !scopes_satisfy_any(&scopes, needed) {
                    return Err(QueueError::LeaseLost);
                }
            }
        }
        Ok(delivery.now())
    }

    /// Only a server cancellation or server recovery may receive late
    /// accounting. A worker's own failure is an ordinary immutable receipt,
    /// even if the worker reported a timeout or cancellation.
    pub(crate) fn accepts_late_usage(&self, now: OffsetDateTime) -> bool {
        match self.status {
            CommandStatus::Running | CommandStatus::Claimed => {
                self.deadline.is_some_and(|end| end <= now)
            }
            CommandStatus::Cancelled => self.result.is_none(),
            CommandStatus::Failed => self.result.as_ref().is_some_and(|result| match self.kind {
                Kind::Task(CommandKind::RunTask) => {
                    result.get("lease_id").is_none()
                        && matches!(
                            result["failure_reason"].as_str(),
                            Some("lease_lost" | "lease_expired")
                        )
                }
                Kind::Generation => result["server_recovered"] == true,
                _ => false,
            }),
            _ => false,
        }
    }

    pub(crate) async fn replay(
        self,
        conn: &mut PgConnection,
        submitted: Value,
        now: OffsetDateTime,
    ) -> Result<CompletionOutcome, QueueError> {
        if !self.status.is_terminal() {
            return Err(QueueError::LeaseLost);
        }
        let stored_result = self.result.ok_or(QueueError::LeaseLost)?;
        // The command is still locked and ownership has been checked.
        // Compare the actual persisted decimals, including scale. Reading
        // jsonb into a Value first can turn 1e17 into a different JSON type
        // or round a large decimal, while jsonb equality equates 1 and 1.0.
        let matches: bool = sqlx::query_scalar(
            r#"SELECT result::text COLLATE "C" = $2::jsonb::text
               FROM worker_commands WHERE id=$1"#,
        )
        .bind(self.id)
        .bind(&submitted)
        .fetch_one(conn)
        .await?;
        if !matches {
            return Err(QueueError::Conflict(
                "Command result conflicts with the stored terminal result.",
            ));
        }
        let status = stored_result["status"]
            .as_str()
            .and_then(CommandCompletionStatus::parse)
            .ok_or(QueueError::CorruptRow("command result status"))?;
        Ok(CompletionOutcome {
            command_id: self.id,
            status,
            recorded_at: self.finished_at.unwrap_or(now),
            run_id: self.run_id,
            replayed: true,
            // Return the same normalized representation as on first delivery.
            stored_result: submitted,
        })
    }

    /// Renewals, events and artifact uploads continue work under the current
    /// job. Historical billing and terminal receipt replay are separate paths.
    pub(crate) async fn design_job(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<Option<Uuid>, QueueError> {
        match self.kind {
            Kind::Task(_) => Ok(None),
            Kind::Generation => crate::design::generation::active_job(tx, self)
                .await
                .map(Some),
            Kind::Render => crate::design::worker::active_job(tx, self).await.map(Some),
        }
    }

    pub(crate) async fn event_resource(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<(&'static str, String), QueueError> {
        let (kind, id) = match self.kind {
            Kind::Task(_) => ("run", self.run_id),
            Kind::Generation => ("design_generation_job", self.design_job(tx).await?),
            Kind::Render => ("design_render_job", self.design_job(tx).await?),
        };
        Ok(match id {
            Some(id) => (kind, id.to_string()),
            None => ("worker_command", self.id.to_string()),
        })
    }
}
