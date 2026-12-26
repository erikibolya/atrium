//! Durable checkout-sync outbox/jobs and worker claim/result service (P3-09).
//!
//! A successful server-authorised P2-06 `merge_run` completion records one durable
//! `checkout_sync_jobs` row keyed uniquely by project/run/merge commit (idempotent replay returns
//! the existing row without duplicate events/audit). Workers claim eligible jobs for their
//! allowed projects, push the exact reviewed commit to the configured non-protected default branch
//! without force, and report evidence/typed failures. Infrastructure failures retry on a bounded
//! budget without touching task attempts; diverged/non-fast-forward/conflict/unsafe-config
//! failures become `needs_attention` with the remote unchanged; missing remote configuration is
//! recorded as `skipped`/not-applicable.

use atrium_contracts::ids::{ProjectId, RunId, TaskId, WorkerId};
use atrium_contracts::updates::{
    CheckoutSyncJobView, CheckoutSyncResultStatus, CheckoutSyncStatus, SyncFailureClass,
    WorkerCheckoutSyncResultRequest, checkout_sync_idempotency_key, classify_sync_failure,
    is_full_commit_oid, validate_sync_branch,
};
use atrium_contracts::validation::{Validate, ValidationIssue};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use std::sync::Arc;

use crate::api::http::timestamp_from_datetime;
use crate::audit::redact_log_message;
use crate::auth::{generate_session_token, hash_secret, verify_hashed_secret};
use crate::environments::EnvironmentProviderRegistry;
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{
    CommandCompletionStatus, CommandKind, CompletionContext, QueueActor, QueueError,
};

use crate::updates::error::UpdateError;

const SYNC_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, target_branch, target_commit, merge_commit, status, ",
    "idempotency_key, attempt, max_attempts, next_attempt_at, worker_id, lease_id, ",
    "lease_token_hash, lease_expires_at, remote_ref, remote_head, last_error_code, ",
    "last_error_message, result, claimed_at, started_at, finished_at, created_at, updated_at"
);

/// Default worker lease TTL for checkout sync jobs.
pub const DEFAULT_SYNC_LEASE_TTL: Duration = Duration::seconds(120);
/// Default retry backoff for infrastructure sync failures.
pub const DEFAULT_SYNC_RETRY_BACKOFF: Duration = Duration::seconds(30);
/// Default maximum attempts for checkout sync jobs.
pub const DEFAULT_SYNC_MAX_ATTEMPTS: u32 = 3;
/// Event type emitted when a sync job is enqueued after a reviewed merge.
pub const EVENT_SYNC_REQUESTED: &str = "checkout.sync_requested";
/// Event type emitted when a sync job succeeds.
pub const EVENT_SYNC_COMPLETED: &str = "checkout.sync_completed";
/// Event type emitted when a sync job is skipped/not-applicable.
pub const EVENT_SYNC_SKIPPED: &str = "checkout.sync_skipped";
/// Event type emitted when a sync job fails or needs attention.
pub const EVENT_SYNC_FAILED: &str = "checkout.sync_failed";
/// Event type emitted when an infrastructure failure is scheduled for bounded retry.
pub const EVENT_SYNC_RETRY_SCHEDULED: &str = "checkout.sync_retry_scheduled";

/// Service configuration for checkout sync claims/retries.
#[derive(Debug, Clone, Copy)]
pub struct CheckoutSyncConfig {
    /// Worker lease TTL.
    pub lease_ttl: Duration,
    /// Delay before an infrastructure-failed job is eligible for retry.
    pub retry_backoff: Duration,
    /// Maximum attempts before an infrastructure failure becomes terminal.
    pub max_attempts: u32,
}

impl Default for CheckoutSyncConfig {
    fn default() -> Self {
        Self {
            lease_ttl: DEFAULT_SYNC_LEASE_TTL,
            retry_backoff: DEFAULT_SYNC_RETRY_BACKOFF,
            max_attempts: DEFAULT_SYNC_MAX_ATTEMPTS,
        }
    }
}

#[derive(Debug, Clone)]
struct CheckoutSyncRow {
    id: Uuid,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
    target_branch: String,
    target_commit: String,
    merge_commit: Option<String>,
    status: CheckoutSyncStatus,
    attempt: u32,
    max_attempts: u32,
    next_attempt_at: OffsetDateTime,
    worker_id: Option<Uuid>,
    lease_id: Option<Uuid>,
    lease_token_hash: Option<String>,
    lease_expires_at: Option<OffsetDateTime>,
    remote_ref: Option<String>,
    remote_head: Option<String>,
    last_error_code: Option<String>,
    last_error_message: Option<String>,
    result: Option<Value>,
    finished_at: Option<OffsetDateTime>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl CheckoutSyncRow {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, UpdateError> {
        let status_raw: String = row.try_get("status")?;
        let status =
            CheckoutSyncStatus::parse(&status_raw).ok_or(UpdateError::Internal("sync_status"))?;
        let result: Option<Json<Value>> = row.try_get("result")?;
        Ok(Self {
            id: row.try_get("id")?,
            project_id: row.try_get("project_id")?,
            task_id: row.try_get("task_id")?,
            run_id: row.try_get("run_id")?,
            target_branch: row.try_get("target_branch")?,
            target_commit: row.try_get("target_commit")?,
            merge_commit: row.try_get("merge_commit")?,
            status,
            attempt: u32::try_from(row.try_get::<i32, _>("attempt")?)
                .map_err(|_| UpdateError::Internal("sync_attempt"))?,
            max_attempts: u32::try_from(row.try_get::<i32, _>("max_attempts")?)
                .map_err(|_| UpdateError::Internal("sync_max_attempts"))?,
            next_attempt_at: row.try_get("next_attempt_at")?,
            worker_id: row.try_get("worker_id")?,
            lease_id: row.try_get("lease_id")?,
            lease_token_hash: row.try_get("lease_token_hash")?,
            lease_expires_at: row.try_get("lease_expires_at")?,
            remote_ref: row.try_get("remote_ref")?,
            remote_head: row.try_get("remote_head")?,
            last_error_code: row.try_get("last_error_code")?,
            last_error_message: row.try_get("last_error_message")?,
            result: result.map(|value| value.0),
            finished_at: row.try_get("finished_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }

    fn to_view(&self) -> Result<CheckoutSyncJobView, UpdateError> {
        Ok(CheckoutSyncJobView {
            job_id: self.id.to_string(),
            project_id: ProjectId::from_uuid(self.project_id),
            task_id: self.task_id.map(TaskId::from_uuid),
            run_id: self.run_id.map(RunId::from_uuid),
            worker_id: self.worker_id.map(WorkerId::from_uuid),
            target_branch: self.target_branch.clone(),
            target_commit: self.target_commit.clone(),
            status: self.status,
            attempt: self.attempt,
            max_attempts: self.max_attempts,
            next_attempt_at: Some(timestamp_from_datetime(self.next_attempt_at)?),
            remote_ref: self.remote_ref.clone(),
            remote_head: self.remote_head.clone(),
            last_error_code: self.last_error_code.clone(),
            last_error_message: self.last_error_message.clone(),
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
            finished_at: self.finished_at.map(timestamp_from_datetime).transpose()?,
        })
    }

    fn result_fingerprint(&self) -> Option<Value> {
        self.result.as_ref().and_then(|value| {
            value.get("fingerprint").cloned().or_else(|| {
                Some(json!({
                    "status": value.get("status"),
                    "remote_ref": value.get("remote_ref"),
                    "remote_head": value.get("remote_head"),
                    "error_code": value.get("error_code"),
                }))
            })
        })
    }
}

/// Sync has its own lifecycle after a reviewed merge. An explicit preview
/// restriction keeps it on hold even when the preview finishes or is stopped.
async fn checkout_permitted_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM projects WHERE id=$1 AND deleted_at IS NULL \
                        FOR KEY SHARE SKIP LOCKED) \
         AND COALESCE((SELECT only_generation_job_id IS NULL FROM project_loops \
                       WHERE project_id=$1 FOR SHARE SKIP LOCKED), \
                      NOT EXISTS(SELECT FROM project_loops WHERE project_id=$1))",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
}

/// Input to record a checkout sync job for a reviewed merge commit inside a transaction.
#[derive(Debug, Clone)]
pub struct RecordCheckoutSyncInput {
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task.
    pub task_id: Option<Uuid>,
    /// Owning run.
    pub run_id: Uuid,
    /// Reviewed merge commit to push.
    pub merge_commit: String,
    /// Actor recorded on request events/audit.
    pub actor: QueueActor,
    /// Explicit timestamp.
    pub now: OffsetDateTime,
}

/// Outcome of durable checkout sync job recording.
#[derive(Debug, Clone)]
pub struct CheckoutSyncRecordOutcome {
    /// Persisted job view.
    pub job: CheckoutSyncJobView,
    /// True when an existing job was returned idempotently.
    pub replayed: bool,
}

/// Durable idempotent checkout-sync outbox record keyed by project/run/merge commit.
///
/// # Errors
///
/// Returns [`QueueError`] when the project/run is missing, the target branch is protected, the
/// merge commit is invalid, or persistence/event/audit writes fail.
#[allow(clippy::too_many_lines)]
pub async fn record_checkout_sync_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &RecordCheckoutSyncInput,
) -> Result<CheckoutSyncRecordOutcome, QueueError> {
    let merge_commit = input.merge_commit.trim().to_ascii_lowercase();
    if !is_full_commit_oid(&merge_commit) {
        return Err(QueueError::Validation(
            "Merge commit must be a full 40 or 64 hex commit id.",
        ));
    }
    let project = sqlx::query("SELECT default_branch, repository_url FROM projects WHERE id = $1")
        .bind(input.project_id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(QueueError::NotFound("project"))?;
    let default_branch: String = project.try_get("default_branch")?;
    let repository_url: Option<String> = project.try_get("repository_url")?;
    validate_sync_branch(&default_branch, &default_branch).map_err(|_| {
        QueueError::Conflict("Checkout sync target branch is protected or invalid.")
    })?;
    let idempotency_key = checkout_sync_idempotency_key(
        ProjectId::from_uuid(input.project_id),
        RunId::from_uuid(input.run_id),
        &merge_commit,
    );
    let has_remote = repository_url
        .as_deref()
        .map(str::trim)
        .is_some_and(|value| !value.is_empty());
    let (initial_status, initial_error) = if has_remote {
        (CheckoutSyncStatus::Queued, None)
    } else {
        (
            CheckoutSyncStatus::Skipped,
            Some((
                "no_remote_configured",
                "No project remote is configured; checkout sync is not applicable.",
            )),
        )
    };
    let job_id = Uuid::now_v7();
    let insert_sql = format!(
        "INSERT INTO checkout_sync_jobs ( \
             id, project_id, task_id, run_id, target_branch, target_commit, merge_commit, \
             status, idempotency_key, attempt, max_attempts, next_attempt_at, \
             last_error_code, last_error_message, created_at, updated_at, finished_at \
         ) VALUES ($1, $2, $3, $4, $5, $6, $6, $7, $8, 0, $9, $10, $11, $12, $10, $10, $13) \
         ON CONFLICT (idempotency_key) DO NOTHING \
         RETURNING {SYNC_COLUMNS}"
    );
    let finished_at = matches!(initial_status, CheckoutSyncStatus::Skipped).then_some(input.now);
    let row = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(job_id)
        .bind(input.project_id)
        .bind(input.task_id)
        .bind(input.run_id)
        .bind(&default_branch)
        .bind(&merge_commit)
        .bind(initial_status.as_str())
        .bind(&idempotency_key)
        .bind(i32::try_from(DEFAULT_SYNC_MAX_ATTEMPTS).unwrap_or(3))
        .bind(input.now)
        .bind(initial_error.map(|(code, _)| code))
        .bind(initial_error.map(|(_, message)| message))
        .bind(finished_at)
        .fetch_optional(tx.as_mut())
        .await?;
    let (job, replayed) = if let Some(row) = row {
        (
            CheckoutSyncRow::from_row(&row)
                .map_err(|_| QueueError::Internal("checkout sync row"))?,
            false,
        )
    } else {
        let existing = load_by_idempotency_key_in_tx(tx, &idempotency_key)
            .await?
            .ok_or(QueueError::Internal("checkout sync idempotency replay"))?;
        (existing, true)
    };
    if !replayed {
        emit_sync_transition_event(
            tx,
            &job,
            if job.status == CheckoutSyncStatus::Skipped {
                EVENT_SYNC_SKIPPED
            } else {
                EVENT_SYNC_REQUESTED
            },
            input.actor,
            input.now,
            json!({
                "job_id": job.id,
                "project_id": job.project_id,
                "task_id": job.task_id,
                "run_id": job.run_id,
                "target_branch": job.target_branch,
                "target_commit": job.target_commit,
                "merge_commit": job.merge_commit,
                "status": job.status.as_str(),
                "error_code": job.last_error_code,
                "replayed": false,
            }),
        )
        .await
        .map_err(|_| QueueError::Internal("checkout sync event"))?;
    }
    let view = job
        .to_view()
        .map_err(|_| QueueError::Internal("checkout sync view"))?;
    Ok(CheckoutSyncRecordOutcome {
        job: view,
        replayed,
    })
}

async fn load_by_idempotency_key_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    idempotency_key: &str,
) -> Result<Option<CheckoutSyncRow>, QueueError> {
    let sql = format!("SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs WHERE idempotency_key = $1");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(idempotency_key)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref()
        .map(CheckoutSyncRow::from_row)
        .transpose()
        .map_err(|_| QueueError::CorruptRow("checkout sync row"))
}

/// Records a durable checkout sync job after a successful reviewed `merge_run` completion.
///
/// Returns `Ok(None)` for non-merge or non-successful completions; when the inner P2-06 hook
/// committed a successful merge (done or awaiting acceptance of that build), records the
/// idempotent sync job in the same transaction.
///
/// # Errors
///
/// Returns [`QueueError`] when loading/recording the sync job fails; the caller transaction rolls
/// back together with the completion hook.
pub async fn record_checkout_sync_after_merge_completion(
    tx: &mut Transaction<'_, Postgres>,
    context: &CompletionContext,
) -> Result<Option<CheckoutSyncRecordOutcome>, QueueError> {
    if context.kind != CommandKind::MergeRun || context.status != CommandCompletionStatus::Succeeded
    {
        return Ok(None);
    }
    let Some(run_id) = context.run_id else {
        return Ok(None);
    };
    let row = sqlx::query(
        "SELECT r.status AS run_status, r.merge_commit, r.task_id, t.status AS task_status, \
                t.project_id, EXISTS(SELECT FROM goal_acceptance_plans a WHERE a.task_id=t.id \
                   AND a.accepted_at IS NULL AND a.build_commit=r.merge_commit AND a.requested_at IS NOT NULL) AS awaiting \
         FROM runs r JOIN tasks t ON t.id = r.task_id WHERE r.id = $1",
    )
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let run_status: String = row.try_get("run_status")?;
    let task_status: String = row.try_get("task_status")?;
    let merge_commit: Option<String> = row.try_get("merge_commit")?;
    let task_id: Uuid = row.try_get("task_id")?;
    let project_id: Uuid = row.try_get("project_id")?;
    let awaiting = task_status == "blocked" && row.try_get::<bool, _>("awaiting")?;
    if run_status != "succeeded"
        || (task_status != "done" && !awaiting)
        || project_id != context.project_id
    {
        return Ok(None);
    }
    let Some(merge_commit) = merge_commit.filter(|value| !value.trim().is_empty()) else {
        return Ok(None);
    };
    let actor = context
        .worker_id
        .map_or(QueueActor::System, QueueActor::Worker);
    let outcome = record_checkout_sync_in_tx(
        tx,
        &RecordCheckoutSyncInput {
            project_id,
            task_id: Some(task_id),
            run_id,
            merge_commit,
            actor,
            now: context.recorded_at,
        },
    )
    .await?;
    Ok(Some(outcome))
}

/// Request to manually enqueue a checkout sync job (tests/ops services).
#[derive(Debug, Clone)]
pub struct EnqueueCheckoutSyncRequest {
    /// Owning project.
    pub project_id: Uuid,
    /// Owning task id when known.
    pub task_id: Option<Uuid>,
    /// Owning run id.
    pub run_id: Uuid,
    /// Reviewed commit to sync.
    pub merge_commit: String,
    /// Actor recorded on request events/audit.
    pub actor: QueueActor,
    /// Explicit timestamp.
    pub now: OffsetDateTime,
}

/// Request context for claiming a checkout sync job.
#[derive(Debug, Clone)]
pub struct ClaimCheckoutSyncRequest {
    /// Worker claiming work.
    pub worker_id: Uuid,
    /// Agent-token project allowlist (empty = no projects).
    pub allowed_project_ids: Vec<Uuid>,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

/// Claimed checkout sync job with plaintext lease credential (returned once).
#[derive(Clone)]
pub struct ClaimedCheckoutSyncJob {
    /// Job row/view.
    pub job: CheckoutSyncJobView,
    /// Internal job id.
    pub job_id: Uuid,
    /// Plaintext lease credential (never log).
    pub lease_token: String,
    /// Lease id.
    pub lease_id: Uuid,
    /// Lease expiry.
    pub lease_expires_at: OffsetDateTime,
}

impl std::fmt::Debug for ClaimedCheckoutSyncJob {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClaimedCheckoutSyncJob")
            .field("job", &self.job)
            .field("lease_id", &self.lease_id)
            .field("lease_token", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// Input for completing a claimed checkout sync job.
#[derive(Debug, Clone)]
pub struct CompleteCheckoutSyncInput {
    /// Job id.
    pub job_id: Uuid,
    /// Worker id.
    pub worker_id: Uuid,
    /// Lease id.
    pub lease_id: Uuid,
    /// Lease token credential.
    pub lease_token: String,
    /// Result status.
    pub status: CheckoutSyncResultStatus,
    /// Remote ref evidence.
    pub remote_ref: Option<String>,
    /// Remote head evidence.
    pub remote_head: Option<String>,
    /// Typed error code.
    pub error_code: Option<String>,
    /// Bounded error message.
    pub error_message: Option<String>,
    /// Failure classification.
    pub classification: Option<SyncFailureClass>,
    /// Whether the failure is safe to retry on the infrastructure budget.
    pub retryable: bool,
    /// Explicit server timestamp.
    pub now: OffsetDateTime,
}

/// Outcome of completing a checkout sync job.
#[derive(Debug, Clone)]
pub struct CompleteCheckoutSyncOutcome {
    /// Resulting job view.
    pub job: CheckoutSyncJobView,
    /// True when the same result was replayed idempotently.
    pub replayed: bool,
}

/// PostgreSQL-backed checkout sync job service.
#[derive(Debug, Clone)]
pub struct CheckoutSyncService {
    pool: PgPool,
    config: CheckoutSyncConfig,
    environment_providers: Arc<EnvironmentProviderRegistry>,
}

impl CheckoutSyncService {
    /// Creates a service with default config and operational environment provider registry.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            config: CheckoutSyncConfig::default(),
            environment_providers: Arc::new(EnvironmentProviderRegistry::default()),
        }
    }

    /// Creates a service with explicit config and operational environment provider registry.
    #[must_use]
    pub fn with_config(pool: PgPool, config: CheckoutSyncConfig) -> Self {
        Self {
            pool,
            config,
            environment_providers: Arc::new(EnvironmentProviderRegistry::default()),
        }
    }

    /// Creates a service with an explicit environment provider registry (server state/tests).
    #[must_use]
    pub fn with_environment_providers(
        pool: PgPool,
        environment_providers: EnvironmentProviderRegistry,
    ) -> Self {
        Self {
            pool,
            config: CheckoutSyncConfig::default(),
            environment_providers: Arc::new(environment_providers),
        }
    }

    /// Returns the underlying pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Returns the service configuration.
    #[must_use]
    pub const fn config(&self) -> &CheckoutSyncConfig {
        &self.config
    }

    /// Enqueues a checkout sync job idempotently inside a transaction owned by the caller.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation/conflict/database failures.
    pub async fn enqueue_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &EnqueueCheckoutSyncRequest,
    ) -> Result<CheckoutSyncRecordOutcome, UpdateError> {
        let max_attempts = i32::try_from(self.config.max_attempts)
            .map_err(|_| UpdateError::Internal("sync_max_attempts"))?;
        if max_attempts <= 0 {
            return Err(UpdateError::Validation(vec![ValidationIssue::body(
                "/max_attempts",
                "out_of_range",
                "Maximum attempts must be positive.",
            )]));
        }
        let record = record_checkout_sync_in_tx(
            tx,
            &RecordCheckoutSyncInput {
                project_id: input.project_id,
                task_id: input.task_id,
                run_id: input.run_id,
                merge_commit: input.merge_commit.clone(),
                actor: input.actor,
                now: input.now,
            },
        )
        .await?;
        let job_id = Uuid::parse_str(&record.job.job_id)
            .map_err(|_| UpdateError::Internal("sync_job_id"))?;
        // Apply the configured attempt cap for newly created rows; duplicate replay keeps the
        // existing row unchanged.
        if !record.replayed {
            sqlx::query(
                "UPDATE checkout_sync_jobs SET max_attempts = $2 \
                 WHERE id = $1 AND max_attempts <> $2",
            )
            .bind(job_id)
            .bind(max_attempts)
            .execute(tx.as_mut())
            .await?;
        }
        let row = load_job_in_tx(tx, job_id)
            .await?
            .ok_or(UpdateError::Internal("sync_job_reload"))?;
        Ok(CheckoutSyncRecordOutcome {
            job: row.to_view()?,
            replayed: record.replayed,
        })
    }

    /// Enqueues a checkout sync job idempotently in its own transaction.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation/conflict/database failures.
    pub async fn enqueue(
        &self,
        input: &EnqueueCheckoutSyncRequest,
    ) -> Result<CheckoutSyncRecordOutcome, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let outcome = self.enqueue_in_tx(&mut tx, input).await?;
        tx.commit().await?;
        Ok(outcome)
    }

    /// Recovers expired running leases (bounded retry or terminal failure).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/event failures.
    pub async fn recover_expired(&self, now: OffsetDateTime) -> Result<Vec<Uuid>, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let ids = self.recover_expired_in_tx(&mut tx, now).await?;
        tx.commit().await?;
        Ok(ids)
    }

    async fn recover_expired_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: OffsetDateTime,
    ) -> Result<Vec<Uuid>, UpdateError> {
        let sql = format!(
            "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
             WHERE status = 'running' AND (lease_expires_at IS NULL OR lease_expires_at < $1) \
             ORDER BY lease_expires_at ASC NULLS FIRST, id ASC \
             LIMIT 100 FOR UPDATE SKIP LOCKED"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(now)
            .fetch_all(tx.as_mut())
            .await?;
        let mut recovered = Vec::with_capacity(rows.len());
        for row in &rows {
            let job = CheckoutSyncRow::from_row(row)?;
            self.fail_running_job_in_tx(
                tx,
                &job,
                "lease_expired",
                "Checkout sync lease expired before completion.",
                SyncFailureClass::Infrastructure,
                true,
                now,
            )
            .await?;
            recovered.push(job.id);
        }
        Ok(recovered)
    }

    /// Claims the next eligible queued checkout sync job for the worker's allowed projects.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/token/event failures.
    #[allow(clippy::too_many_lines)]
    pub async fn claim_next(
        &self,
        request: &ClaimCheckoutSyncRequest,
    ) -> Result<Option<ClaimedCheckoutSyncJob>, UpdateError> {
        if request.allowed_project_ids.is_empty() {
            return Ok(None);
        }
        let mut tx = self.pool.begin().await?;
        let _ = self.recover_expired_in_tx(&mut tx, request.now).await?;
        let select_sql = format!(
            "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
              WHERE status = 'queued' AND next_attempt_at <= $1 \
                AND project_id = ANY($2) \
                AND NOT EXISTS (SELECT FROM project_loops pl \
                    WHERE pl.project_id=checkout_sync_jobs.project_id \
                    AND pl.only_generation_job_id IS NOT NULL) \
              ORDER BY created_at ASC, id ASC \
             LIMIT 1 FOR UPDATE SKIP LOCKED"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(select_sql))
            .bind(request.now)
            .bind(request.allowed_project_ids.clone())
            .fetch_optional(tx.as_mut())
            .await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        let job = CheckoutSyncRow::from_row(&row)?;
        // A checkout lease can publish an earlier merge outside the command
        // queue. Serialize it with preview selection, including the first
        // transition of a project that does not yet have a loop row.
        if !checkout_permitted_in_tx(&mut tx, job.project_id).await? {
            tx.commit().await?;
            return Ok(None);
        }
        let lease_id = Uuid::now_v7();
        let lease_token = generate_session_token().map_err(|error| {
            tracing::error!(
                error = %redact_log_message(&error.to_string()),
                "failed to generate sync lease token"
            );
            UpdateError::Internal("sync_lease_token")
        })?;
        let lease_token_hash = hash_secret(&lease_token);
        let lease_expires_at = request.now + self.config.lease_ttl;
        let update_sql = format!(
            "UPDATE checkout_sync_jobs SET \
                 status = 'running', worker_id = $2, lease_id = $3, lease_token_hash = $4, \
                 lease_expires_at = $5, attempt = attempt + 1, \
                 claimed_at = COALESCE(claimed_at, $6), \
                 started_at = COALESCE(started_at, $6), \
                 updated_at = $6 \
             WHERE id = $1 AND status = 'queued' \
             RETURNING {SYNC_COLUMNS}"
        );
        let updated = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(job.id)
            .bind(request.worker_id)
            .bind(lease_id)
            .bind(&lease_token_hash)
            .bind(lease_expires_at)
            .bind(request.now)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(UpdateError::Conflict(
                "Checkout sync job was claimed concurrently.",
            ))?;
        let claimed = CheckoutSyncRow::from_row(&updated)?;
        let view = claimed.to_view()?;
        tx.commit().await?;
        Ok(Some(ClaimedCheckoutSyncJob {
            job: view,
            job_id: claimed.id,
            lease_token,
            lease_id,
            lease_expires_at,
        }))
    }

    /// Completes a claimed job with an idempotent worker result.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation, lease loss, conflicts or persistence failures.
    pub async fn complete(
        &self,
        input: &CompleteCheckoutSyncInput,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        self.complete_scoped(input, None).await
    }

    #[allow(clippy::too_many_lines)]
    async fn complete_scoped(
        &self,
        input: &CompleteCheckoutSyncInput,
        projects: Option<&[ProjectId]>,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let job = load_job_in_tx(&mut tx, input.job_id)
            .await?
            .ok_or(UpdateError::NotFound)?;
        if projects.is_some_and(|ids| !ids.contains(&ProjectId::from_uuid(job.project_id))) {
            return Err(UpdateError::NotFound);
        }
        let lease_matches = job.worker_id == Some(input.worker_id)
            && job.lease_id == Some(input.lease_id)
            && job
                .lease_token_hash
                .as_deref()
                .is_some_and(|stored| verify_hashed_secret(&input.lease_token, stored));
        let fingerprint = result_fingerprint(input);
        if job.status.is_terminal() {
            if !lease_matches {
                return Err(UpdateError::LeaseLost);
            }
            if job.result_fingerprint().as_ref() == Some(&fingerprint) {
                return Ok(CompleteCheckoutSyncOutcome {
                    job: job.to_view()?,
                    replayed: true,
                });
            }
            return Err(UpdateError::Conflict(
                "Checkout sync job is already finished with a different result.",
            ));
        }
        if job.status != CheckoutSyncStatus::Running {
            return Err(UpdateError::LeaseLost);
        }
        if !lease_matches {
            return Err(UpdateError::LeaseLost);
        }
        if job
            .lease_expires_at
            .is_none_or(|expires| expires < input.now)
        {
            return Err(UpdateError::LeaseLost);
        }
        let result_json = json!({
            "status": match input.status {
                CheckoutSyncResultStatus::Succeeded => "succeeded",
                CheckoutSyncResultStatus::Failed => "failed",
                CheckoutSyncResultStatus::Skipped => "skipped",
            },
            "remote_ref": input.remote_ref,
            "remote_head": input.remote_head,
            "error_code": input.error_code,
            "error_message": input.error_message.as_deref().map(|message| {
                atrium_core::redaction::RedactionConfig::default()
                    .with_max_chars(1000)
                    .redact_text(message)
            }),
            "classification": input.classification.or_else(|| {
                input.error_code.as_deref().map(|code| classify_sync_failure(code, input.retryable).0)
            }).map(SyncFailureClass::as_str),
            "retryable": input.retryable,
            "fingerprint": fingerprint,
        });
        match input.status {
            CheckoutSyncResultStatus::Succeeded => {
                let remote_head = input
                    .remote_head
                    .as_deref()
                    .map(|value| value.trim().to_ascii_lowercase())
                    .filter(|value| is_full_commit_oid(value))
                    .ok_or_else(|| {
                        UpdateError::Validation(vec![ValidationIssue::body(
                            "/remote_head",
                            "required",
                            "Succeeded sync results require a full remote head commit.",
                        )])
                    })?;
                let expected_ref = format!("refs/heads/{}", job.target_branch);
                let remote_ref = input
                    .remote_ref
                    .clone()
                    .unwrap_or_else(|| expected_ref.clone());
                if remote_ref != expected_ref {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/remote_ref",
                        "invalid_value",
                        "Remote ref must equal the target branch ref.",
                    )]));
                }
                let update_sql = format!(
                    "UPDATE checkout_sync_jobs SET \
                         status = 'succeeded', remote_ref = $2, remote_head = $3, result = $4, \
                         last_error_code = NULL, last_error_message = NULL, \
                         finished_at = $5, updated_at = $5 \
                     WHERE id = $1 AND status = 'running' \
                     RETURNING {SYNC_COLUMNS}"
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                    .bind(job.id)
                    .bind(&remote_ref)
                    .bind(&remote_head)
                    .bind(Json(result_json))
                    .bind(input.now)
                    .fetch_optional(tx.as_mut())
                    .await?
                    .ok_or(UpdateError::LeaseLost)?;
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    &mut tx,
                    &updated,
                    EVENT_SYNC_COMPLETED,
                    QueueActor::Worker(input.worker_id),
                    input.now,
                    json!({
                        "job_id": updated.id,
                        "project_id": updated.project_id,
                        "task_id": updated.task_id,
                        "run_id": updated.run_id,
                        "target_branch": updated.target_branch,
                        "target_commit": updated.target_commit,
                        "remote_ref": updated.remote_ref,
                        "remote_head": updated.remote_head,
                        "attempt": updated.attempt,
                        "status": updated.status.as_str(),
                    }),
                )
                .await?;
                // AT-S16: a confirmed checkout sync of the exact reviewed merge commit on the
                // default branch idempotently triggers alpha auto-deployments. Failures here
                // never undo the confirmed sync; they are logged and remain visible through the
                // environment deployment/provider state.
                if updated
                    .merge_commit
                    .as_deref()
                    .is_some_and(|commit| commit.eq_ignore_ascii_case(&remote_head))
                {
                    sqlx::query("SAVEPOINT atrium_alpha_auto_deploy")
                        .execute(tx.as_mut())
                        .await?;
                    match crate::environments::service::auto_deploy_alpha_after_checkout_sync_in_tx(
                        &mut tx,
                        &self.pool,
                        self.environment_providers.as_ref(),
                        updated.project_id,
                        updated.task_id,
                        updated.run_id,
                        &remote_head,
                        &updated.target_branch,
                        updated.remote_ref.as_deref().unwrap_or_default(),
                        input.now,
                    )
                    .await
                    {
                        Ok(_) => {
                            sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_deploy")
                                .execute(tx.as_mut())
                                .await?;
                        }
                        Err(error) => {
                            tracing::warn!(
                                error = %redact_log_message(&error.to_string()),
                                job_id = %updated.id,
                                "alpha auto deployment after checkout sync failed"
                            );
                            sqlx::query("ROLLBACK TO SAVEPOINT atrium_alpha_auto_deploy")
                                .execute(tx.as_mut())
                                .await?;
                            sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_deploy")
                                .execute(tx.as_mut())
                                .await?;
                        }
                    }
                }
                tx.commit().await?;
                Ok(CompleteCheckoutSyncOutcome {
                    job: updated.to_view()?,
                    replayed: false,
                })
            }
            CheckoutSyncResultStatus::Skipped => {
                let error_code = input
                    .error_code
                    .clone()
                    .unwrap_or_else(|| "no_remote_configured".to_owned());
                let message = input.error_message.as_deref().map_or_else(
                    || "No remote is configured; checkout sync is not applicable.".to_owned(),
                    |message| {
                        atrium_core::redaction::RedactionConfig::default()
                            .with_max_chars(1000)
                            .redact_text(message)
                    },
                );
                let update_sql = format!(
                    "UPDATE checkout_sync_jobs SET \
                         status = 'skipped', result = $2, last_error_code = $3, \
                         last_error_message = $4, finished_at = $5, updated_at = $5 \
                     WHERE id = $1 AND status = 'running' \
                     RETURNING {SYNC_COLUMNS}"
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                    .bind(job.id)
                    .bind(Json(result_json))
                    .bind(&error_code)
                    .bind(&message)
                    .bind(input.now)
                    .fetch_optional(tx.as_mut())
                    .await?
                    .ok_or(UpdateError::LeaseLost)?;
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    &mut tx,
                    &updated,
                    EVENT_SYNC_SKIPPED,
                    QueueActor::Worker(input.worker_id),
                    input.now,
                    json!({
                        "job_id": updated.id,
                        "project_id": updated.project_id,
                        "task_id": updated.task_id,
                        "run_id": updated.run_id,
                        "target_branch": updated.target_branch,
                        "target_commit": updated.target_commit,
                        "status": updated.status.as_str(),
                        "error_code": updated.last_error_code,
                    }),
                )
                .await?;
                tx.commit().await?;
                Ok(CompleteCheckoutSyncOutcome {
                    job: updated.to_view()?,
                    replayed: false,
                })
            }
            CheckoutSyncResultStatus::Failed => {
                let error_code = input
                    .error_code
                    .as_deref()
                    .map(str::trim)
                    .filter(|code| {
                        !code.is_empty()
                            && code.len() <= 128
                            && code.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
                            })
                    })
                    .ok_or_else(|| {
                        UpdateError::Validation(vec![ValidationIssue::body(
                            "/error_code",
                            "required",
                            "Failed sync results require a typed error code.",
                        )])
                    })?;
                let (derived_class, derived_retryable) =
                    classify_sync_failure(error_code, input.retryable);
                let classification = input.classification.unwrap_or(derived_class);
                let retryable = input.retryable
                    && derived_retryable
                    && classification == SyncFailureClass::Infrastructure;
                let message = input.error_message.as_deref().map_or_else(
                    || format!("Checkout sync failed ({error_code})."),
                    |message| {
                        atrium_core::redaction::RedactionConfig::default()
                            .with_max_chars(1000)
                            .redact_text(message)
                    },
                );
                // Persist result first through either retry or terminal transition.
                let result_json = json!({
                    "status": "failed",
                    "remote_ref": input.remote_ref,
                    "remote_head": input.remote_head,
                    "error_code": error_code,
                    "error_message": message,
                    "classification": classification.as_str(),
                    "retryable": retryable,
                    "fingerprint": fingerprint,
                });
                if retryable && job.attempt < job.max_attempts {
                    let next_attempt_at = input.now + self.config.retry_backoff;
                    let update_sql = format!(
                        "UPDATE checkout_sync_jobs SET \
                             status = 'queued', next_attempt_at = $2, \
                             worker_id = NULL, lease_id = NULL, lease_token_hash = NULL, \
                             lease_expires_at = NULL, last_error_code = $3, \
                             last_error_message = $4, result = $5, updated_at = $6 \
                         WHERE id = $1 AND status = 'running' \
                         RETURNING {SYNC_COLUMNS}"
                    );
                    let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                        .bind(job.id)
                        .bind(next_attempt_at)
                        .bind(error_code)
                        .bind(&message)
                        .bind(Json(result_json))
                        .bind(input.now)
                        .fetch_optional(tx.as_mut())
                        .await?
                        .ok_or(UpdateError::LeaseLost)?;
                    let updated = CheckoutSyncRow::from_row(&row)?;
                    emit_sync_transition_event(
                        &mut tx,
                        &updated,
                        EVENT_SYNC_RETRY_SCHEDULED,
                        QueueActor::Worker(input.worker_id),
                        input.now,
                        json!({
                            "job_id": updated.id,
                            "project_id": updated.project_id,
                            "task_id": updated.task_id,
                            "run_id": updated.run_id,
                            "target_branch": updated.target_branch,
                            "target_commit": updated.target_commit,
                            "attempt": updated.attempt,
                            "max_attempts": updated.max_attempts,
                            "next_attempt_at_ms": updated.next_attempt_at.unix_timestamp_nanos() / 1_000_000,
                            "error_code": error_code,
                            "failure_class": classification.as_str(),
                        }),
                    )
                    .await?;
                    tx.commit().await?;
                    return Ok(CompleteCheckoutSyncOutcome {
                        job: updated.to_view()?,
                        replayed: false,
                    });
                }
                let terminal_status = match classification {
                    SyncFailureClass::NeedsAttention => CheckoutSyncStatus::NeedsAttention,
                    SyncFailureClass::Skipped => CheckoutSyncStatus::Skipped,
                    SyncFailureClass::Infrastructure => CheckoutSyncStatus::Failed,
                };
                let update_sql = format!(
                    "UPDATE checkout_sync_jobs SET \
                         status = $2, result = $3, last_error_code = $4, \
                         last_error_message = $5, finished_at = $6, updated_at = $6 \
                     WHERE id = $1 AND status = 'running' \
                     RETURNING {SYNC_COLUMNS}"
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                    .bind(job.id)
                    .bind(terminal_status.as_str())
                    .bind(Json(result_json))
                    .bind(error_code)
                    .bind(&message)
                    .bind(input.now)
                    .fetch_optional(tx.as_mut())
                    .await?
                    .ok_or(UpdateError::LeaseLost)?;
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    &mut tx,
                    &updated,
                    if terminal_status == CheckoutSyncStatus::Skipped {
                        EVENT_SYNC_SKIPPED
                    } else {
                        EVENT_SYNC_FAILED
                    },
                    QueueActor::Worker(input.worker_id),
                    input.now,
                    json!({
                        "job_id": updated.id,
                        "project_id": updated.project_id,
                        "task_id": updated.task_id,
                        "run_id": updated.run_id,
                        "target_branch": updated.target_branch,
                        "target_commit": updated.target_commit,
                        "attempt": updated.attempt,
                        "max_attempts": updated.max_attempts,
                        "status": updated.status.as_str(),
                        "needs_attention": updated.status == CheckoutSyncStatus::NeedsAttention,
                        "error_code": error_code,
                        "failure_class": classification.as_str(),
                        "remote_unchanged": true,
                    }),
                )
                .await?;
                tx.commit().await?;
                Ok(CompleteCheckoutSyncOutcome {
                    job: updated.to_view()?,
                    replayed: false,
                })
            }
        }
    }

    /// Completes a job using the worker HTTP result DTO (validates the contract DTO first).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] for validation/lease/conflict/persistence failures.
    pub async fn complete_from_request(
        &self,
        job_id: Uuid,
        request: &WorkerCheckoutSyncResultRequest,
        now: OffsetDateTime,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        self.complete_scoped_request(job_id, request, now, None)
            .await
    }

    pub(super) async fn complete_scoped_request(
        &self,
        job_id: Uuid,
        request: &WorkerCheckoutSyncResultRequest,
        now: OffsetDateTime,
        projects: Option<&[ProjectId]>,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        request.validate().map_err(UpdateError::Validation)?;
        self.complete_scoped(
            &CompleteCheckoutSyncInput {
                job_id,
                worker_id: request.worker_id.as_uuid(),
                lease_id: request.lease_id.as_uuid(),
                lease_token: request.lease_token.clone(),
                status: request.status,
                remote_ref: request.remote_ref.clone(),
                remote_head: request.remote_head.clone(),
                error_code: request.error_code.clone(),
                error_message: request.error_message.clone(),
                classification: request.classification,
                retryable: request.retryable,
                now,
            },
            projects,
        )
        .await
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    async fn fail_running_job_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &CheckoutSyncRow,
        error_code: &str,
        message: &str,
        classification: SyncFailureClass,
        retryable: bool,
        now: OffsetDateTime,
    ) -> Result<(), UpdateError> {
        let redacted_message = atrium_core::redaction::RedactionConfig::default()
            .with_max_chars(1000)
            .redact_text(message);
        let result_json = json!({
            "status": "failed",
            "error_code": error_code,
            "error_message": redacted_message,
            "classification": classification.as_str(),
            "retryable": retryable,
            "fingerprint": json!({
                "status": "failed",
                "remote_ref": null,
                "remote_head": null,
                "error_code": error_code,
            }),
        });
        if retryable && job.attempt < job.max_attempts {
            let next_attempt_at = now + self.config.retry_backoff;
            let update_sql = format!(
                "UPDATE checkout_sync_jobs SET \
                     status = 'queued', next_attempt_at = $2, worker_id = NULL, lease_id = NULL, \
                     lease_token_hash = NULL, lease_expires_at = NULL, \
                     last_error_code = $3, last_error_message = $4, result = $5, updated_at = $6 \
                 WHERE id = $1 AND status = 'running' \
                 RETURNING {SYNC_COLUMNS}"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                .bind(job.id)
                .bind(next_attempt_at)
                .bind(error_code)
                .bind(&redacted_message)
                .bind(Json(result_json))
                .bind(now)
                .fetch_optional(tx.as_mut())
                .await?;
            if let Some(row) = row {
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    tx,
                    &updated,
                    EVENT_SYNC_RETRY_SCHEDULED,
                    QueueActor::System,
                    now,
                    json!({
                        "job_id": updated.id,
                        "project_id": updated.project_id,
                        "run_id": updated.run_id,
                        "attempt": updated.attempt,
                        "max_attempts": updated.max_attempts,
                        "next_attempt_at_ms": updated.next_attempt_at.unix_timestamp_nanos() / 1_000_000,
                        "error_code": error_code,
                        "failure_class": classification.as_str(),
                    }),
                )
                .await?;
            }
        } else {
            let terminal_status = match classification {
                SyncFailureClass::NeedsAttention => CheckoutSyncStatus::NeedsAttention,
                SyncFailureClass::Skipped => CheckoutSyncStatus::Skipped,
                SyncFailureClass::Infrastructure => CheckoutSyncStatus::Failed,
            };
            let update_sql = format!(
                "UPDATE checkout_sync_jobs SET \
                     status = $2, result = $3, last_error_code = $4, \
                     last_error_message = $5, finished_at = $6, updated_at = $6 \
                 WHERE id = $1 AND status = 'running' \
                 RETURNING {SYNC_COLUMNS}"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                .bind(job.id)
                .bind(terminal_status.as_str())
                .bind(Json(result_json))
                .bind(error_code)
                .bind(&redacted_message)
                .bind(now)
                .fetch_optional(tx.as_mut())
                .await?;
            if let Some(row) = row {
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    tx,
                    &updated,
                    EVENT_SYNC_FAILED,
                    QueueActor::System,
                    now,
                    json!({
                        "job_id": updated.id,
                        "project_id": updated.project_id,
                        "run_id": updated.run_id,
                        "attempt": updated.attempt,
                        "max_attempts": updated.max_attempts,
                        "status": updated.status.as_str(),
                        "needs_attention": updated.status == CheckoutSyncStatus::NeedsAttention,
                        "error_code": error_code,
                        "failure_class": classification.as_str(),
                        "remote_unchanged": true,
                    }),
                )
                .await?;
            }
        }
        Ok(())
    }

    /// Loads one checkout sync job view.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn get_job(&self, job_id: Uuid) -> Result<Option<CheckoutSyncJobView>, UpdateError> {
        let sql = format!("SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs WHERE id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(job_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref()
            .map(CheckoutSyncRow::from_row)
            .transpose()?
            .map(|job| job.to_view())
            .transpose()
    }

    /// Lists recent checkout sync jobs newest-first (bounded).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn list_jobs(&self, limit: u32) -> Result<Vec<CheckoutSyncJobView>, UpdateError> {
        let limit = i64::from(limit.clamp(1, 200));
        let sql = format!(
            "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
             ORDER BY created_at DESC, id DESC LIMIT $1"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        let mut views = Vec::with_capacity(rows.len());
        for row in &rows {
            views.push(CheckoutSyncRow::from_row(row)?.to_view()?);
        }
        Ok(views)
    }

    /// Looks up a job by its idempotency key (tests/diagnostics).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn find_by_idempotency_key(
        &self,
        idempotency_key: &str,
    ) -> Result<Option<CheckoutSyncJobView>, UpdateError> {
        let sql =
            format!("SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs WHERE idempotency_key = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(idempotency_key)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref()
            .map(CheckoutSyncRow::from_row)
            .transpose()?
            .map(|job| job.to_view())
            .transpose()
    }
}

async fn load_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job_id: Uuid,
) -> Result<Option<CheckoutSyncRow>, UpdateError> {
    let sql = format!("SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs WHERE id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .fetch_optional(tx.as_mut())
        .await?;
    row.as_ref().map(CheckoutSyncRow::from_row).transpose()
}

fn result_fingerprint(input: &CompleteCheckoutSyncInput) -> Value {
    let status = match input.status {
        CheckoutSyncResultStatus::Succeeded => "succeeded",
        CheckoutSyncResultStatus::Failed => "failed",
        CheckoutSyncResultStatus::Skipped => "skipped",
    };
    json!({
        "status": status,
        "remote_ref": input.remote_ref,
        "remote_head": input.remote_head,
        "error_code": input.error_code,
    })
}

#[allow(clippy::too_many_arguments)]
async fn emit_sync_transition_event(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
    event_type: &str,
    actor: QueueActor,
    now: OffsetDateTime,
    payload: Value,
) -> Result<(), UpdateError> {
    let event = NewEvent::new(event_type, Some(job.project_id), actor, payload, now)
        .with_links(job.task_id, job.run_id, job.worker_id)
        .with_resource("checkout_sync_job", job.id.to_string(), None);
    append_event_in_tx(tx, &event).await?;
    record_audit_in_tx(
        tx,
        actor,
        event_type,
        Some(job.project_id),
        "checkout_sync_job",
        job.id,
        json!({
            "job_id": job.id,
            "project_id": job.project_id,
            "task_id": job.task_id,
            "run_id": job.run_id,
            "target_branch": job.target_branch,
            "target_commit": job.target_commit,
            "status": job.status.as_str(),
            "attempt": job.attempt,
            "remote_ref": job.remote_ref,
            "remote_head": job.remote_head,
            "error_code": job.last_error_code,
            "error_message": job.last_error_message,
        }),
    )
    .await?;
    Ok(())
}

/// Convenience helper for tests/tools converting a UUID job id string.
///
/// # Errors
///
/// Returns [`UpdateError::NotFound`] for malformed ids.
pub fn parse_job_id(value: &str) -> Result<Uuid, UpdateError> {
    Uuid::parse_str(value).map_err(|_| UpdateError::NotFound)
}
