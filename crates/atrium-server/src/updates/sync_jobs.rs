//! Durable checkout-sync outbox/jobs and worker claim/result service (P3-09).
//!
//! A successful server-authorised P2-06 `merge_run` completion records one durable
//! `checkout_sync_jobs` row keyed uniquely by project/run/merge commit (idempotent replay returns
//! the existing row without duplicate events/audit). Workers claim eligible jobs for their
//! allowed projects, push the exact reviewed commit to the configured non-protected default branch
//! without force, and report evidence/typed failures. Infrastructure failures retry on a bounded
//! budget without touching task attempts; diverged/non-fast-forward/conflict/unsafe-config
//! failures become `needs_attention`; missing remote configuration is
//! recorded as `skipped`/not-applicable.

use atrium_contracts::ids::{ProjectId, RunId, TaskId, WorkerId};
use atrium_contracts::updates::{
    CheckoutSyncJobView, CheckoutSyncMode, CheckoutSyncPhase, CheckoutSyncResultStatus,
    CheckoutSyncStatus, GiteaPullRequestConfig, ProjectCheckoutSyncConfig, SyncFailureClass,
    WorkerCheckoutSyncResultRequest, checkout_sync_idempotency_key, classify_sync_failure,
    gitea_repository_matches_git_url, is_full_commit_oid, parse_project_checkout_sync_config,
    protected_integration_branch_name, validate_protected_integration_branches,
    validate_sync_branch,
};
use atrium_contracts::validation::{Validate, ValidationIssue, is_valid_repository_url};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Acquire, PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use std::sync::Arc;

use crate::api::http::timestamp_from_datetime;
use crate::audit::redact_log_message;
use crate::auth::{generate_session_token, hash_secret, verify_hashed_secret};
use crate::environments::EnvironmentProviderRegistry;
use crate::environments::provider::{ProviderError, ProviderSecretBinding};
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::queue::{
    CommandCompletionStatus, CommandKind, CompletionContext, QueueActor, QueueError,
};
use crate::tokens::grant::{Check, CheckoutGrant, Credential};
use crate::updates::error::UpdateError;
use crate::updates::gitea_pr::{
    GiteaPullRequest, GiteaPullRequestClient, config_has_owner_authorized_binding,
    load_active_secret_bindings_in_tx,
};

const SYNC_COLUMNS: &str = concat!(
    "id, project_id, task_id, run_id, target_branch, target_commit, merge_commit, status, ",
    "idempotency_key, attempt, max_attempts, next_attempt_at, worker_id, lease_id, ",
    "lease_token_hash, lease_expires_at, remote_ref, remote_head, last_error_code, ",
    "last_error_message, result, claimed_at, started_at, finished_at, created_at, updated_at, ",
    "sync_mode, sync_phase, integration_branch, protected_base_branch, sync_config, ",
    "pull_request_number, pull_request_url, integration_head, local_merge_commit, ",
    "remote_merge_commit, auto_merge, auto_merge_armed, merge_verified_at, source_repository_url, ",
    "reviewed_base_commit, reviewed_head_commit"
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
/// Event type emitted when the server created a pull request for a protected integration branch.
pub const EVENT_PR_CREATED: &str = "checkout.pull_request_created";
/// Event type emitted when a protected integration job is waiting for its Gitea pull request.
pub const EVENT_SYNC_AWAITING_MERGE: &str = "checkout.sync_awaiting_merge";
/// Event type emitted when the server verified the actual Gitea pull request merge.
pub const EVENT_PR_MERGED: &str = "checkout.pull_request_merged";
/// Event type emitted when Gitea rejected arming native auto-merge (for example failed required CI).
pub const EVENT_PR_MERGE_REJECTED: &str = "checkout.pull_request_merge_rejected";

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
    sync_mode: CheckoutSyncMode,
    sync_phase: CheckoutSyncPhase,
    integration_branch: Option<String>,
    protected_base_branch: Option<String>,
    sync_config: Option<Value>,
    pull_request_number: Option<i64>,
    pull_request_url: Option<String>,
    integration_head: Option<String>,
    local_merge_commit: Option<String>,
    remote_merge_commit: Option<String>,
    auto_merge: bool,
    auto_merge_armed: bool,
    merge_verified_at: Option<OffsetDateTime>,
    source_repository_url: Option<String>,
    reviewed_base_commit: Option<String>,
    reviewed_head_commit: Option<String>,
}

impl CheckoutSyncRow {
    fn from_row(row: &sqlx::postgres::PgRow) -> Result<Self, UpdateError> {
        let status_raw: String = row.try_get("status")?;
        let status =
            CheckoutSyncStatus::parse(&status_raw).ok_or(UpdateError::Internal("sync_status"))?;
        let sync_mode_raw: String = row.try_get("sync_mode")?;
        let sync_mode =
            CheckoutSyncMode::parse(&sync_mode_raw).ok_or(UpdateError::Internal("sync_mode"))?;
        let sync_phase_raw: String = row.try_get("sync_phase")?;
        let sync_phase =
            CheckoutSyncPhase::parse(&sync_phase_raw).ok_or(UpdateError::Internal("sync_phase"))?;
        let result: Option<Json<Value>> = row.try_get("result")?;
        let sync_config: Option<Json<Value>> = row.try_get("sync_config")?;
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
            sync_mode,
            sync_phase,
            integration_branch: row.try_get("integration_branch")?,
            protected_base_branch: row.try_get("protected_base_branch")?,
            sync_config: sync_config.map(|value| value.0),
            pull_request_number: row.try_get("pull_request_number")?,
            pull_request_url: row.try_get("pull_request_url")?,
            integration_head: row.try_get("integration_head")?,
            local_merge_commit: row.try_get("local_merge_commit")?,
            remote_merge_commit: row.try_get("remote_merge_commit")?,
            auto_merge: row.try_get("auto_merge")?,
            auto_merge_armed: row.try_get("auto_merge_armed")?,
            merge_verified_at: row.try_get("merge_verified_at")?,
            source_repository_url: row.try_get("source_repository_url")?,
            reviewed_base_commit: row.try_get("reviewed_base_commit")?,
            reviewed_head_commit: row.try_get("reviewed_head_commit")?,
        })
    }

    fn protected_config(&self) -> Option<ProjectCheckoutSyncConfig> {
        self.sync_config
            .as_ref()
            .and_then(|value| serde_json::from_value(value.clone()).ok())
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
            sync_mode: self.sync_mode,
            sync_phase: self.sync_phase,
            integration_branch: self.integration_branch.clone(),
            protected_base_branch: self.protected_base_branch.clone(),
            pull_request_number: self
                .pull_request_number
                .and_then(|number| u64::try_from(number).ok()),
            pull_request_url: self.pull_request_url.clone(),
            local_merge_commit: self.local_merge_commit.clone(),
            remote_merge_commit: self.remote_merge_commit.clone(),
            reviewed_base_commit: self.reviewed_base_commit.clone(),
            reviewed_head_commit: self.reviewed_head_commit.clone(),
            auto_merge: self.auto_merge,
            auto_merge_armed: self.auto_merge_armed,
            merge_verified_at: self
                .merge_verified_at
                .map(timestamp_from_datetime)
                .transpose()?,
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

    // The caller holds the job lock. Use the same ordered audit check as
    // direct delivery, observed push ancestry and independent acceptance.
    async fn receipts_match(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<bool, UpdateError> {
        Ok(sqlx::query_scalar(
            "SELECT checkout_receipts_match(j) FROM checkout_sync_jobs j WHERE j.id=$1",
        )
        .bind(self.id)
        .fetch_one(tx.as_mut())
        .await?)
    }
}

pub(crate) enum CheckoutAction {
    /// Recheck the deploy flag under lock immediately before issuing the lease.
    NewLease,
    /// An automatic provider operation completed in this transaction.
    Provider,
    /// The drain counts an existing poll and allows it to finish.
    FinishPoll,
}

/// Sync has its own lifecycle after a reviewed merge. Explicit preview
/// selection holds it even after the preview stops. A drain stops new work
/// and serializes with the transaction on the project loop.
pub(crate) async fn checkout_permitted_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    action: CheckoutAction,
) -> Result<bool, sqlx::Error> {
    let allowed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM projects p JOIN project_loops l ON l.project_id=p.id
            WHERE p.id=$1 AND p.status='active' AND p.deleted_at IS NULL
              AND l.only_generation_job_id IS NULL AND ($2 OR l.state<>'draining')
            FOR KEY SHARE OF p SKIP LOCKED FOR SHARE OF l SKIP LOCKED)",
    )
    .bind(project_id)
    .bind(matches!(action, CheckoutAction::FinishPoll))
    .fetch_one(tx.as_mut())
    .await?;
    if allowed && matches!(action, CheckoutAction::Provider) {
        return crate::supervisor::service::begin_automatic_delivery_in_tx(tx).await;
    }
    Ok(allowed)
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
pub async fn record_checkout_sync_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    input: &RecordCheckoutSyncInput,
) -> Result<CheckoutSyncRecordOutcome, QueueError> {
    let limit = i32::try_from(DEFAULT_SYNC_MAX_ATTEMPTS)
        .map_err(|_| QueueError::Internal("sync_max_attempts"))?;
    record_with_limit(tx, input, limit).await
}

// The first audit records the actual policy, including custom retry limits.
// Replaying a merge through a differently configured service retains that policy.
#[allow(clippy::too_many_lines)]
async fn record_with_limit(
    tx: &mut Transaction<'_, Postgres>,
    input: &RecordCheckoutSyncInput,
    max_attempts: i32,
) -> Result<CheckoutSyncRecordOutcome, QueueError> {
    let merge_commit = input.merge_commit.trim().to_ascii_lowercase();
    if !is_full_commit_oid(&merge_commit) {
        return Err(QueueError::Validation(
            "Merge commit must be a full 40 or 64 hex commit id.",
        ));
    }
    let project =
        sqlx::query("SELECT default_branch, repository_url, settings FROM projects WHERE id = $1")
            .bind(input.project_id)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(QueueError::NotFound("project"))?;
    let default_branch: String = project.try_get("default_branch")?;
    let repository_url: Option<String> = project.try_get("repository_url")?;
    let settings: Json<Value> = project.try_get("settings")?;
    validate_sync_branch(&default_branch, &default_branch).map_err(|_| {
        QueueError::Conflict("Checkout sync target branch is protected or invalid.")
    })?;
    let protected_config = match &settings.0 {
        Value::Object(settings_map) => parse_project_checkout_sync_config(settings_map)
            .map_err(|_| QueueError::Conflict("Checkout sync project settings are invalid."))?,
        _ => None,
    };
    let mut sync_mode = CheckoutSyncMode::Direct;
    let mut integration_branch: Option<String> = None;
    let mut protected_base_branch: Option<String> = None;
    let mut sync_config: Option<Value> = None;
    let mut auto_merge = false;
    let mut reviewed_base_commit: Option<String> = None;
    let mut reviewed_head_commit: Option<String> = None;
    if let Some(config) = &protected_config
        && config.mode == CheckoutSyncMode::ProtectedIntegration
    {
        let gitea = config.gitea.as_ref().ok_or(QueueError::Conflict(
            "Protected integration sync requires Gitea pull-request configuration.",
        ))?;
        let branch = protected_integration_branch_name(
            config.integration_branch_prefix.as_deref(),
            &merge_commit,
        )
        .map_err(|(_, message)| QueueError::Conflict(message))?;
        validate_protected_integration_branches(&default_branch, &branch)
            .map_err(|(_, message)| QueueError::Conflict(message))?;
        let encoded = serde_json::to_value(config)
            .map_err(|_| QueueError::Conflict("Checkout sync project settings are invalid."))?;
        sync_mode = CheckoutSyncMode::ProtectedIntegration;
        integration_branch = Some(branch);
        protected_base_branch = Some(default_branch.clone());
        sync_config = Some(encoded);
        auto_merge = gitea.auto_merge;
        let run_evidence = sqlx::query(
            "SELECT r.base_commit, r.head_commit FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE r.id = $1 AND t.project_id = $2 AND t.deleted_at IS NULL",
        )
        .bind(input.run_id)
        .bind(input.project_id)
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some(row) = run_evidence {
            reviewed_base_commit = normalized_oid(row.try_get::<Option<String>, _>("base_commit")?);
            reviewed_head_commit = normalized_oid(row.try_get::<Option<String>, _>("head_commit")?);
        }
    }
    let idempotency_key = checkout_sync_idempotency_key(
        ProjectId::from_uuid(input.project_id),
        RunId::from_uuid(input.run_id),
        &merge_commit,
    );
    // Older projects could store credentials in their remote. Do not copy
    // them into new jobs, responses or audit, even for direct checkout.
    let configured_url = repository_url
        .as_deref()
        .filter(|value| !value.trim().is_empty());
    let source_repository_url = configured_url.filter(|value| is_valid_repository_url(value));
    let (initial_status, initial_error) = match configured_url {
        Some(_) if source_repository_url.is_none() => (
            CheckoutSyncStatus::NeedsAttention,
            Some(UNSAFE_REPOSITORY_URL),
        ),
        Some(_) => (CheckoutSyncStatus::Queued, None),
        None => (
            CheckoutSyncStatus::Skipped,
            Some((
                "no_remote_configured",
                "No project remote is configured; checkout sync is not applicable.",
            )),
        ),
    };
    let job_id = Uuid::now_v7();
    // The unique key serializes concurrent inserts. Also check the permanent
    // history: losing the row or its lookup key must never authorize a second
    // publication of the same merge.
    let insert_sql = format!(
        "INSERT INTO checkout_sync_jobs ( \
             id, project_id, task_id, run_id, target_branch, target_commit, merge_commit, \
             status, idempotency_key, attempt, max_attempts, next_attempt_at, \
             last_error_code, last_error_message, created_at, updated_at, finished_at, \
             sync_mode, sync_phase, integration_branch, protected_base_branch, sync_config, \
             auto_merge, source_repository_url, reviewed_base_commit, reviewed_head_commit \
         ) SELECT $1, $2, $3, $4, $5, $6, $6, $7, $8, 0, $9, $10, $11, $12, $10, $10, $13, \
                  $14, 'push', $15, $16, $17, $18, $19, $20, $21 \
           WHERE NOT EXISTS (SELECT FROM audit_events WHERE target_type='checkout_sync_job' \
               AND outcome='success' AND project_id=$2 AND metadata->>'run_id'=$4::uuid::text \
               AND metadata->>'target_commit'=$6) \
         ON CONFLICT (idempotency_key) DO NOTHING \
         RETURNING {SYNC_COLUMNS}"
    );
    let finished_at = initial_status.is_terminal().then_some(input.now);
    let row = sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(job_id)
        .bind(input.project_id)
        .bind(input.task_id)
        .bind(input.run_id)
        .bind(&default_branch)
        .bind(&merge_commit)
        .bind(initial_status.as_str())
        .bind(&idempotency_key)
        .bind(max_attempts)
        .bind(input.now)
        .bind(initial_error.map(|(code, _)| code))
        .bind(initial_error.map(|(_, message)| message))
        .bind(finished_at)
        .bind(sync_mode.as_str())
        .bind(integration_branch.as_deref())
        .bind(protected_base_branch.as_deref())
        .bind(sync_config.clone().map(Json))
        .bind(auto_merge)
        .bind(source_repository_url)
        .bind(reviewed_base_commit.as_deref())
        .bind(reviewed_head_commit.as_deref())
        .fetch_optional(tx.as_mut())
        .await?;
    let (job, replayed) = if let Some(row) = row {
        (
            CheckoutSyncRow::from_row(&row)
                .map_err(|_| QueueError::Internal("checkout sync row"))?,
            false,
        )
    } else {
        let mismatch =
            || QueueError::IdempotencyConflict("Checkout sync history does not match the merge.");
        let existing = load_by_idempotency_key_in_tx(tx, &idempotency_key)
            .await?
            .ok_or_else(mismatch)?;
        if existing.project_id != input.project_id
            || existing.task_id != input.task_id
            || existing.run_id != Some(input.run_id)
            || existing.target_commit != merge_commit
            || !existing.receipts_match(tx).await?
        {
            return Err(mismatch());
        }
        (existing, true)
    };
    if !replayed {
        emit_sync_transition_event(
            tx,
            &job,
            match job.status {
                CheckoutSyncStatus::Skipped => EVENT_SYNC_SKIPPED,
                CheckoutSyncStatus::NeedsAttention => EVENT_SYNC_FAILED,
                _ => EVENT_SYNC_REQUESTED,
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
                "sync_mode": job.sync_mode.as_str(),
                "sync_phase": job.sync_phase.as_str(),
                "integration_branch": job.integration_branch,
                "protected_base_branch": job.protected_base_branch,
                "status": job.status.as_str(),
                "needs_attention": job.status == CheckoutSyncStatus::NeedsAttention,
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
    let sql = format!(
        "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs WHERE idempotency_key = $1 FOR UPDATE"
    );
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
    /// Authorized project repository URL bound to the dispatch.
    pub repository_url: String,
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

pub use atrium_contracts::updates::ProtectedIntegrationReconcileReport;

enum ProtectedReconcileOutcome {
    Merged,
    Rejected,
    NeedsAttention,
    Pending,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CheckoutSyncEvidence {
    integration_branch: Option<String>,
    local_merge_commit: Option<String>,
    remote_merge_commit: Option<String>,
    ancestry_verified: bool,
}

/// PostgreSQL-backed checkout sync job service.
#[derive(Debug, Clone)]
pub struct CheckoutSyncService {
    pool: PgPool,
    config: CheckoutSyncConfig,
    environment_providers: Arc<EnvironmentProviderRegistry>,
    gitea_pull_requests: Arc<GiteaPullRequestClient>,
}

impl CheckoutSyncService {
    /// Creates a service with default config and operational environment provider registry.
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            config: CheckoutSyncConfig::default(),
            environment_providers: Arc::new(EnvironmentProviderRegistry::default()),
            gitea_pull_requests: Arc::new(GiteaPullRequestClient::default()),
        }
    }

    /// Creates a service with explicit config and operational environment provider registry.
    #[must_use]
    pub fn with_config(pool: PgPool, config: CheckoutSyncConfig) -> Self {
        Self {
            pool,
            config,
            environment_providers: Arc::new(EnvironmentProviderRegistry::default()),
            gitea_pull_requests: Arc::new(GiteaPullRequestClient::default()),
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
            gitea_pull_requests: Arc::new(GiteaPullRequestClient::default()),
        }
    }

    /// Creates a service with explicit environment providers and Gitea pull-request client.
    #[must_use]
    pub fn with_gitea_pull_requests(
        pool: PgPool,
        environment_providers: EnvironmentProviderRegistry,
        gitea_pull_requests: GiteaPullRequestClient,
    ) -> Self {
        Self {
            pool,
            config: CheckoutSyncConfig::default(),
            environment_providers: Arc::new(environment_providers),
            gitea_pull_requests: Arc::new(gitea_pull_requests),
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
        Ok(record_with_limit(
            tx,
            &RecordCheckoutSyncInput {
                project_id: input.project_id,
                task_id: input.task_id,
                run_id: input.run_id,
                merge_commit: input.merge_commit.clone(),
                actor: input.actor,
                now: input.now,
            },
            max_attempts,
        )
        .await?)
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
        let ids = self.recover_expired_in_tx(&mut tx, now, None).await?;
        tx.commit().await?;
        Ok(ids)
    }

    async fn recover_expired_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: OffsetDateTime,
        allowed_projects: Option<&[Uuid]>,
    ) -> Result<Vec<Uuid>, UpdateError> {
        let sql = format!(
            "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
             WHERE status = 'running' AND (lease_expires_at IS NULL OR lease_expires_at <= $1) \
               AND ($2::uuid[] IS NULL OR project_id=ANY($2)) \
             ORDER BY lease_expires_at ASC NULLS FIRST, id ASC \
             LIMIT 100 FOR UPDATE SKIP LOCKED"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(now)
            .bind(allowed_projects)
            .fetch_all(tx.as_mut())
            .await?;
        let mut recovered = Vec::with_capacity(rows.len());
        for row in &rows {
            let job = CheckoutSyncRow::from_row(row)?;
            if !job.receipts_match(tx).await? {
                hold_unverified_checkout(tx, &job, now).await?;
                recovered.push(job.id);
                continue;
            }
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
    pub async fn claim_next(
        &self,
        request: &ClaimCheckoutSyncRequest,
    ) -> Result<Option<ClaimedCheckoutSyncJob>, UpdateError> {
        self.claim_for_worker(request, false, None).await
    }

    // The feature bit must be present on this particular claim. A previous
    // registration is not enough after a worker downgrade.
    #[allow(clippy::too_many_lines)]
    pub(super) async fn claim_for_worker(
        &self,
        request: &ClaimCheckoutSyncRequest,
        supports_protected: bool,
        access: Option<(&Credential, Duration)>,
    ) -> Result<Option<ClaimedCheckoutSyncJob>, UpdateError> {
        if request.allowed_project_ids.is_empty() {
            return Ok(None);
        }
        let mut tx = self.pool.begin().await?;
        if crate::supervisor::deploy_draining_in_tx(&mut tx).await? {
            return Ok(None);
        }
        // All callers, including the server's own queue interface, serialize
        // against scheduling and revocation. A second statement sees updates
        // that committed just before the worker lock was acquired.
        let heartbeat = sqlx::query_scalar::<_, OffsetDateTime>(
            "SELECT last_heartbeat_at FROM workers
             WHERE id=$1 AND revoked_at IS NULL AND last_heartbeat_at IS NOT NULL
               AND status IN ('idle','busy','degraded') FOR SHARE SKIP LOCKED",
        )
        .bind(request.worker_id)
        .fetch_optional(tx.as_mut())
        .await?;
        let Some(heartbeat) = heartbeat else {
            return Ok(None);
        };
        let offline_after =
            access.map_or(crate::queue::DEFAULT_WORKER_OFFLINE_AFTER, |(_, ttl)| ttl);
        let heartbeat_until = heartbeat.saturating_add(offline_after);
        let now = || access.map_or(request.now, |(credential, _)| credential.now());
        if now() >= heartbeat_until
            || sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM active_worker_updates WHERE worker_id=$1)",
            )
            .bind(request.worker_id)
            .fetch_one(tx.as_mut())
            .await?
        {
            return Ok(None);
        }
        let grant = if let Some((credential, _)) = access {
            let Some(grant) = credential
                .lock_checkout(
                    tx.as_mut(),
                    request.worker_id,
                    &request.allowed_project_ids,
                    Check::Claim,
                )
                .await?
            else {
                return Ok(None);
            };
            Some(grant)
        } else {
            None
        };
        // A later heartbeat gap must never shorten an already issued lease.
        let expired =
            || now() >= heartbeat_until || grant.as_ref().is_some_and(CheckoutGrant::expired);
        let projects = grant
            .as_ref()
            .map_or(&request.allowed_project_ids, |g| &g.projects);
        self.recover_expired_in_tx(&mut tx, request.now, Some(projects))
            .await?;
        // A second reviewed task can be based on a local merge that is still
        // waiting for its own PR. The worker must refuse to publish that base
        // until it is on the remote. Wait here without taking a lease, while
        // leaving independent jobs and the parent's verification eligible.
        let select_sql = format!(
            "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
              WHERE status = 'queued' AND next_attempt_at <= $1 \
                AND project_id = ANY($2) \
                AND ($3 OR sync_mode = 'direct') \
                AND id <> ALL($4::uuid[]) \
                AND NOT EXISTS (SELECT FROM checkout_sync_jobs parent \
                    WHERE checkout_sync_jobs.sync_mode='protected_integration' \
                      AND checkout_sync_jobs.sync_phase='push' \
                      AND parent.project_id=checkout_sync_jobs.project_id \
                      AND parent.target_branch=checkout_sync_jobs.target_branch \
                      AND parent.target_commit=checkout_sync_jobs.reviewed_base_commit \
                      AND parent.id<>checkout_sync_jobs.id \
                      AND parent.status IN ('queued','running','awaiting_merge')) \
                AND EXISTS (SELECT FROM projects p WHERE p.id=checkout_sync_jobs.project_id \
                    AND p.status='active' AND p.deleted_at IS NULL) \
                AND EXISTS (SELECT FROM project_loops pl \
                    WHERE pl.project_id=checkout_sync_jobs.project_id \
                    AND pl.only_generation_job_id IS NULL AND pl.state<>'draining') \
              ORDER BY created_at ASC, id ASC \
             LIMIT 1 FOR UPDATE SKIP LOCKED"
        );
        let mut deferred = Vec::<Uuid>::new();
        loop {
            // A locked review or binding belongs to this job. Release all
            // its locks, then consider independent work in the same claim.
            let mut check = tx.begin().await?;
            let row = sqlx::query(sqlx::AssertSqlSafe(select_sql.clone()))
                .bind(request.now)
                .bind(projects)
                .bind(supports_protected)
                .bind(&deferred)
                .fetch_optional(check.as_mut())
                .await?;
            let Some(row) = row else {
                check.rollback().await?;
                if expired() {
                    return Ok(None);
                }
                tx.commit().await?;
                return Ok(None);
            };
            let job = CheckoutSyncRow::from_row(&row)?;
            // A checkout lease can publish an earlier merge outside the command
            // queue. Serialize it with preview selection and owner policy changes.
            if !checkout_permitted_in_tx(&mut check, job.project_id, CheckoutAction::NewLease)
                .await?
            {
                check.rollback().await?;
                deferred.push(job.id);
                continue;
            }
            let repository_url = match validate_claimable_sync_job_in_tx(&mut check, &job).await {
                Ok(Ok(repository_url)) => repository_url,
                Ok(Err((code, message))) => {
                    mark_job_needs_attention_in_tx(&mut check, &job, code, message, request.now)
                        .await?;
                    check.commit().await?;
                    continue;
                }
                Err(UpdateError::Database(error))
                    if crate::queue::error::lock_unavailable(&error) =>
                {
                    check.rollback().await?;
                    deferred.push(job.id);
                    continue;
                }
                Err(error) => return Err(error),
            };
            check.commit().await?;
            let lease_id = Uuid::now_v7();
            let lease_token = generate_session_token().map_err(|error| {
                tracing::error!(
                    error = %redact_log_message(&error.to_string()),
                    "failed to generate sync lease token"
                );
                UpdateError::Internal("sync_lease_token")
            })?;
            let lease_token_hash = hash_secret(&lease_token);
            let lease_end = request.now + self.config.lease_ttl;
            let lease_expires_at = grant.as_ref().map_or(lease_end, |g| g.deadline(lease_end));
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
            // A lease can cause an external Git write even if the worker
            // disappears before it reports anything. Keep the claim durable.
            audit_sync_transition(
                &mut tx,
                &claimed,
                "checkout.sync_claimed",
                QueueActor::Worker(request.worker_id),
            )
            .await?;
            let view = claimed.to_view()?;
            if !crate::queue::claim::deploy_permits_dispatch(&mut tx).await?
                || expired()
                || now() >= lease_expires_at
            {
                return Ok(None);
            }
            tx.commit().await?;
            return Ok(Some(ClaimedCheckoutSyncJob {
                job: view,
                job_id: claimed.id,
                lease_token,
                lease_id,
                lease_expires_at,
                repository_url,
            }));
        }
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
        Box::pin(self.complete_scoped(input, None, &CheckoutSyncEvidence::default())).await
    }

    async fn complete_scoped(
        &self,
        input: &CompleteCheckoutSyncInput,
        access: Option<(&Credential, &[ProjectId])>,
        evidence: &CheckoutSyncEvidence,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let job = load_job_in_tx(&mut tx, input.job_id)
            .await?
            .ok_or(UpdateError::NotFound)?;
        let grant = if let Some((credential, projects)) = access {
            if !projects.contains(&ProjectId::from_uuid(job.project_id)) {
                return Err(UpdateError::NotFound);
            }
            Some(
                credential
                    .lock_checkout(
                        tx.as_mut(),
                        input.worker_id,
                        &[job.project_id],
                        Check::Delivery,
                    )
                    .await?
                    .ok_or(UpdateError::NotFound)?,
            )
        } else {
            None
        };
        // A terminal replay still needs the original request's authority.
        // Only a new transition needs a live lease. Check the original row
        // even after a retry has cleared the lease inside this transaction.
        let current = || {
            if grant.as_ref().is_some_and(CheckoutGrant::expired) {
                return Err(UpdateError::NotFound);
            }
            let now = grant.as_ref().map_or(input.now, |g| g.clock.now());
            if job.status == CheckoutSyncStatus::Running
                && job.lease_expires_at.is_none_or(|end| end <= now)
            {
                return Err(UpdateError::LeaseLost);
            }
            Ok(())
        };
        current()?;
        let mut pending = Vec::new();
        let outcome = Box::pin(self.apply_report_in_tx(
            &mut tx,
            &job,
            input,
            evidence,
            grant.as_ref(),
            &mut pending,
        ))
        .await;
        current()?;
        let outcome = outcome?;
        tx.commit().await?;
        for environment in pending {
            crate::environments::service::resume_pending_alpha(
                &self.pool,
                self.environment_providers.as_ref(),
                job.project_id,
                environment,
                input.now,
            )
            .await;
        }
        Ok(outcome)
    }

    #[allow(clippy::too_many_lines)]
    async fn apply_report_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &CheckoutSyncRow,
        input: &CompleteCheckoutSyncInput,
        evidence: &CheckoutSyncEvidence,
        grant: Option<&CheckoutGrant>,
        pending: &mut Vec<Uuid>,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        let lease_matches = job.worker_id == Some(input.worker_id)
            && job.lease_id == Some(input.lease_id)
            && job
                .lease_token_hash
                .as_deref()
                .is_some_and(|stored| verify_hashed_secret(&input.lease_token, stored));
        if job.sync_mode == CheckoutSyncMode::Direct && *evidence != CheckoutSyncEvidence::default()
        {
            return Err(UpdateError::Validation(vec![ValidationIssue::body(
                "/integration_branch",
                "invalid_value",
                "Direct sync cannot report pull request evidence.",
            )]));
        }
        let fingerprint = result_fingerprint(input, evidence);
        if job.status.is_terminal() || job.status == CheckoutSyncStatus::AwaitingMerge {
            if !lease_matches {
                return Err(UpdateError::LeaseLost);
            }
            if job.result_fingerprint().as_ref() == Some(&fingerprint)
                && job.receipts_match(tx).await?
            {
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
        // Successful reports reauthorize the destination and check the same
        // receipts below. A negative report can also grant another Git write
        // by scheduling a retry, so check the issued lease before replacing it.
        if matches!(
            input.status,
            CheckoutSyncResultStatus::Failed | CheckoutSyncResultStatus::Skipped
        ) && !job.receipts_match(tx).await?
        {
            let held = hold_unverified_checkout(tx, job, input.now).await?;
            return Ok(CompleteCheckoutSyncOutcome {
                job: held.to_view()?,
                replayed: false,
            });
        }
        let mut result_json = json!({
            "status": match input.status {
                CheckoutSyncResultStatus::Succeeded => "succeeded",
                CheckoutSyncResultStatus::AwaitingMerge => "awaiting_merge",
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
                if job.sync_mode == CheckoutSyncMode::ProtectedIntegration {
                    if job.sync_phase != CheckoutSyncPhase::VerifyMerge {
                        return Err(UpdateError::Validation(vec![ValidationIssue::body(
                            "/status",
                            "invalid_value",
                            "Protected integration sync cannot succeed before Gitea PR merge verification.",
                        )]));
                    }
                    let stored_remote_merge = job
                        .remote_merge_commit
                        .as_deref()
                        .filter(|value| is_full_commit_oid(value))
                        .ok_or_else(|| {
                            UpdateError::Conflict(
                                "Protected integration merge commit is not recorded.",
                            )
                        })?;
                    let evidence_remote_merge = evidence
                        .remote_merge_commit
                        .as_deref()
                        .map(|value| value.trim().to_ascii_lowercase());
                    let evidence_local_merge = evidence
                        .local_merge_commit
                        .as_deref()
                        .map(|value| value.trim().to_ascii_lowercase());
                    if !evidence.ancestry_verified
                        || evidence_remote_merge.as_deref() != Some(stored_remote_merge)
                        || evidence_local_merge.as_deref() != Some(job.target_commit.as_str())
                        || job.local_merge_commit.as_deref() != Some(job.target_commit.as_str())
                        || evidence.integration_branch != job.integration_branch
                        || input.remote_ref.is_none()
                        || job.pull_request_number.is_none()
                        || job.integration_head.as_ref() != Some(&job.target_commit)
                    {
                        return Err(UpdateError::Validation(vec![ValidationIssue::body(
                            "/ancestry_verified",
                            "invalid_value",
                            "Protected integration sync requires fetch/ancestry verification of the exact approved and remote merge commits.",
                        )]));
                    }
                    if let Err((code, message)) = authorize_protected_sync_in_tx(tx, job).await? {
                        let updated =
                            mark_job_needs_attention_in_tx(tx, job, code, message, input.now)
                                .await?;
                        return Ok(CompleteCheckoutSyncOutcome {
                            job: updated.to_view()?,
                            replayed: false,
                        });
                    }
                    result_json["local_merge_commit"] = json!(job.target_commit);
                    result_json["remote_merge_commit"] = json!(stored_remote_merge);
                    result_json["pull_request_number"] =
                        json!(job.pull_request_number.and_then(|n| u64::try_from(n).ok()));
                    result_json["pull_request_url"] = json!(job.pull_request_url);
                    result_json["ancestry_verified"] = json!(true);
                } else if let Err((code, message)) =
                    validate_claimable_sync_job_in_tx(tx, job).await?
                {
                    let updated =
                        mark_job_needs_attention_in_tx(tx, job, code, message, input.now).await?;
                    return Ok(CompleteCheckoutSyncOutcome {
                        job: updated.to_view()?,
                        replayed: false,
                    });
                }
                let update_sql = format!(
                    "UPDATE checkout_sync_jobs SET \
                         status = 'succeeded', remote_ref = $2, remote_head = $3, result = $4, \
                         merge_verified_at = CASE WHEN $6 THEN $5 ELSE merge_verified_at END, \
                         last_error_code = NULL, last_error_message = NULL, \
                         finished_at = $5, updated_at = $5 \
                     WHERE id = $1 AND status = 'running' \
                     RETURNING {SYNC_COLUMNS}"
                );
                let protected = job.sync_mode == CheckoutSyncMode::ProtectedIntegration;
                let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
                    .bind(job.id)
                    .bind(&remote_ref)
                    .bind(&remote_head)
                    .bind(Json(result_json))
                    .bind(input.now)
                    .bind(protected)
                    .fetch_optional(tx.as_mut())
                    .await?
                    .ok_or(UpdateError::LeaseLost)?;
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    tx,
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
                        "local_merge_commit": updated.local_merge_commit,
                        "remote_merge_commit": updated.remote_merge_commit,
                        "pull_request_number": updated.pull_request_number,
                        "pull_request_url": updated.pull_request_url,
                        "attempt": updated.attempt,
                        "status": updated.status.as_str(),
                    }),
                )
                .await?;
                if protected {
                    // This is a local subscription to an existing push. No
                    // CI requests or provider dispatch in the worker lease.
                    crate::environments::service::push::subscribe(
                        tx,
                        updated.project_id,
                        updated.id,
                        input.now,
                    )
                    .await
                    .map_err(|error| match error {
                        crate::environments::EnvironmentError::Database(db) => {
                            UpdateError::Database(db)
                        }
                        _ => UpdateError::Internal("push_observation"),
                    })?;
                }
                // Commit the checkout proof and pending alpha work together. An
                // external provider request cannot be rolled back with this transaction.
                if updated.sync_mode == CheckoutSyncMode::Direct
                    && updated
                        .merge_commit
                        .as_deref()
                        .is_some_and(|commit| commit.eq_ignore_ascii_case(&remote_head))
                {
                    sqlx::query("SAVEPOINT atrium_alpha_auto_deploy")
                        .execute(tx.as_mut())
                        .await?;
                    match crate::environments::service::queue_alpha_after_checkout_sync_in_tx(
                        tx,
                        updated.project_id,
                        updated.id,
                        updated.task_id,
                        updated.run_id,
                        &remote_head,
                        &updated.target_branch,
                        updated.remote_ref.as_deref().unwrap_or_default(),
                        input.now,
                    )
                    .await
                    {
                        Ok(environments) => {
                            sqlx::query("RELEASE SAVEPOINT atrium_alpha_auto_deploy")
                                .execute(tx.as_mut())
                                .await?;
                            *pending = environments;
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
                Ok(CompleteCheckoutSyncOutcome {
                    job: updated.to_view()?,
                    replayed: false,
                })
            }
            CheckoutSyncResultStatus::AwaitingMerge => {
                if job.sync_mode != CheckoutSyncMode::ProtectedIntegration {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/status",
                        "invalid_value",
                        "Awaiting-merge results require protected integration sync mode.",
                    )]));
                }
                if job.sync_phase != CheckoutSyncPhase::Push {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/status",
                        "invalid_value",
                        "Awaiting-merge results are only valid in the push phase.",
                    )]));
                }
                let integration_branch = job.integration_branch.clone().ok_or_else(|| {
                    UpdateError::Conflict("Protected integration branch is not recorded.")
                })?;
                let expected_ref = format!("refs/heads/{integration_branch}");
                if input.remote_ref.as_deref() != Some(expected_ref.as_str()) {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/remote_ref",
                        "invalid_value",
                        "Protected integration push must report the deterministic integration branch ref.",
                    )]));
                }
                let remote_head = input
                    .remote_head
                    .as_deref()
                    .map(|value| value.trim().to_ascii_lowercase())
                    .filter(|value| is_full_commit_oid(value))
                    .ok_or_else(|| {
                        UpdateError::Validation(vec![ValidationIssue::body(
                            "/remote_head",
                            "required",
                            "Awaiting-merge sync results require a full integration head commit.",
                        )])
                    })?;
                if remote_head != job.target_commit {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/remote_head",
                        "invalid_value",
                        "Integration branch head must equal the exact approved commit.",
                    )]));
                }
                if evidence.integration_branch.as_deref() != Some(integration_branch.as_str())
                    || evidence.remote_merge_commit.is_some()
                    || evidence.ancestry_verified
                {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/integration_branch",
                        "invalid_value",
                        "Integration branch evidence does not match the job.",
                    )]));
                }
                if evidence
                    .local_merge_commit
                    .as_deref()
                    .map(|value| value.trim().to_ascii_lowercase())
                    .is_none_or(|commit| commit != job.target_commit)
                {
                    return Err(UpdateError::Validation(vec![ValidationIssue::body(
                        "/local_merge_commit",
                        "invalid_value",
                        "Local merge commit evidence must equal the approved commit.",
                    )]));
                }
                self.complete_protected_push_in_tx(
                    tx,
                    job,
                    input.worker_id,
                    result_json,
                    input.now,
                    grant,
                )
                .await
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
                    tx,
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
                        tx,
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
                    tx,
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
                        "remote_unchanged": null,
                    }),
                )
                .await?;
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
        access: Option<(&Credential, &[ProjectId])>,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        request.validate().map_err(UpdateError::Validation)?;
        Box::pin(self.complete_scoped(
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
            access,
            &CheckoutSyncEvidence {
                integration_branch: request.integration_branch.clone(),
                local_merge_commit: request.local_merge_commit.clone(),
                remote_merge_commit: request.remote_merge_commit.clone(),
                ancestry_verified: request.ancestry_verified,
            },
        ))
        .await
    }

    /// Completes the protected-mode push phase: validates target/config/review/binding, then
    /// idempotently creates or re-finds the Gitea pull request and optionally arms native
    /// auto-merge. The job stays `awaiting_merge` until the actual PR merge is verified.
    #[allow(clippy::too_many_lines)]
    async fn complete_protected_push_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &CheckoutSyncRow,
        worker_id: Uuid,
        mut result_json: Value,
        now: OffsetDateTime,
        grant: Option<&CheckoutGrant>,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        let ProtectedTarget {
            gitea, bindings, ..
        } = match authorize_protected_sync_in_tx(tx, job).await? {
            Ok(target) => target,
            Err((code, message)) => {
                let updated = mark_job_needs_attention_in_tx(tx, job, code, message, now).await?;
                return Ok(CompleteCheckoutSyncOutcome {
                    job: updated.to_view()?,
                    replayed: false,
                });
            }
        };
        let integration_branch = job
            .integration_branch
            .clone()
            .ok_or_else(|| UpdateError::Internal("protected_integration_branch_missing"))?;
        let base_branch = job
            .protected_base_branch
            .clone()
            .ok_or_else(|| UpdateError::Internal("protected_base_branch_missing"))?;
        let mut client = self.gitea_pull_requests.as_ref().clone();
        if let Some(grant) = grant {
            let end = job.lease_expires_at.ok_or(UpdateError::LeaseLost)?;
            client.limit_to_lease(grant.clock.clone(), grant.deadline(end));
        }
        let existing = match client
            .find_matching_pull_requests(
                job.project_id,
                &gitea,
                &bindings,
                &integration_branch,
                &base_branch,
            )
            .await
        {
            Ok(pulls) => pulls,
            Err(error) => {
                return self
                    .handle_protected_provider_error_in_tx(tx, job, &error, now, "list")
                    .await;
            }
        };
        if existing.len() > 1 {
            let updated = mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_conflict",
                "Multiple Gitea pull requests exist for the integration branch and base.",
                now,
            )
            .await?;
            return Ok(CompleteCheckoutSyncOutcome {
                job: updated.to_view()?,
                replayed: false,
            });
        }
        let (mut pull, created) = if let Some(existing) = existing.into_iter().next() {
            (existing, false)
        } else {
            let short = &job.target_commit[..job.target_commit.len().min(12)];
            let title = format!("atrium: sync approved commit {short}");
            let body = format!(
                "Approved revision `{}` pushed to deterministic integration branch `{}` for protected base `{}`.\n\nLocal merge commit: `{}`",
                job.target_commit, integration_branch, base_branch, job.target_commit
            );
            let mut created = true;
            let pull = match client
                .create_pull_request(
                    job.project_id,
                    &gitea,
                    &bindings,
                    &integration_branch,
                    &base_branch,
                    &title,
                    &body,
                )
                .await
            {
                Ok(pull) => pull,
                Err(error)
                    if matches!(
                        &error,
                        ProviderError::Rejected(code)
                            if matches!(code.as_str(), "http_status_409" | "http_status_422")
                    ) =>
                {
                    // Concurrency: another request/worker created the PR between list and create.
                    // Re-find the exact matching PR; ambiguous/missing re-find fails closed.
                    let mut raced = match client
                        .find_matching_pull_requests(
                            job.project_id,
                            &gitea,
                            &bindings,
                            &integration_branch,
                            &base_branch,
                        )
                        .await
                    {
                        Ok(pulls) => pulls,
                        Err(list_error) => {
                            return self
                                .handle_protected_provider_error_in_tx(
                                    tx,
                                    job,
                                    &list_error,
                                    now,
                                    "list",
                                )
                                .await;
                        }
                    };
                    if raced.len() != 1 {
                        return self
                            .handle_protected_provider_error_in_tx(tx, job, &error, now, "create")
                            .await;
                    }
                    created = false;
                    raced.remove(0)
                }
                Err(error) => {
                    return self
                        .handle_protected_provider_error_in_tx(tx, job, &error, now, "create")
                        .await;
                }
            };
            (pull, created)
        };
        // A newly created PR may omit a head SHA. A contradictory SHA is
        // never treated as missing and must not be retried as a success.
        if created && pull.head_sha.is_none() {
            pull = match client
                .get_pull_request(job.project_id, &gitea, &bindings, pull.number)
                .await
            {
                Ok(fetched) => fetched,
                Err(error) => {
                    return self
                        .handle_protected_provider_error_in_tx(tx, job, &error, now, "poll")
                        .await;
                }
            };
        }
        if pull.head_ref != integration_branch
            || pull.base_ref != base_branch
            || !pull.matches_repository(&gitea.repository)
            || pull
                .head_sha
                .as_deref()
                .is_none_or(|sha| sha != job.target_commit)
        {
            let updated = mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_target_mismatch",
                "Gitea pull request head/base does not match the approved commit and target branch.",
                now,
            )
            .await?;
            return Ok(CompleteCheckoutSyncOutcome {
                job: updated.to_view()?,
                replayed: false,
            });
        }
        if pull.merged {
            return self
                .record_verified_pull_request_merge_in_tx(tx, job, &pull, now)
                .await;
        }
        if pull.state == "closed" {
            let updated = mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_closed_unmerged",
                "Gitea pull request was closed without merging.",
                now,
            )
            .await?;
            return Ok(CompleteCheckoutSyncOutcome {
                job: updated.to_view()?,
                replayed: false,
            });
        }
        let mut auto_merge = job.auto_merge;
        let mut auto_merge_armed = job.auto_merge_armed;
        let mut last_error_code: Option<String> = None;
        let mut last_error_message: Option<String> = None;
        if gitea.auto_merge && !auto_merge_armed {
            match client
                .arm_native_auto_merge(
                    job.project_id,
                    &gitea,
                    &bindings,
                    pull.number,
                    &job.target_commit,
                )
                .await
            {
                Ok(_) => {
                    auto_merge = true;
                    auto_merge_armed = true;
                }
                Err(error) if error.is_transient_observation_failure() => {
                    last_error_code = Some("pull_request_provider_unavailable".to_owned());
                    last_error_message =
                        Some("Gitea pull request API is temporarily unavailable.".to_owned());
                }
                Err(error) => {
                    let (code, message) = protected_provider_error_code(&error, "merge");
                    last_error_code = Some(code.to_owned());
                    last_error_message = Some(message.to_owned());
                }
            }
        } else if gitea.auto_merge {
            auto_merge = true;
        }
        let integration_ref = format!("refs/heads/{integration_branch}");
        result_json["remote_ref"] = json!(integration_ref);
        result_json["remote_head"] = json!(job.target_commit);
        result_json["pull_request_number"] = json!(pull.number);
        result_json["pull_request_url"] = json!(pull.url);
        result_json["integration_branch"] = json!(integration_branch);
        result_json["local_merge_commit"] = json!(job.target_commit);
        result_json["pull_request_created"] = json!(created);
        result_json["auto_merge"] = json!(auto_merge);
        result_json["auto_merge_armed"] = json!(auto_merge_armed);
        result_json["last_error_code"] = json!(last_error_code);
        let update_sql = format!(
            "UPDATE checkout_sync_jobs SET \
                 status = 'awaiting_merge', remote_ref = $11, remote_head = $4, \
                 pull_request_number = $2, pull_request_url = $3, \
                 integration_head = $4, local_merge_commit = $4, auto_merge = $5, \
                 auto_merge_armed = $6, last_error_code = $7, last_error_message = $8, \
                 result = $9, updated_at = $10 \
             WHERE id = $1 AND status = 'running' \
             RETURNING {SYNC_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(job.id)
            .bind(i64::try_from(pull.number).map_err(|_| UpdateError::Internal("pr_number"))?)
            .bind(pull.url.as_deref())
            .bind(&job.target_commit)
            .bind(auto_merge)
            .bind(auto_merge_armed)
            .bind(last_error_code.as_deref())
            .bind(last_error_message.as_deref())
            .bind(Json(result_json))
            .bind(now)
            .bind(&integration_ref)
            .fetch_optional(tx.as_mut())
            .await?
            .ok_or(UpdateError::LeaseLost)?;
        let updated = CheckoutSyncRow::from_row(&row)?;
        emit_sync_transition_event(
            tx,
            &updated,
            if created {
                EVENT_PR_CREATED
            } else {
                EVENT_SYNC_AWAITING_MERGE
            },
            QueueActor::Worker(worker_id),
            now,
            json!({
                "job_id": updated.id,
                "project_id": updated.project_id,
                "task_id": updated.task_id,
                "run_id": updated.run_id,
                "target_branch": updated.target_branch,
                "target_commit": updated.target_commit,
                "integration_branch": updated.integration_branch,
                "local_merge_commit": updated.local_merge_commit,
                "pull_request_number": updated.pull_request_number,
                "pull_request_url": updated.pull_request_url,
                "auto_merge": updated.auto_merge,
                "auto_merge_armed": updated.auto_merge_armed,
                "pull_request_created": created,
                "status": updated.status.as_str(),
            }),
        )
        .await?;
        if let Some(code) = updated.last_error_code.as_deref() {
            emit_sync_transition_event(
                tx,
                &updated,
                EVENT_PR_MERGE_REJECTED,
                QueueActor::System,
                now,
                json!({
                    "job_id": updated.id,
                    "project_id": updated.project_id,
                    "pull_request_number": updated.pull_request_number,
                    "pull_request_url": updated.pull_request_url,
                    "local_merge_commit": updated.local_merge_commit,
                    "error_code": code,
                }),
            )
            .await?;
        }
        Ok(CompleteCheckoutSyncOutcome {
            job: updated.to_view()?,
            replayed: false,
        })
    }

    async fn handle_protected_provider_error_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &CheckoutSyncRow,
        error: &ProviderError,
        now: OffsetDateTime,
        stage: &'static str,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        if error.is_transient_observation_failure() {
            let code = "pull_request_provider_unavailable";
            let message = "Gitea pull request API is temporarily unavailable.";
            if job.attempt < job.max_attempts {
                let next_attempt_at = now + self.config.retry_backoff;
                let result_json = json!({
                    "status": "failed",
                    "error_code": code,
                    "error_message": message,
                    "classification": "infrastructure",
                    "retryable": true,
                    "fingerprint": json!({
                        "status": "failed",
                        "remote_ref": null,
                        "remote_head": null,
                        "error_code": code,
                    }),
                });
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
                    .bind(code)
                    .bind(message)
                    .bind(Json(result_json))
                    .bind(now)
                    .fetch_optional(tx.as_mut())
                    .await?
                    .ok_or(UpdateError::LeaseLost)?;
                let updated = CheckoutSyncRow::from_row(&row)?;
                emit_sync_transition_event(
                    tx,
                    &updated,
                    EVENT_SYNC_RETRY_SCHEDULED,
                    job.worker_id.map_or(QueueActor::System, QueueActor::Worker),
                    now,
                    json!({
                        "job_id": updated.id,
                        "project_id": updated.project_id,
                        "attempt": updated.attempt,
                        "max_attempts": updated.max_attempts,
                        "error_code": code,
                        "failure_class": "infrastructure",
                        "stage": stage,
                    }),
                )
                .await?;
                return Ok(CompleteCheckoutSyncOutcome {
                    job: updated.to_view()?,
                    replayed: false,
                });
            }
            let updated = mark_job_needs_attention_in_tx(tx, job, code, message, now).await?;
            return Ok(CompleteCheckoutSyncOutcome {
                job: updated.to_view()?,
                replayed: false,
            });
        }
        let (code, message) = protected_provider_error_code(error, stage);
        let updated = mark_job_needs_attention_in_tx(tx, job, code, message, now).await?;
        Ok(CompleteCheckoutSyncOutcome {
            job: updated.to_view()?,
            replayed: false,
        })
    }

    async fn record_verified_pull_request_merge_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &CheckoutSyncRow,
        pull: &GiteaPullRequest,
        now: OffsetDateTime,
    ) -> Result<CompleteCheckoutSyncOutcome, UpdateError> {
        let Some(merge_commit_sha) = pull
            .merge_commit_sha
            .as_deref()
            .filter(|value| is_full_commit_oid(value))
        else {
            let updated = mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_merge_unverified",
                "Gitea reported the pull request merged without a valid merge commit SHA.",
                now,
            )
            .await?;
            return Ok(CompleteCheckoutSyncOutcome {
                job: updated.to_view()?,
                replayed: false,
            });
        };
        let result_json = json!({
            "status": "merge_detected",
            "sync_phase": "verify_merge",
            "pull_request_number": pull.number,
            "pull_request_url": pull.url,
            "local_merge_commit": job.target_commit,
            "remote_merge_commit": merge_commit_sha,
            "merge_commit_sha": merge_commit_sha,
        });
        let update_sql = format!(
            "UPDATE checkout_sync_jobs SET \
                 status = 'queued', sync_phase = 'verify_merge', \
                 pull_request_number = $2, pull_request_url = $3, integration_head = $4, \
                 local_merge_commit = $4, remote_merge_commit = $5, \
                 last_error_code = NULL, last_error_message = NULL, \
                 worker_id = NULL, lease_id = NULL, lease_token_hash = NULL, \
                 lease_expires_at = NULL, next_attempt_at = $6, result = $7, updated_at = $6 \
             WHERE id = $1 \
             RETURNING {SYNC_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
            .bind(job.id)
            .bind(i64::try_from(pull.number).map_err(|_| UpdateError::Internal("pr_number"))?)
            .bind(pull.url.as_deref())
            .bind(&job.target_commit)
            .bind(merge_commit_sha)
            .bind(now)
            .bind(Json(result_json))
            .fetch_one(tx.as_mut())
            .await?;
        let updated = CheckoutSyncRow::from_row(&row)?;
        emit_sync_transition_event(
            tx,
            &updated,
            EVENT_PR_MERGED,
            QueueActor::System,
            now,
            json!({
                "job_id": updated.id,
                "project_id": updated.project_id,
                "task_id": updated.task_id,
                "run_id": updated.run_id,
                "pull_request_number": updated.pull_request_number,
                "pull_request_url": updated.pull_request_url,
                "integration_branch": updated.integration_branch,
                "local_merge_commit": updated.local_merge_commit,
                "remote_merge_commit": updated.remote_merge_commit,
                "status": updated.status.as_str(),
                "sync_phase": updated.sync_phase.as_str(),
            }),
        )
        .await?;
        Ok(CompleteCheckoutSyncOutcome {
            job: updated.to_view()?,
            replayed: false,
        })
    }

    /// Reconciles `awaiting_merge` protected jobs: verifies the PR head/base and actual merge
    /// through Gitea, arms native auto-merge only when explicitly configured, and requeues the
    /// worker verify-merge phase only after a verified merge commit exists.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/event/audit persistence failures.
    pub async fn reconcile_protected_integrations(
        &self,
        now: OffsetDateTime,
    ) -> Result<ProtectedIntegrationReconcileReport, UpdateError> {
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM checkout_sync_jobs WHERE status = 'awaiting_merge' \
             AND sync_mode='protected_integration' \
             AND EXISTS (SELECT FROM projects p WHERE p.id=checkout_sync_jobs.project_id \
                 AND p.status='active' AND p.deleted_at IS NULL) \
             AND EXISTS (SELECT FROM project_loops pl \
                 WHERE pl.project_id=checkout_sync_jobs.project_id \
                 AND pl.only_generation_job_id IS NULL AND pl.state<>'draining') \
             AND EXISTS (SELECT FROM supervisor_state WHERE id=1 AND NOT deploy_draining) \
             ORDER BY updated_at ASC, id ASC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut report = ProtectedIntegrationReconcileReport::default();
        for id in ids {
            let mut tx = self.pool.begin().await?;
            let sql = format!(
                "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
                 WHERE id = $1 AND status = 'awaiting_merge' FOR UPDATE SKIP LOCKED"
            );
            let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await?
            else {
                tx.rollback().await?;
                continue;
            };
            let job = CheckoutSyncRow::from_row(&row)?;
            // The first pass is an unlocked shortlist. Recheck before any
            // provider I/O and retain the selection lock through commit.
            if !checkout_permitted_in_tx(&mut tx, job.project_id, CheckoutAction::Provider).await? {
                tx.rollback().await?;
                continue;
            }
            let Some(outcome) = self
                .reconcile_protected_job_in_tx(&mut tx, &job, now)
                .await?
            else {
                tx.rollback().await?;
                continue;
            };
            report.polled_jobs += 1;
            match outcome {
                ProtectedReconcileOutcome::Merged => report.merged_jobs += 1,
                ProtectedReconcileOutcome::Rejected => report.rejected_jobs += 1,
                ProtectedReconcileOutcome::NeedsAttention => report.needs_attention_jobs += 1,
                ProtectedReconcileOutcome::Pending => {}
            }
            tx.commit().await?;
        }
        Ok(report)
    }

    #[allow(clippy::too_many_lines)]
    async fn reconcile_protected_job_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        job: &CheckoutSyncRow,
        now: OffsetDateTime,
    ) -> Result<Option<ProtectedReconcileOutcome>, UpdateError> {
        let ProtectedTarget {
            gitea, bindings, ..
        } = match authorize_protected_sync_in_tx(tx, job).await {
            Ok(Ok(target)) => target,
            Err(UpdateError::Database(error)) if crate::queue::error::lock_unavailable(&error) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
            Ok(Err((code, message))) => {
                mark_job_needs_attention_in_tx(tx, job, code, message, now).await?;
                return Ok(Some(ProtectedReconcileOutcome::NeedsAttention));
            }
        };
        let Some(number) = job
            .pull_request_number
            .and_then(|number| u64::try_from(number).ok())
        else {
            mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_missing",
                "Protected integration job has no Gitea pull request number.",
                now,
            )
            .await?;
            return Ok(Some(ProtectedReconcileOutcome::NeedsAttention));
        };
        let pull = match self
            .gitea_pull_requests
            .get_pull_request(job.project_id, &gitea, &bindings, number)
            .await
        {
            Ok(pull) => pull,
            Err(error) if error.is_transient_observation_failure() => {
                record_protected_merge_error_in_tx(
                    tx,
                    job,
                    "pull_request_provider_unavailable",
                    "Gitea pull request API is temporarily unavailable.",
                    now,
                )
                .await?;
                return Ok(Some(ProtectedReconcileOutcome::Pending));
            }
            Err(error) => {
                let (code, message) = protected_provider_error_code(&error, "poll");
                mark_job_needs_attention_in_tx(tx, job, code, message, now).await?;
                return Ok(Some(ProtectedReconcileOutcome::NeedsAttention));
            }
        };
        let expected_integration = job.integration_branch.as_deref().unwrap_or_default();
        let expected_base = job.protected_base_branch.as_deref().unwrap_or_default();
        if pull.head_ref != expected_integration
            || pull.base_ref != expected_base
            || !pull.matches_repository(&gitea.repository)
            || pull
                .head_sha
                .as_deref()
                .is_none_or(|sha| sha != job.target_commit)
        {
            mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_target_mismatch",
                "Gitea pull request head/base no longer matches the approved commit and target branch.",
                now,
            )
            .await?;
            return Ok(Some(ProtectedReconcileOutcome::NeedsAttention));
        }
        if pull.merged {
            let result = self
                .record_verified_pull_request_merge_in_tx(tx, job, &pull, now)
                .await?;
            return Ok(Some(if result.job.status == CheckoutSyncStatus::Queued {
                ProtectedReconcileOutcome::Merged
            } else {
                ProtectedReconcileOutcome::NeedsAttention
            }));
        }
        if pull.state == "closed" {
            mark_job_needs_attention_in_tx(
                tx,
                job,
                "pull_request_closed_unmerged",
                "Gitea pull request was closed without merging.",
                now,
            )
            .await?;
            return Ok(Some(ProtectedReconcileOutcome::NeedsAttention));
        }
        if gitea.auto_merge && !job.auto_merge_armed {
            match self
                .gitea_pull_requests
                .arm_native_auto_merge(
                    job.project_id,
                    &gitea,
                    &bindings,
                    pull.number,
                    &job.target_commit,
                )
                .await
            {
                Ok(_) => {
                    sqlx::query(
                        "UPDATE checkout_sync_jobs SET auto_merge = true, auto_merge_armed = true, \
                         last_error_code = NULL, last_error_message = NULL, updated_at = $2 \
                         WHERE id = $1",
                    )
                    .bind(job.id)
                    .bind(now)
                    .execute(tx.as_mut())
                    .await?;
                    return Ok(Some(ProtectedReconcileOutcome::Pending));
                }
                Err(error) if error.is_transient_observation_failure() => {
                    record_protected_merge_error_in_tx(
                        tx,
                        job,
                        "pull_request_provider_unavailable",
                        "Gitea pull request API is temporarily unavailable.",
                        now,
                    )
                    .await?;
                    return Ok(Some(ProtectedReconcileOutcome::Pending));
                }
                Err(error) => {
                    let (code, message) = protected_provider_error_code(&error, "merge");
                    record_protected_merge_error_in_tx(tx, job, code, message, now).await?;
                    if job.last_error_code.as_deref() == Some(code) {
                        return Ok(Some(ProtectedReconcileOutcome::Rejected));
                    }
                    let mut rejected = job.clone();
                    rejected.last_error_code = Some(code.to_owned());
                    rejected.last_error_message = Some(message.to_owned());
                    emit_sync_transition_event(
                        tx,
                        &rejected,
                        EVENT_PR_MERGE_REJECTED,
                        QueueActor::System,
                        now,
                        json!({
                            "job_id": job.id,
                            "project_id": job.project_id,
                            "pull_request_number": job.pull_request_number,
                            "pull_request_url": job.pull_request_url,
                            "local_merge_commit": job.local_merge_commit,
                            "error_code": code,
                        }),
                    )
                    .await?;
                    return Ok(Some(ProtectedReconcileOutcome::Rejected));
                }
            }
        }
        sqlx::query(
            "UPDATE checkout_sync_jobs SET updated_at = $2, \
                     last_error_code = NULL, last_error_message = NULL WHERE id = $1",
        )
        .bind(job.id)
        .bind(now)
        .execute(tx.as_mut())
        .await?;
        Ok(Some(ProtectedReconcileOutcome::Pending))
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
            // This failure was recorded by the server, not submitted by the
            // worker. Preserve attribution but invalidate the report credential.
            let update_sql = format!(
                "UPDATE checkout_sync_jobs SET \
                     status = $2, result = $3, last_error_code = $4, lease_token_hash = NULL, \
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
                        // A worker can lose its lease after Git accepted a write.
                        "remote_unchanged": null,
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
        self.list_jobs_for_projects(limit, None).await
    }

    pub(super) async fn list_jobs_for_projects(
        &self,
        limit: u32,
        projects: Option<&[Uuid]>,
    ) -> Result<Vec<CheckoutSyncJobView>, UpdateError> {
        let limit = i64::from(limit.clamp(1, 200));
        let sql = format!(
            "SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs \
             WHERE $2::uuid[] IS NULL OR project_id=ANY($2) \
             ORDER BY created_at DESC, id DESC LIMIT $1"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(limit)
            .bind(projects)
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

fn result_fingerprint(input: &CompleteCheckoutSyncInput, evidence: &CheckoutSyncEvidence) -> Value {
    let status = match input.status {
        CheckoutSyncResultStatus::Succeeded => "succeeded",
        CheckoutSyncResultStatus::AwaitingMerge => "awaiting_merge",
        CheckoutSyncResultStatus::Failed => "failed",
        CheckoutSyncResultStatus::Skipped => "skipped",
    };
    // Preserve the wire identity used before protected sync was introduced.
    let mut fingerprint = json!({
        "status": status,
        "remote_ref": input.remote_ref,
        "remote_head": input.remote_head,
        "error_code": input.error_code,
    });
    if *evidence != CheckoutSyncEvidence::default() {
        fingerprint["integration_branch"] = json!(evidence.integration_branch);
        fingerprint["local_merge_commit"] = json!(evidence.local_merge_commit);
        fingerprint["remote_merge_commit"] = json!(evidence.remote_merge_commit);
        fingerprint["ancestry_verified"] = json!(evidence.ancestry_verified);
    }
    fingerprint
}

/// Authorizes a queued checkout sync job before any worker dispatch side effect is possible.
///
/// Protected jobs require current owner configuration matching the job snapshot, an active
/// owner-authorized Gitea binding, and persisted verify + independent approve evidence for the
/// exact reviewed merge commit. Direct jobs must retain their original
/// destination and cannot continue after a switch to protected integration.
async fn validate_claimable_sync_job_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
) -> Result<Result<String, SyncDenial>, UpdateError> {
    if job.sync_mode == CheckoutSyncMode::ProtectedIntegration {
        return Ok(authorize_protected_sync_in_tx(tx, job)
            .await?
            .map(|target| target.repository_url));
    }
    let row = sqlx::query(
        "SELECT default_branch, repository_url, settings FROM projects \
         WHERE id = $1 AND status='active' AND deleted_at IS NULL FOR SHARE NOWAIT",
    )
    .bind(job.project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(Err((
            "sync_target_changed",
            "Project is missing or deleted.",
        )));
    };
    let default_branch: String = row.try_get("default_branch")?;
    let repository_url: Option<String> = row.try_get("repository_url")?;
    let settings: Json<Value> = row.try_get("settings")?;
    let current = match &settings.0 {
        Value::Object(settings_map) => match parse_project_checkout_sync_config(settings_map) {
            Ok(config) => config,
            Err(_) => {
                return Ok(Err((
                    "sync_config_invalid",
                    "Project checkout-sync configuration is invalid.",
                )));
            }
        },
        _ => {
            return Ok(Err((
                "sync_config_invalid",
                "Project checkout-sync configuration is invalid.",
            )));
        }
    };
    let Some(repository_url) = repository_url.filter(|value| !value.trim().is_empty()) else {
        return Ok(Err((
            "sync_target_changed",
            "Project repository URL is missing or invalid.",
        )));
    };
    if !is_valid_repository_url(&repository_url) {
        return Ok(Err(UNSAFE_REPOSITORY_URL));
    }
    if job.source_repository_url.as_deref() != Some(&repository_url)
        || !job.receipts_match(tx).await?
    {
        return Ok(Err((
            "sync_target_changed",
            "The original checkout request or its repository could not be verified.",
        )));
    }
    if current
        .as_ref()
        .is_some_and(|config| config.mode == CheckoutSyncMode::ProtectedIntegration)
    {
        return Ok(Err((
            "sync_mode_stale",
            "Project switched to protected integration sync; direct job is stale.",
        )));
    }
    if job.sync_phase != CheckoutSyncPhase::Push {
        return Ok(Err((
            "sync_config_invalid",
            "Direct checkout sync cannot run the protected verify-merge phase.",
        )));
    }
    // Unconfigured direct jobs use their recorded target; the worker
    // independently checks it against its configured default branch.
    let expected = if current.is_some() {
        &default_branch
    } else {
        &job.target_branch
    };
    if let Err(error) = validate_sync_branch(&job.target_branch, expected) {
        return Ok(Err((error.code(), error.message())));
    }
    Ok(Ok(repository_url))
}

type SyncDenial = (&'static str, &'static str);

const UNSAFE_REPOSITORY_URL: SyncDenial = (
    "unsafe_repository_url",
    "Use a repository URL without credentials, query parameters or fragments.",
);

struct ProtectedTarget {
    repository_url: String,
    gitea: GiteaPullRequestConfig,
    bindings: Vec<ProviderSecretBinding>,
}

/// Reauthorize the frozen destination, approval and credential in the same
/// transaction as each claim, PR operation and final proof of ancestry.
async fn authorize_protected_sync_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
) -> Result<Result<ProtectedTarget, SyncDenial>, UpdateError> {
    const CHANGED: SyncDenial = (
        "sync_target_changed",
        "Project checkout-sync configuration, repository or target branch changed.",
    );
    let row = sqlx::query(
        "SELECT default_branch, repository_url, settings FROM projects \
         WHERE id = $1 AND status='active' AND deleted_at IS NULL FOR SHARE NOWAIT",
    )
    .bind(job.project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(Err(CHANGED));
    };
    let default_branch: String = row.try_get("default_branch")?;
    let repository_url: Option<String> = row.try_get("repository_url")?;
    let settings: Json<Value> = row.try_get("settings")?;
    let current = settings
        .as_object()
        .and_then(|map| parse_project_checkout_sync_config(map).ok().flatten());
    let (Some(repository_url), Some(current)) = (repository_url.as_deref(), current) else {
        return Ok(Err(CHANGED));
    };
    if !is_valid_repository_url(repository_url) {
        return Ok(Err(UNSAFE_REPOSITORY_URL));
    }
    if job.sync_mode != CheckoutSyncMode::ProtectedIntegration
        || job.source_repository_url.as_deref() != Some(repository_url)
        || current.mode != CheckoutSyncMode::ProtectedIntegration
        || job.protected_config().as_ref() != Some(&current)
        || !job.receipts_match(tx).await?
    {
        return Ok(Err(CHANGED));
    }
    let Some(gitea) = current.gitea else {
        return Ok(Err(CHANGED));
    };
    let Ok(derived_branch) = protected_integration_branch_name(
        current.integration_branch_prefix.as_deref(),
        &job.target_commit,
    ) else {
        return Ok(Err(CHANGED));
    };
    if Some(default_branch.as_str()) != job.protected_base_branch.as_deref()
        || default_branch != job.target_branch
        || Some(derived_branch.as_str()) != job.integration_branch.as_deref()
        || validate_protected_integration_branches(&default_branch, &derived_branch).is_err()
        || gitea.auto_merge != job.auto_merge
    {
        return Ok(Err(CHANGED));
    }
    if !gitea_repository_matches_git_url(repository_url, &gitea.base_url, &gitea.repository) {
        return Ok(Err((
            "repository_mapping_mismatch",
            "Project repository URL does not map to the authorized Gitea repository.",
        )));
    }
    if !verified_reviewed_commit_evidence_in_tx(tx, job).await? {
        return Ok(Err((
            "review_evidence_missing",
            "Verified reviewed merge evidence is missing for the synced commit.",
        )));
    }
    let bindings = load_active_secret_bindings_in_tx(tx, job.project_id).await?;
    if !config_has_owner_authorized_binding(job.project_id, &gitea, &bindings) {
        return Ok(Err((
            "secret_binding_denied",
            "Owner-authorized Gitea secret binding is missing or revoked.",
        )));
    }
    Ok(Ok(ProtectedTarget {
        repository_url: repository_url.to_owned(),
        gitea,
        bindings,
    }))
}

/// Reauthorize a completed Git proof before reading provider data for alpha.
/// A lost or revoked binding cannot be replaced with another project's grant.
pub(crate) async fn observation_bindings(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    job_id: Uuid,
    base_url: &str,
    repository: &str,
) -> Result<Result<Vec<ProviderSecretBinding>, &'static str>, UpdateError> {
    let sql = format!("SELECT {SYNC_COLUMNS} FROM checkout_sync_jobs
        WHERE id=$1 AND project_id=$2 AND status='succeeded' AND sync_phase='verify_merge' FOR SHARE NOWAIT");
    let Some(row) = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await?
    else {
        return Ok(Err("review_evidence_missing"));
    };
    let job = CheckoutSyncRow::from_row(&row)?;
    Ok(match authorize_protected_sync_in_tx(tx, &job).await? {
        Ok(target)
            if target.gitea.base_url.trim_end_matches('/') == base_url
                && target.gitea.repository == repository =>
        {
            Ok(target.bindings)
        }
        Err(("secret_binding_denied", _)) => Err("access_denied"),
        Err(("review_evidence_missing", _)) => Err("review_evidence_missing"),
        Ok(_) | Err(_) => Err("target_changed"),
    })
}

/// True only when the job's immutable reviewed base/head snapshot matches the persisted run
/// evidence and the existing verify/review/merge-commit authorization still holds.
async fn verified_reviewed_commit_evidence_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
) -> Result<bool, UpdateError> {
    if !crate::environments::service::verified_reviewed_merge_in_tx(
        tx,
        job.project_id,
        job.task_id,
        job.run_id,
        &job.target_commit,
    )
    .await
    .map_err(|error| match error {
        crate::environments::EnvironmentError::Database(db) => UpdateError::Database(db),
        _ => UpdateError::Internal("sync_review_evidence"),
    })? {
        return Ok(false);
    }
    let (Some(base), Some(head)) = (
        job.reviewed_base_commit.as_deref(),
        job.reviewed_head_commit.as_deref(),
    ) else {
        return Ok(false);
    };
    if !is_full_commit_oid(base) || !is_full_commit_oid(head) {
        return Ok(false);
    }
    let (Some(task_id), Some(run_id)) = (job.task_id, job.run_id) else {
        return Ok(false);
    };
    // A later human sign-off is allowed, but cannot replace the independent
    // approval, its two exact Git parents or a successful, clean verify.
    let row = sqlx::query(
        "SELECT r.base_commit, r.head_commit FROM runs r JOIN tasks t ON t.id = r.task_id
         JOIN LATERAL (
            SELECT d.verdict, d.policy_snapshot FROM review_decisions d
            WHERE d.task_id=t.id AND d.run_id=r.id AND d.source='reviewer_agent'
            ORDER BY d.created_at DESC,d.id DESC LIMIT 1
         ) review ON TRUE
         WHERE r.id = $1 AND r.task_id = $2 AND t.project_id = $3 AND t.deleted_at IS NULL
         AND t.kind='implementation' AND NULLIF(btrim(r.verify_command),'') IS NOT NULL
         AND review.verdict='approve'
         AND review.policy_snapshot @> '{\"decision\":\"reviewer_approve\",\"independent_review\":true,
             \"verify_exit_code\":0,\"dirty_tree\":false}'::jsonb
         AND review.policy_snapshot->>'approved_head'=r.head_commit
         AND review.policy_snapshot->>'approved_base'=r.base_commit
         AND (SELECT d.source FROM review_decisions d WHERE d.task_id=t.id AND d.run_id=r.id
              ORDER BY d.created_at DESC,d.id DESC LIMIT 1) IN ('reviewer_agent','human')
         FOR SHARE OF r,t",
    )
    .bind(run_id)
    .bind(task_id)
    .bind(job.project_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let run_base = normalized_oid(row.try_get::<Option<String>, _>("base_commit")?);
    let run_head = normalized_oid(row.try_get::<Option<String>, _>("head_commit")?);
    Ok(run_base.as_deref() == Some(base) && run_head.as_deref() == Some(head))
}

fn normalized_oid(raw: Option<String>) -> Option<String> {
    raw.map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| is_full_commit_oid(value))
}

fn protected_provider_error_code(
    error: &ProviderError,
    stage: &'static str,
) -> (&'static str, &'static str) {
    match error {
        ProviderError::InvalidConfig("secret_binding_denied" | "secret_unavailable") => (
            "secret_binding_denied",
            "Owner-authorized Gitea secret binding is missing, revoked or unavailable.",
        ),
        ProviderError::InvalidConfig(_) => (
            "pull_request_config_invalid",
            "Gitea pull request configuration is invalid.",
        ),
        ProviderError::Rejected(code) if code == "http_status_401" || code == "http_status_403" => {
            (
                "pull_request_auth_failed",
                "Gitea rejected the owner-authorized pull request credential.",
            )
        }
        ProviderError::Rejected(code) if code == "http_status_404" => (
            "pull_request_not_found",
            "Gitea repository or pull request was not found.",
        ),
        ProviderError::Rejected(code) if code == "pull_request_discovery_incomplete" => (
            "pull_request_discovery_incomplete",
            "Gitea pull request discovery was incomplete; refusing to create a duplicate.",
        ),
        ProviderError::Rejected(code) if code == "pull_request_number_mismatch" => (
            "pull_request_number_mismatch",
            "Gitea returned a different pull request number. Verify the saved pull request.",
        ),
        ProviderError::Rejected(code)
            if stage == "merge"
                && matches!(
                    code.as_str(),
                    "http_status_405" | "http_status_409" | "http_status_422"
                ) =>
        {
            (
                "pull_request_merge_rejected",
                "Gitea rejected native auto-merge (branch protection or required CI).",
            )
        }
        ProviderError::Rejected(_) => (
            "pull_request_rejected",
            "Gitea rejected the pull request operation.",
        ),
        ProviderError::Unavailable => (
            "pull_request_provider_unavailable",
            "Gitea pull request API is temporarily unavailable.",
        ),
    }
}

async fn hold_unverified_checkout(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
    now: OffsetDateTime,
) -> Result<CheckoutSyncRow, UpdateError> {
    mark_job_needs_attention_in_tx(
        tx,
        job,
        "sync_target_changed",
        "The original checkout request or its lease history could not be verified.",
        now,
    )
    .await
}

async fn mark_job_needs_attention_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
    error_code: &'static str,
    message: &'static str,
    now: OffsetDateTime,
) -> Result<CheckoutSyncRow, UpdateError> {
    let result_json = json!({
        "status": "failed",
        "error_code": error_code,
        "error_message": message,
        "classification": "needs_attention",
        "retryable": false,
        "fingerprint": json!({
            "status": "failed",
            "remote_ref": null,
            "remote_head": null,
            "error_code": error_code,
        }),
    });
    let update_sql = format!(
        "UPDATE checkout_sync_jobs SET \
             status = 'needs_attention', result = $2, last_error_code = $3, lease_token_hash = NULL, \
             last_error_message = $4, finished_at = $5, updated_at = $5 \
         WHERE id = $1 AND status IN ('queued', 'running', 'awaiting_merge') \
         RETURNING {SYNC_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(job.id)
        .bind(Json(result_json))
        .bind(error_code)
        .bind(message)
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(UpdateError::LeaseLost)?;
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
            "task_id": updated.task_id,
            "run_id": updated.run_id,
            "target_branch": updated.target_branch,
            "target_commit": updated.target_commit,
            "attempt": updated.attempt,
            "max_attempts": updated.max_attempts,
            "status": updated.status.as_str(),
            "needs_attention": true,
            "error_code": error_code,
            "failure_class": "needs_attention",
            "remote_unchanged": (job.attempt == 0).then_some(true),
        }),
    )
    .await?;
    Ok(updated)
}

/// Records a reconcile-time auto-merge/provider error on an `awaiting_merge` job without marking
/// it synced or terminal; the next reconcile retries once CI/protection permits.
async fn record_protected_merge_error_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
    error_code: &'static str,
    message: &'static str,
    now: OffsetDateTime,
) -> Result<(), UpdateError> {
    sqlx::query(
        "UPDATE checkout_sync_jobs SET last_error_code = $2, last_error_message = $3, \
         updated_at = $4 WHERE id = $1 AND status = 'awaiting_merge'",
    )
    .bind(job.id)
    .bind(error_code)
    .bind(message)
    .bind(now)
    .execute(tx.as_mut())
    .await?;
    Ok(())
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
    audit_sync_transition(tx, job, event_type, actor).await
}

async fn audit_sync_transition(
    tx: &mut Transaction<'_, Postgres>,
    job: &CheckoutSyncRow,
    event_type: &str,
    actor: QueueActor,
) -> Result<(), UpdateError> {
    let repository_sha256 = job
        .source_repository_url
        .as_deref()
        .filter(|url| is_valid_repository_url(url))
        .map(|url| crate::artifacts::sha256_hex(url.as_bytes()));
    let (request_sha256, progress_sha256, result_sha256): (String, String, Option<String>) = sqlx::query_as(
        "SELECT checkout_request_sha256(j),checkout_progress_sha256(j),checkout_json_sha256(j.result)
         FROM checkout_sync_jobs j WHERE j.id=$1",
    )
    .bind(job.id)
    .fetch_one(tx.as_mut())
    .await?;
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
            "repository_sha256": repository_sha256,
            "request_sha256": request_sha256,
            "progress_sha256": progress_sha256,
            "result_sha256": result_sha256,
            "status": job.status.as_str(),
            "attempt": job.attempt,
            "max_attempts": job.max_attempts,
            "remote_ref": job.remote_ref,
            "remote_head": job.remote_head,
            "sync_mode": job.sync_mode.as_str(),
            "sync_phase": job.sync_phase.as_str(),
            "integration_branch": job.integration_branch,
            "protected_base_branch": job.protected_base_branch,
            "pull_request_number": job.pull_request_number,
            "pull_request_url": job.pull_request_url,
            "integration_head": job.integration_head,
            "local_merge_commit": job.local_merge_commit,
            "remote_merge_commit": job.remote_merge_commit,
            "auto_merge": job.auto_merge,
            "auto_merge_armed": job.auto_merge_armed,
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
