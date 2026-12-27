//! Signed platform update job orchestration and drain/update desired-state service (P3-09).
//!
//! Admin/ops scheduling creates `worker_update_jobs` rows with typed states
//! `requested -> verified -> draining -> installed -> restarted` (or `failed`), one active job per
//! worker enforced by a partial unique index. Workers claim their pending job with the bound agent
//! token (`worker:update` scope), verify the signed manifest locally, drain active leases, install
//! atomically and report each typed transition idempotently. Events/audit are written in the same
//! transaction as every state transition.
//!
//! The [`UpdateJobService::heartbeat_state`] method exposes the desired-state/cancellation
//! decision for P3-01/P2-02 heartbeat wiring using an explicit clock.

use atrium_contracts::ids::WorkerId;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    DesiredStateInput, ScheduleUpdateRequest, ScheduleUpdateResponse, SignedUpdateManifest,
    UpdateJobStatus, UpdateJobView, WorkerUpdateJobDispatch, WorkerUpdateStateReport,
    canonical_manifest_bytes, idempotency_key_issue, resolve_desired_state,
    update_job_idempotency_key,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use atrium_contracts::worker::{WorkerDesiredState, WorkerRestartPolicy};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::api::http::timestamp_from_datetime;
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{QueueActor, WorkerStatus};
use crate::tokens::grant::Credential;
use crate::updates::error::UpdateError;

mod receipt;

const UPDATE_JOB_COLUMNS: &str = concat!(
    "id, worker_id, status, target_version, expected_commit, artifact_url, sha256, signature, ",
    "signing_key_id, manifest, manifest_hash, restart_policy, drain_timeout_ms, attempt, ",
    "idempotency_key, requested_by, installed_version, drained, restart_scheduled, ",
    "last_error_code, last_error_message, claimed_at, draining_started_at, drain_deadline_at, ",
    "installed_at, restarted_at, finished_at, created_at, updated_at"
);

/// Event emitted when an update job is scheduled.
pub const EVENT_UPDATE_REQUESTED: &str = "worker.update_requested";
/// Event emitted when a worker verified a signed update manifest.
pub const EVENT_UPDATE_VERIFIED: &str = "worker.update_verified";
/// Event emitted when a worker starts draining active leases.
pub const EVENT_UPDATE_DRAINING: &str = "worker.update_draining";
/// Event emitted when a worker installed/swapped the update bundle.
pub const EVENT_UPDATE_INSTALLED: &str = "worker.update_installed";
/// Event emitted when a worker requested restart into the new build.
pub const EVENT_UPDATE_RESTARTED: &str = "worker.update_restarted";
/// Event emitted when an update job failed.
pub const EVENT_UPDATE_FAILED: &str = "worker.update_failed";

/// Scope key for admin update scheduling idempotency caching.
pub const SCHEDULE_IDEMPOTENCY_SCOPE: &str = "ops.updates.schedule";

#[derive(Debug, Clone)]
struct UpdateJobRow {
    id: Uuid,
    worker_id: Uuid,
    status: UpdateJobStatus,
    target_version: String,
    expected_commit: String,
    artifact_url: String,
    sha256: String,
    signature: String,
    signing_key_id: String,
    manifest: UpdateManifestRow,
    manifest_hash: String,
    restart_policy: String,
    drain_timeout_ms: u64,
    attempt: u32,
    requested_by: Option<Uuid>,
    installed_version: Option<String>,
    drained: Option<bool>,
    restart_scheduled: Option<bool>,
    last_error_code: Option<String>,
    last_error_message: Option<String>,
    draining_started_at: Option<OffsetDateTime>,
    drain_deadline_at: Option<OffsetDateTime>,
    installed_at: Option<OffsetDateTime>,
    restarted_at: Option<OffsetDateTime>,
    finished_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

type UpdateManifestRow = atrium_contracts::updates::UpdateManifest;

impl UpdateJobRow {
    fn matches_request(&self, worker: Uuid, signed: &SignedUpdateManifest, hash: &str) -> bool {
        self.worker_id == worker
            && self.manifest_hash == hash
            && self.manifest == signed.manifest
            && self.signature == signed.signature
            && self.signing_key_id == signed.signing_key_id
    }

    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, UpdateError> {
        let status_raw: String = row.try_get("status")?;
        let status =
            UpdateJobStatus::parse(&status_raw).ok_or(UpdateError::Internal("update_status"))?;
        let manifest: Json<UpdateManifestRow> = row.try_get("manifest")?;
        Ok(Self {
            id: row.try_get("id")?,
            worker_id: row.try_get("worker_id")?,
            status,
            target_version: row.try_get("target_version")?,
            expected_commit: row.try_get("expected_commit")?,
            artifact_url: row.try_get("artifact_url")?,
            sha256: row.try_get("sha256")?,
            signature: row.try_get("signature")?,
            signing_key_id: row.try_get("signing_key_id")?,
            manifest: manifest.0,
            manifest_hash: row.try_get("manifest_hash")?,
            restart_policy: row.try_get("restart_policy")?,
            drain_timeout_ms: u64::try_from(row.try_get::<i64, _>("drain_timeout_ms")?)
                .map_err(|_| UpdateError::Internal("update_drain_timeout"))?,
            attempt: u32::try_from(row.try_get::<i32, _>("attempt")?)
                .map_err(|_| UpdateError::Internal("update_attempt"))?,
            requested_by: row.try_get("requested_by")?,
            installed_version: row.try_get("installed_version")?,
            drained: row.try_get("drained")?,
            restart_scheduled: row.try_get("restart_scheduled")?,
            last_error_code: row.try_get("last_error_code")?,
            last_error_message: row.try_get("last_error_message")?,
            draining_started_at: row.try_get("draining_started_at")?,
            drain_deadline_at: row.try_get("drain_deadline_at")?,
            installed_at: row.try_get("installed_at")?,
            restarted_at: row.try_get("restarted_at")?,
            finished_at: row.try_get("finished_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }

    fn to_view(&self) -> Result<UpdateJobView, UpdateError> {
        let sha256 = atrium_contracts::ids::Sha256Hash::parse(&self.sha256)
            .map_err(|_| UpdateError::Internal("update_sha256"))?;
        Ok(UpdateJobView {
            job_id: self.id.to_string(),
            worker_id: WorkerId::from_uuid(self.worker_id),
            status: self.status,
            target_version: self.target_version.clone(),
            expected_commit: self.expected_commit.clone(),
            artifact_url: self.artifact_url.clone(),
            sha256,
            signing_key_id: self.signing_key_id.clone(),
            restart_policy: WorkerRestartPolicy::DrainThenRestart,
            drain_timeout_ms: self.drain_timeout_ms,
            attempt: self.attempt,
            manifest: self.manifest.clone(),
            requested_by: self.requested_by.map(|id| id.to_string()),
            installed_version: self.installed_version.clone(),
            drained: self.drained,
            restart_scheduled: self.restart_scheduled,
            last_error_code: self.last_error_code.clone(),
            last_error_message: self.last_error_message.clone(),
            drain_deadline_at: self
                .drain_deadline_at
                .map(timestamp_from_datetime)
                .transpose()?,
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
            finished_at: self.finished_at.map(timestamp_from_datetime).transpose()?,
        })
    }

    fn to_dispatch(&self) -> Result<WorkerUpdateJobDispatch, UpdateError> {
        let payload = self
            .manifest
            .to_update_command_payload(&self.signature)
            .map_err(|_| UpdateError::Internal("update_payload_manifest"))?;
        Ok(WorkerUpdateJobDispatch {
            job_id: self.id.to_string(),
            status: self.status,
            attempt: self.attempt,
            payload,
            signed_manifest: SignedUpdateManifest {
                signing_key_id: self.signing_key_id.clone(),
                signature: self.signature.clone(),
                manifest: self.manifest.clone(),
            },
        })
    }
}

/// Desired-state decision returned to heartbeat wiring (P3-01/P2-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeartbeatStateDecision {
    /// Desired state (`run`, `pause`, `drain`, `update`).
    pub desired_state: WorkerDesiredState,
    /// Active update job id when one exists.
    pub active_update_job_id: Option<Uuid>,
    /// Drain deadline while draining.
    pub drain_deadline_at: Option<OffsetDateTime>,
    /// Active command ids that should be cancelled after the drain deadline elapsed.
    pub cancel_requested: Vec<Uuid>,
}

/// Outcome of admin update scheduling with optional idempotency replay.
#[derive(Debug, Clone)]
pub struct ScheduleUpdateOutcome {
    /// Response payload.
    pub response: ScheduleUpdateResponse,
    /// True when the stored idempotent response was replayed.
    pub replayed: bool,
}

/// PostgreSQL-backed signed update job service.
#[derive(Debug, Clone)]
pub struct UpdateJobService {
    pool: PgPool,
}

// Both command and Git claims lock the worker before checking the update
// queue. Scheduling also holds that lock. Never allow a swap while either
// kind of work still has a valid lease, even after a worker reconnects.
async fn worker_has_leases(
    conn: &mut PgConnection,
    worker: Uuid,
    now: OffsetDateTime,
) -> Result<bool, UpdateError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM live_worker_leases($2,$3) WHERE worker_id=$1)",
    )
    .bind(worker)
    .bind(now)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_one(conn)
    .await?)
}

// The worker row is held against revocation. Check the original token
// after database waits and keep its grant locked through commit.
async fn check_update_grant(
    conn: &mut PgConnection,
    worker: Uuid,
    credential: Option<&Credential>,
) -> Result<(), UpdateError> {
    if let Some(credential) = credential
        && (credential.worker != worker
            || !credential
                .control_scopes(conn)
                .await?
                .is_some_and(|scopes| crate::tokens::scopes_satisfy(&scopes, "worker:update")))
    {
        return Err(UpdateError::InsufficientScope(
            "Worker update scope is required.",
        ));
    }
    Ok(())
}

impl UpdateJobService {
    /// Creates a service around the shared pool.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Computes the SHA-256 hex digest of canonical signed manifest bytes.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] when canonical encoding fails.
    pub fn manifest_hash(
        manifest: &atrium_contracts::updates::UpdateManifest,
    ) -> Result<String, UpdateError> {
        let bytes = canonical_manifest_bytes(manifest)
            .map_err(|_| UpdateError::Internal("manifest_canonical"))?;
        let digest = Sha256::digest(&bytes);
        let mut output = String::with_capacity(7 + 64);
        output.push_str("sha256:");
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(output, "{byte:02x}");
        }
        Ok(output)
    }

    /// Schedules signed update jobs for the given workers atomically.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation, unknown/revoked workers, active-job conflicts or
    /// persistence failures.
    pub async fn schedule(
        &self,
        worker_ids: &[Uuid],
        signed: &SignedUpdateManifest,
        actor: QueueActor,
        requested_by: Option<Uuid>,
        now: OffsetDateTime,
    ) -> Result<Vec<(UpdateJobView, bool)>, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let views =
            Self::schedule_in_tx(&mut tx, worker_ids, signed, actor, requested_by, now).await?;
        tx.commit().await?;
        Ok(views)
    }

    /// Schedules update jobs inside a caller transaction.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation/conflict/persistence failures.
    #[allow(clippy::too_many_lines)]
    pub async fn schedule_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        worker_ids: &[Uuid],
        signed: &SignedUpdateManifest,
        actor: QueueActor,
        requested_by: Option<Uuid>,
        now: OffsetDateTime,
    ) -> Result<Vec<(UpdateJobView, bool)>, UpdateError> {
        if worker_ids.is_empty() || worker_ids.len() > 100 {
            return Err(UpdateError::Validation(vec![ValidationIssue::body(
                "/worker_ids",
                "out_of_range",
                "Provide between 1 and 100 worker ids.",
            )]));
        }
        signed.validate().map_err(UpdateError::Validation)?;
        let manifest_hash = Self::manifest_hash(&signed.manifest)?;
        let restart_policy = match signed.manifest.restart_policy {
            WorkerRestartPolicy::DrainThenRestart => "drain_then_restart",
        };
        // Overlapping batches can arrive in opposite orders. Acquire the
        // worker locks in one order but return jobs in the caller's order.
        let unique: std::collections::BTreeSet<_> = worker_ids.iter().collect();
        if unique.len() != worker_ids.len() {
            return Err(UpdateError::Validation(vec![ValidationIssue::body(
                "/worker_ids",
                "duplicate",
                "Worker ids must be unique.",
            )]));
        }
        let workers: Vec<bool> = sqlx::query_scalar(
            "SELECT revoked_at IS NOT NULL FROM workers WHERE id=ANY($1) ORDER BY id FOR UPDATE",
        )
        .bind(worker_ids)
        .fetch_all(tx.as_mut())
        .await?;
        if workers.len() != worker_ids.len() {
            return Err(UpdateError::NotFound);
        }
        if workers.contains(&true) {
            return Err(UpdateError::Conflict("Worker registration is revoked."));
        }
        let mut results = Vec::with_capacity(worker_ids.len());
        for worker_id in worker_ids {
            // One active update per worker.
            let active_sql = format!(
                "SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs \
                 WHERE worker_id = $1 AND status IN ('requested', 'verified', 'draining', 'installed') \
                 FOR UPDATE"
            );
            let active = sqlx::query(sqlx::AssertSqlSafe(active_sql))
                .bind(worker_id)
                .fetch_optional(tx.as_mut())
                .await?;
            if let Some(row) = active {
                let existing = UpdateJobRow::from_row(&row)?;
                if existing.matches_request(*worker_id, signed, &manifest_hash) {
                    results.push((existing.to_view()?, true));
                    continue;
                }
                return Err(UpdateError::Conflict(
                    "Worker already has an active update job.",
                ));
            }
            let manifest_for_key =
                atrium_contracts::updates::UpdateManifest::clone(&signed.manifest);
            let deterministic_key = format!(
                "{}:{}",
                update_job_idempotency_key(WorkerId::from_uuid(*worker_id), &manifest_for_key,),
                &manifest_hash[7..19]
            );
            let existing_by_key = {
                let sql = format!(
                    "SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs WHERE idempotency_key = $1"
                );
                sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(&deterministic_key)
                    .fetch_optional(tx.as_mut())
                    .await?
            };
            if let Some(row) = existing_by_key {
                let existing = UpdateJobRow::from_row(&row)?;
                if !existing.matches_request(*worker_id, signed, &manifest_hash) {
                    return Err(UpdateError::Conflict("The original signed update differs."));
                }
                results.push((existing.to_view()?, true));
                continue;
            }
            let job_id = Uuid::now_v7();
            let insert_sql = format!(
                "INSERT INTO worker_update_jobs ( \
                     id, worker_id, status, target_version, expected_commit, artifact_url, \
                     sha256, signature, signing_key_id, manifest, manifest_hash, restart_policy, \
                     drain_timeout_ms, attempt, idempotency_key, requested_by, created_at, updated_at \
                 ) VALUES ( \
                     $1, $2, 'requested', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 0, $13, $14, $15, $15 \
                 ) RETURNING {UPDATE_JOB_COLUMNS}"
            );
            let insert_result = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
                .bind(job_id)
                .bind(worker_id)
                .bind(&signed.manifest.target_version)
                .bind(&signed.manifest.expected_commit)
                .bind(&signed.manifest.worker.artifact_url)
                .bind(signed.manifest.worker.sha256.as_str())
                .bind(&signed.signature)
                .bind(&signed.signing_key_id)
                .bind(Json(signed.manifest.clone()))
                .bind(&manifest_hash)
                .bind(restart_policy)
                .bind(i64::try_from(signed.manifest.drain_timeout_ms).unwrap_or(i64::MAX))
                .bind(&deterministic_key)
                .bind(requested_by)
                .bind(now)
                .fetch_one(tx.as_mut())
                .await;
            let row = match insert_result {
                Ok(row) => row,
                Err(error)
                    if error
                        .as_database_error()
                        .is_some_and(|db| db.code().as_deref() == Some("23505")) =>
                {
                    return Err(UpdateError::Conflict(
                        "Worker already has an active update job.",
                    ));
                }
                Err(error) => return Err(UpdateError::Database(error)),
            };
            let job = UpdateJobRow::from_row(&row)?;
            let view = job.to_view()?;
            let payload = json!({
                "job_id": job.id,
                "worker_id": job.worker_id,
                "target_version": job.target_version,
                "expected_commit": job.expected_commit,
                "artifact_url": job.artifact_url,
                "sha256": job.sha256,
                "signing_key_id": job.signing_key_id,
                "status": job.status.as_str(),
                "restart_policy": job.restart_policy,
                "drain_timeout_ms": job.drain_timeout_ms,
                "replayed": false,
            });
            let event = NewEvent::new(EVENT_UPDATE_REQUESTED, None, actor, payload, now)
                .with_links(None, None, Some(*worker_id))
                .with_resource("worker_update_job", job.id.to_string(), None);
            append_event_in_tx(tx, &event).await?;
            record_audit_in_tx(
                tx,
                actor,
                EVENT_UPDATE_REQUESTED,
                None,
                "worker_update_job",
                job.id,
                json!({
                    "job_id": job.id,
                    "worker_id": job.worker_id,
                    "target_version": job.target_version,
                    "expected_commit": job.expected_commit,
                    "artifact_url": job.artifact_url,
                    "sha256": job.sha256,
                    "signing_key_id": job.signing_key_id,
                    "restart_policy": job.restart_policy,
                    "drain_timeout_ms": job.drain_timeout_ms,
                }),
            )
            .await?;
            results.push((view, false));
        }
        Ok(results)
    }

    /// Schedules updates with optional `Idempotency-Key` replay caching in the same transaction.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation/conflict/replay conflicts or database failures.
    pub async fn schedule_with_idempotency(
        &self,
        request: &ScheduleUpdateRequest,
        actor: QueueActor,
        actor_id: Uuid,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<ScheduleUpdateOutcome, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let outcome =
            Self::schedule_request_in_tx(&mut tx, request, actor, actor_id, idempotency_key, now)
                .await?;
        tx.commit().await?;
        Ok(outcome)
    }

    pub(super) async fn schedule_request_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        request: &ScheduleUpdateRequest,
        actor: QueueActor,
        actor_id: Uuid,
        idempotency_key: Option<&str>,
        now: OffsetDateTime,
    ) -> Result<ScheduleUpdateOutcome, UpdateError> {
        request.validate().map_err(UpdateError::Validation)?;
        if let Some(key) = idempotency_key
            && let Some(issue) = idempotency_key_issue(key)
        {
            return Err(UpdateError::Validation(vec![issue]));
        }
        let request_hash = request_hash_hex(request)?;
        let worker_ids: Vec<Uuid> = request
            .worker_ids
            .iter()
            .map(|worker_id| worker_id.as_uuid())
            .collect();
        if let Some(key) = idempotency_key {
            // A SELECT FOR UPDATE cannot protect a key that has no row yet.
            // A concurrent retry must see the first committed response.
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(format!("{SCHEDULE_IDEMPOTENCY_SCOPE}:{actor_id}:{key}"))
                .execute(tx.as_mut())
                .await?;
            let existing = sqlx::query(
                "SELECT request_hash, response_json FROM update_request_idempotency \
                 WHERE scope = $1 AND actor_id = $2 AND idempotency_key = $3 FOR UPDATE",
            )
            .bind(SCHEDULE_IDEMPOTENCY_SCOPE)
            .bind(actor_id)
            .bind(key)
            .fetch_optional(tx.as_mut())
            .await?;
            if let Some(row) = existing {
                let stored_hash: String = row.try_get("request_hash")?;
                if stored_hash != request_hash {
                    return Err(UpdateError::IdempotencyConflict);
                }
                let response_json: Json<Value> = row.try_get("response_json")?;
                let response: ScheduleUpdateResponse = serde_json::from_value(response_json.0)
                    .map_err(|_| UpdateError::Internal("schedule_idempotency_decode"))?;
                return Ok(ScheduleUpdateOutcome {
                    response,
                    replayed: true,
                });
            }
        }
        let scheduled = Self::schedule_in_tx(
            tx,
            &worker_ids,
            &request.signed_manifest,
            actor,
            Some(actor_id),
            now,
        )
        .await?;
        let response = ScheduleUpdateResponse {
            jobs: scheduled.into_iter().map(|(view, _)| view).collect(),
        };
        if let Some(key) = idempotency_key {
            let response_json = serde_json::to_value(&response)
                .map_err(|_| UpdateError::Internal("schedule_idempotency_encode"))?;
            sqlx::query(
                "INSERT INTO update_request_idempotency ( \
                     scope, actor_id, idempotency_key, request_hash, response_status, \
                     response_json, created_at \
                 ) VALUES ($1, $2, $3, $4, 200, $5, $6)",
            )
            .bind(SCHEDULE_IDEMPOTENCY_SCOPE)
            .bind(actor_id)
            .bind(key)
            .bind(&request_hash)
            .bind(Json(response_json))
            .bind(now)
            .execute(tx.as_mut())
            .await?;
        }
        Ok(ScheduleUpdateOutcome {
            response,
            replayed: false,
        })
    }

    /// Claims/re-delivers the active update job for a worker.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database failures.
    pub async fn claim_for_worker(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<WorkerUpdateJobDispatch>, UpdateError> {
        self.claim_scoped(worker_id, now, None).await
    }

    pub(super) async fn claim_scoped(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
        credential: Option<&Credential>,
    ) -> Result<Option<WorkerUpdateJobDispatch>, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let available: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM workers WHERE id=$1 AND revoked_at IS NULL
             AND EXISTS (SELECT FROM active_worker_updates WHERE worker_id=$1)
             FOR SHARE SKIP LOCKED)",
        )
        .bind(worker_id)
        .fetch_one(tx.as_mut())
        .await?;
        if !available || worker_has_leases(tx.as_mut(), worker_id, now).await? {
            return Ok(None);
        }
        let select_sql = format!(
            "SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs \
             WHERE worker_id = $1 \
               AND status IN ('requested', 'verified', 'draining', 'installed') \
             ORDER BY created_at DESC LIMIT 1 FOR UPDATE"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(select_sql))
            .bind(worker_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        let job = UpdateJobRow::from_row(&row)?;
        let update_sql = format!(
            "UPDATE worker_update_jobs SET attempt = attempt + 1, \
                 claimed_at = COALESCE(claimed_at, $2), updated_at = $2 \
             WHERE id = $1 RETURNING {UPDATE_JOB_COLUMNS}"
        );
        let updated_row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(job.id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await?;
        let updated = UpdateJobRow::from_row(&updated_row)?;
        let dispatch = updated.to_dispatch()?;
        check_update_grant(tx.as_mut(), worker_id, credential).await?;
        tx.commit().await?;
        Ok(Some(dispatch))
    }

    /// Applies an idempotent typed worker state report.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation, unknown job, invalid transition or database errors.
    pub async fn report_state(
        &self,
        job_id: Uuid,
        worker_id: Uuid,
        report: &WorkerUpdateStateReport,
        now: OffsetDateTime,
    ) -> Result<(UpdateJobView, bool), UpdateError> {
        self.report_scoped(job_id, worker_id, report, now, None)
            .await
    }

    #[allow(clippy::too_many_lines)]
    pub(super) async fn report_scoped(
        &self,
        job_id: Uuid,
        worker_id: Uuid,
        report: &WorkerUpdateStateReport,
        now: OffsetDateTime,
        credential: Option<&Credential>,
    ) -> Result<(UpdateJobView, bool), UpdateError> {
        report.validate().map_err(UpdateError::Validation)?;
        if report.worker_id.as_uuid() != worker_id {
            return Err(UpdateError::Forbidden(
                "Worker identity does not match the bound agent token.",
            ));
        }
        let mut tx = self.pool.begin().await?;
        let active: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT FROM workers WHERE id=$1 AND revoked_at IS NULL FOR SHARE)",
        )
        .bind(worker_id)
        .fetch_one(tx.as_mut())
        .await?;
        if !active {
            return Err(UpdateError::NotFound);
        }
        let select_sql =
            format!("SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs WHERE id = $1 FOR UPDATE");
        let row = sqlx::query(sqlx::AssertSqlSafe(select_sql))
            .bind(job_id)
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(row) = row else {
            return Err(UpdateError::NotFound);
        };
        let job = UpdateJobRow::from_row(&row)?;
        if job.worker_id != worker_id {
            return Err(UpdateError::NotFound);
        }
        if job.attempt == 0
            || row
                .try_get::<Option<OffsetDateTime>, _>("claimed_at")?
                .is_none()
        {
            return Err(UpdateError::Conflict("Worker has not claimed this update."));
        }
        let evidence = job.check_report(report)?;
        let target = evidence.status;
        if target == job.status {
            let view = job.to_view()?;
            check_update_grant(tx.as_mut(), worker_id, credential).await?;
            tx.commit().await?;
            return Ok((view, true));
        }
        if matches!(
            target,
            UpdateJobStatus::Installed | UpdateJobStatus::Restarted
        ) && worker_has_leases(tx.as_mut(), worker_id, now).await?
        {
            return Err(UpdateError::Conflict("Worker has not drained."));
        }
        let mut draining_started_at = job.draining_started_at;
        let mut drain_deadline_at = job.drain_deadline_at;
        let mut installed_at = job.installed_at;
        let mut restarted_at = job.restarted_at;
        let mut finished_at = job.finished_at;
        match target {
            UpdateJobStatus::Verified => {}
            UpdateJobStatus::Draining => {
                draining_started_at = Some(now);
                drain_deadline_at = Some(
                    now + Duration::milliseconds(
                        i64::try_from(job.drain_timeout_ms).unwrap_or(3_600_000),
                    ),
                );
            }
            UpdateJobStatus::Installed => {
                installed_at = Some(now);
            }
            UpdateJobStatus::Restarted => {
                restarted_at = Some(now);
                finished_at = Some(now);
            }
            UpdateJobStatus::Failed => {
                finished_at = Some(now);
            }
            UpdateJobStatus::Requested => {
                return Err(UpdateError::Validation(vec![ValidationIssue::body(
                    "/status",
                    "invalid_enum",
                    "Workers cannot report the requested state.",
                )]));
            }
        }
        let update_sql = format!(
            "UPDATE worker_update_jobs SET \
                 status = $2, installed_version = $3, drained = $4, restart_scheduled = $5, \
                 last_error_code = $6, last_error_message = $7, draining_started_at = $8, \
                 drain_deadline_at = $9, installed_at = $10, restarted_at = $11, \
                 finished_at = $12, updated_at = $13 \
             WHERE id = $1 RETURNING {UPDATE_JOB_COLUMNS}"
        );
        let updated_row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(job.id)
            .bind(target.as_str())
            .bind(evidence.installed_version.as_deref())
            .bind(evidence.drained)
            .bind(evidence.restart_scheduled)
            .bind(evidence.error_code.as_deref())
            .bind(evidence.error_message.as_deref())
            .bind(draining_started_at)
            .bind(drain_deadline_at)
            .bind(installed_at)
            .bind(restarted_at)
            .bind(finished_at)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await?;
        let updated = UpdateJobRow::from_row(&updated_row)?;
        let event_type = match target {
            UpdateJobStatus::Verified => EVENT_UPDATE_VERIFIED,
            UpdateJobStatus::Draining => EVENT_UPDATE_DRAINING,
            UpdateJobStatus::Installed => EVENT_UPDATE_INSTALLED,
            UpdateJobStatus::Restarted => EVENT_UPDATE_RESTARTED,
            UpdateJobStatus::Failed => EVENT_UPDATE_FAILED,
            UpdateJobStatus::Requested => EVENT_UPDATE_REQUESTED,
        };
        let actor = QueueActor::Worker(worker_id);
        let payload = json!({
            "job_id": updated.id,
            "worker_id": updated.worker_id,
            "status": updated.status.as_str(),
            "target_version": updated.target_version,
            "expected_commit": updated.expected_commit,
            "installed_version": updated.installed_version,
            "drained": updated.drained,
            "restart_scheduled": updated.restart_scheduled,
            "error_code": updated.last_error_code,
            "drain_deadline_at_ms": updated
                .drain_deadline_at
                .map(|value| value.unix_timestamp_nanos() / 1_000_000),
            "attempt": updated.attempt,
        });
        let event = NewEvent::new(event_type, None, actor, payload, now)
            .with_links(None, None, Some(worker_id))
            .with_resource("worker_update_job", updated.id.to_string(), None);
        append_event_in_tx(&mut tx, &event).await?;
        record_audit_in_tx(
            &mut tx,
            actor,
            event_type,
            None,
            "worker_update_job",
            updated.id,
            json!({
                "job_id": updated.id,
                "worker_id": updated.worker_id,
                "status": updated.status.as_str(),
                "target_version": updated.target_version,
                "expected_commit": updated.expected_commit,
                "installed_version": updated.installed_version,
                "drained": updated.drained,
                "restart_scheduled": updated.restart_scheduled,
                "error_code": updated.last_error_code,
            }),
        )
        .await?;
        let view = updated.to_view()?;
        check_update_grant(tx.as_mut(), worker_id, credential).await?;
        tx.commit().await?;
        Ok((view, false))
    }

    /// Loads one update job view.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn get_job(&self, job_id: Uuid) -> Result<Option<UpdateJobView>, UpdateError> {
        let sql = format!("SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs WHERE id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(job_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref()
            .map(UpdateJobRow::from_row)
            .transpose()?
            .map(|job| job.to_view())
            .transpose()
    }

    /// Lists recent update jobs newest-first (bounded).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn list_jobs(&self, limit: u32) -> Result<Vec<UpdateJobView>, UpdateError> {
        let limit = i64::from(limit.clamp(1, 200));
        let sql = format!(
            "SELECT {UPDATE_JOB_COLUMNS} FROM worker_update_jobs \
             ORDER BY created_at DESC, id DESC LIMIT $1"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        let mut views = Vec::with_capacity(rows.len());
        for row in &rows {
            views.push(UpdateJobRow::from_row(row)?.to_view()?);
        }
        Ok(views)
    }

    /// Computes the heartbeat `desired_state`/cancellation decision for a worker at `now`.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database failures.
    pub async fn heartbeat_state(
        &self,
        worker_id: Uuid,
        external: Option<WorkerDesiredState>,
        now: OffsetDateTime,
    ) -> Result<HeartbeatStateDecision, UpdateError> {
        let mut conn = self.pool.acquire().await?;
        Self::heartbeat_state_in_tx(&mut conn, worker_id, external, now).await
    }

    // Registration, heartbeat and the Ops detail use the same snapshot as
    // their worker row. Keep revoked registrations in drain permanently.
    pub(crate) async fn control_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        worker_id: Uuid,
        status: WorkerStatus,
        revoked: bool,
        now: OffsetDateTime,
    ) -> Result<HeartbeatStateDecision, UpdateError> {
        if revoked {
            return Ok(HeartbeatStateDecision {
                desired_state: WorkerDesiredState::Drain,
                active_update_job_id: None,
                drain_deadline_at: None,
                cancel_requested: Vec::new(),
            });
        }
        let external = if crate::supervisor::deploy_draining_in_tx(tx).await? {
            WorkerDesiredState::Drain
        } else {
            match status {
                WorkerStatus::Draining => WorkerDesiredState::Drain,
                WorkerStatus::Updating => WorkerDesiredState::Update,
                WorkerStatus::Idle
                | WorkerStatus::Busy
                | WorkerStatus::Degraded
                | WorkerStatus::Offline => WorkerDesiredState::Run,
            }
        };
        Self::heartbeat_state_in_tx(tx.as_mut(), worker_id, Some(external), now).await
    }

    async fn heartbeat_state_in_tx(
        conn: &mut PgConnection,
        worker_id: Uuid,
        external: Option<WorkerDesiredState>,
        now: OffsetDateTime,
    ) -> Result<HeartbeatStateDecision, UpdateError> {
        let row = sqlx::query(
            "SELECT id, status, drain_deadline_at FROM active_worker_updates WHERE worker_id=$1",
        )
        .bind(worker_id)
        .fetch_optional(&mut *conn)
        .await?;
        let active = match row {
            Some(row) => {
                let status_raw: String = row.try_get("status")?;
                let status = UpdateJobStatus::parse(&status_raw)
                    .ok_or(UpdateError::Internal("update_status"))?;
                let deadline: Option<OffsetDateTime> = row.try_get("drain_deadline_at")?;
                let id: Uuid = row.try_get("id")?;
                Some((id, status, deadline))
            }
            None => None,
        };
        let active_status = active.as_ref().map(|(_, status, _)| *status);
        let active_id = active.as_ref().map(|(id, _, _)| *id);
        let deadline = active.as_ref().and_then(|(_, _, deadline)| *deadline);
        let deadline_elapsed = active_status == Some(UpdateJobStatus::Draining)
            && deadline.is_some_and(|deadline| now >= deadline);
        let decision = resolve_desired_state(DesiredStateInput {
            external,
            active_update: active_status,
            drain_deadline_elapsed: deadline_elapsed,
        });
        let mut cancel_requested = Vec::new();
        if decision.cancel_active_leases {
            cancel_requested = sqlx::query_scalar(
                "SELECT id FROM worker_commands WHERE worker_id = $1 \
                 AND status IN ('claimed', 'running') ORDER BY id",
            )
            .bind(worker_id)
            .fetch_all(conn)
            .await?;
        }
        Ok(HeartbeatStateDecision {
            desired_state: decision.desired_state,
            active_update_job_id: active_id,
            drain_deadline_at: deadline,
            cancel_requested,
        })
    }

    /// Returns the active update job status for a worker, if any.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database failures.
    pub async fn active_status_for_worker(
        &self,
        worker_id: Uuid,
    ) -> Result<Option<UpdateJobStatus>, UpdateError> {
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM active_worker_updates WHERE worker_id=$1")
                .bind(worker_id)
                .fetch_optional(&self.pool)
                .await?;
        match status {
            Some(raw) => Ok(Some(
                UpdateJobStatus::parse(&raw).ok_or(UpdateError::Internal("update_status"))?,
            )),
            None => Ok(None),
        }
    }
}

fn request_hash_hex<T: Serialize>(value: &T) -> Result<String, UpdateError> {
    let bytes = serde_json::to_vec(value).map_err(|_| UpdateError::Internal("request_hash"))?;
    let digest = Sha256::digest(&bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    Ok(output)
}

/// Decodes a stored idempotency response payload (helper for tests/tools).
///
/// # Errors
///
/// Returns [`UpdateError::Internal`] when the payload cannot be decoded.
pub fn decode_schedule_response<T: DeserializeOwned>(value: &Value) -> Result<T, UpdateError> {
    serde_json::from_value(value.clone()).map_err(|_| UpdateError::Internal("idempotency_decode"))
}

/// Formats a drain deadline timestamp for diagnostics/tests.
///
/// # Errors
///
/// Returns [`UpdateError::Internal`] when the timestamp cannot be represented on the wire.
pub fn deadline_wire(deadline: Option<OffsetDateTime>) -> Result<Option<Timestamp>, UpdateError> {
    deadline
        .map(timestamp_from_datetime)
        .transpose()
        .map_err(UpdateError::from)
}
