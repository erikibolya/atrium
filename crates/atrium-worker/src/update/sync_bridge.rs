//! Worker checkout-sync job bridge: claims eligible server checkout-sync jobs with the bound
//! worker token, executes [`CheckoutSyncService`] against the project repository and reports the
//! typed result contract (`POST /api/v1/worker/checkout-sync/*`).
//!
//! Transient git/remote failures are reported as retryable infrastructure failures so the server
//! owns bounded retry/backoff semantics; divergent/non-fast-forward/unsafe-config outcomes are
//! reported as non-retryable `needs_attention`; missing origin remotes are reported as `skipped`.
//! Result submission retries bounded transient transport/5xx errors idempotently. Shutdown or
//! lease expiry never submits a stale result.

use std::fmt;
use std::time::{Duration, Instant};

use atrium_contracts::ids::{LeaseId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    CheckoutSyncMode, CheckoutSyncPhase, CheckoutSyncResultStatus, CheckoutSyncStatus,
    SyncFailureClass, WorkerCheckoutSyncJobDispatch, WorkerCheckoutSyncResultRequest,
};
use tracing::warn;

use crate::client::{ClientError, WorkerClient};
use crate::exec::CancelToken;
use crate::runtime::WorkerServices;

use super::policy::WorkerUpdateConfig;
use super::sync::{
    CheckoutSyncPolicy, CheckoutSyncRequest, CheckoutSyncService, ProtectedIntegrationSyncRequest,
    ProtectedIntegrationVerifyRequest, SyncError,
};

const MAX_RESULT_RETRIES: usize = 5;
const INITIAL_RETRY_BACKOFF: Duration = Duration::from_millis(200);
const MAX_RETRY_BACKOFF: Duration = Duration::from_secs(30);

/// Outcome of one checkout-sync claim/execute cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckoutSyncJobOutcome {
    /// No eligible job was available (`204 No Content`).
    NoJob,
    /// One job was claimed, executed and its typed result was accepted by the server.
    Submitted {
        /// Server job id.
        job_id: String,
        /// Result status submitted by the worker.
        result_status: CheckoutSyncResultStatus,
        /// Resulting server job status returned by the result endpoint.
        job_status: CheckoutSyncStatus,
        /// True when the server replayed an idempotent result.
        replayed: bool,
    },
    /// Shutdown interrupted the operation. A previous submission may have reached the server.
    Cancelled {
        /// Server job id.
        job_id: String,
    },
    /// The lease expired before execution or delivery could be confirmed.
    LeaseExpired {
        /// Server job id.
        job_id: String,
    },
}

/// Worker checkout-sync bridge wrapping the reviewed-commit sync service and result reporting.
#[derive(Clone)]
pub struct WorkerCheckoutSyncBridge {
    service: CheckoutSyncService,
}

impl fmt::Debug for WorkerCheckoutSyncBridge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerCheckoutSyncBridge")
            .field("service", &self.service)
            .finish()
    }
}

impl WorkerCheckoutSyncBridge {
    /// Creates a bridge from an existing sync service.
    #[must_use]
    pub fn new(service: CheckoutSyncService) -> Self {
        Self { service }
    }

    /// Builds a production sync bridge from worker services and validated update/git config.
    ///
    /// # Errors
    ///
    /// Returns a typed [`SyncError`] when the sync service configuration is ineligible (for
    /// example unusable isolated hooks directory or invalid credential helper path).
    pub fn production(
        services: &WorkerServices,
        update_config: &WorkerUpdateConfig,
    ) -> Result<Self, SyncError> {
        let policy = CheckoutSyncPolicy {
            allow_local_remote: update_config.allow_local_remote,
            credential_helper: update_config.credential_helper.clone(),
        };
        let service = CheckoutSyncService::new(services, policy)?;
        Ok(Self::new(service))
    }

    /// Returns the wrapped sync service.
    #[must_use]
    pub const fn service(&self) -> &CheckoutSyncService {
        &self.service
    }

    /// Claims at most one eligible checkout-sync job, runs the reviewed-commit sync against the
    /// project repository and submits the typed result contract.
    ///
    /// # Errors
    ///
    /// Returns typed [`ClientError`] for claim/result transport, auth/scope, protocol or API
    /// failures. Sync execution failures are reported as typed result responses, not as errors.
    pub async fn claim_and_execute(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        now: Timestamp,
        cancel: Option<CancelToken>,
    ) -> Result<CheckoutSyncJobOutcome, ClientError> {
        let started = Instant::now();
        let Some(job) = client.claim_checkout_sync(worker_id).await? else {
            return Ok(CheckoutSyncJobOutcome::NoJob);
        };
        let job_id = job.job_id.clone();
        if is_cancelled(cancel.as_ref()) {
            return Ok(CheckoutSyncJobOutcome::Cancelled { job_id });
        }
        // Account for time spent waiting for the HTTP response and for the
        // repository lock. A clock adjustment cannot extend a granted lease.
        let issued = job.lease_issued_at.unwrap_or(now).unix_millis();
        let ttl = job.lease_expires_at.unix_millis().saturating_sub(issued);
        let Some(deadline) = u64::try_from(ttl)
            .ok()
            .and_then(|ms| started.checked_add(Duration::from_millis(ms)))
            .filter(|deadline| *deadline > Instant::now())
        else {
            return Ok(CheckoutSyncJobOutcome::LeaseExpired { job_id });
        };
        let dispatch = job.clone();
        let mut service = self.service.clone().with_lease_deadline(deadline);
        if let Some(token) = cancel.as_ref() {
            service = service.with_cancel_token(token.clone());
        }
        let sync_result =
            match tokio::task::spawn_blocking(move || execute(&service, &dispatch)).await {
                Ok(result) => result,
                Err(_) => Err(SyncError::infrastructure(
                    "sync_failed",
                    "Checkout sync task failed.",
                    true,
                )),
            };
        if is_cancelled(cancel.as_ref()) {
            return Ok(CheckoutSyncJobOutcome::Cancelled { job_id });
        }
        if Instant::now() >= deadline {
            return Ok(CheckoutSyncJobOutcome::LeaseExpired { job_id });
        }
        let result_request = build_result_request(worker_id, &job, sync_result)?;
        let token = cancel.unwrap_or_default();
        let response = tokio::select! {
            biased;
            () = token.cancelled() => return Ok(CheckoutSyncJobOutcome::Cancelled { job_id }),
            () = tokio::time::sleep_until(deadline.into()) =>
                return Ok(CheckoutSyncJobOutcome::LeaseExpired { job_id }),
            response = submit_result_with_retry(client, &job_id, &result_request) => response?,
        };
        Ok(CheckoutSyncJobOutcome::Submitted {
            job_id,
            result_status: result_request.status,
            job_status: response.status,
            replayed: response.replayed,
        })
    }
}

fn is_cancelled(cancel: Option<&CancelToken>) -> bool {
    cancel.is_some_and(CancelToken::is_cancelled)
}

struct GitEvidence {
    remote_ref: String,
    remote_head: String,
    local_merge: Option<String>,
    remote_merge: Option<String>,
}

fn execute(
    service: &CheckoutSyncService,
    job: &WorkerCheckoutSyncJobDispatch,
) -> Result<GitEvidence, SyncError> {
    let invalid = || {
        SyncError::needs_attention(
            "sync_config_invalid",
            "Checkout sync dispatch is inconsistent with the requested mode.",
        )
    };
    let project_id = job.project_id.to_string();
    let target_commit = job.target_commit.clone();
    let authorized_repository_url = job.repository_url.clone();
    if job.sync_mode == CheckoutSyncMode::Direct {
        if job.sync_phase != CheckoutSyncPhase::Push
            || job.integration_branch.is_some()
            || job.protected_base_branch.is_some()
            || job.remote_merge_commit.is_some()
            || job.local_merge_commit.is_some()
            || job.reviewed_base_commit.is_some()
            || job.reviewed_head_commit.is_some()
        {
            return Err(invalid());
        }
        let result = service.sync_reviewed_commit(&CheckoutSyncRequest {
            project_id,
            target_branch: job.target_branch.clone(),
            target_commit,
            authorized_repository_url,
        })?;
        return Ok(GitEvidence {
            remote_ref: result.remote_ref,
            remote_head: result.remote_head.ok_or_else(invalid)?,
            local_merge: None,
            remote_merge: None,
        });
    }
    let base_branch = job.protected_base_branch.clone().ok_or_else(invalid)?;
    let integration_branch = job.integration_branch.clone().ok_or_else(invalid)?;
    if base_branch != job.target_branch || base_branch != service.default_branch() {
        return Err(invalid());
    }
    match job.sync_phase {
        CheckoutSyncPhase::Push => {
            if job.remote_merge_commit.is_some() {
                return Err(invalid());
            }
            let result =
                service.sync_protected_integration_branch(&ProtectedIntegrationSyncRequest {
                    project_id,
                    base_branch,
                    target_commit,
                    integration_branch,
                    authorized_repository_url,
                    reviewed_base_commit: job.reviewed_base_commit.clone().ok_or_else(invalid)?,
                    reviewed_head_commit: job.reviewed_head_commit.clone().ok_or_else(invalid)?,
                })?;
            Ok(GitEvidence {
                remote_ref: result.integration_ref,
                remote_head: result.integration_head.ok_or_else(invalid)?,
                local_merge: Some(result.target_commit),
                remote_merge: None,
            })
        }
        CheckoutSyncPhase::VerifyMerge => {
            if job.local_merge_commit.as_ref() != Some(&target_commit) {
                return Err(invalid());
            }
            let result =
                service.verify_protected_integration_merge(&ProtectedIntegrationVerifyRequest {
                    project_id,
                    base_branch,
                    target_commit,
                    integration_branch,
                    authorized_repository_url,
                    remote_merge_commit: job.remote_merge_commit.clone().ok_or_else(invalid)?,
                })?;
            Ok(GitEvidence {
                remote_ref: result.base_ref,
                remote_head: result.fetched_base_head,
                local_merge: Some(result.target_commit),
                remote_merge: Some(result.remote_merge_commit),
            })
        }
    }
}

fn build_result_request(
    worker_id: WorkerId,
    job: &WorkerCheckoutSyncJobDispatch,
    sync_result: Result<GitEvidence, SyncError>,
) -> Result<WorkerCheckoutSyncResultRequest, ClientError> {
    let lease_id = LeaseId::parse(&job.lease_id).map_err(|_| ClientError::Decode)?;
    match sync_result {
        Ok(outcome) => Ok(WorkerCheckoutSyncResultRequest {
            worker_id,
            lease_id,
            lease_token: job.lease_token.clone(),
            status: if outcome.local_merge.is_some() && outcome.remote_merge.is_none() {
                CheckoutSyncResultStatus::AwaitingMerge
            } else {
                CheckoutSyncResultStatus::Succeeded
            },
            remote_ref: Some(outcome.remote_ref),
            remote_head: Some(outcome.remote_head),
            integration_branch: job.integration_branch.clone(),
            local_merge_commit: outcome.local_merge,
            ancestry_verified: outcome.remote_merge.is_some(),
            remote_merge_commit: outcome.remote_merge,
            error_code: None,
            error_message: None,
            classification: None,
            retryable: false,
        }),
        Err(error) => {
            let (status, classification, retryable) = match error.class() {
                SyncFailureClass::Skipped => (
                    CheckoutSyncResultStatus::Skipped,
                    SyncFailureClass::Skipped,
                    false,
                ),
                SyncFailureClass::NeedsAttention => (
                    CheckoutSyncResultStatus::Failed,
                    SyncFailureClass::NeedsAttention,
                    false,
                ),
                SyncFailureClass::Infrastructure => (
                    CheckoutSyncResultStatus::Failed,
                    SyncFailureClass::Infrastructure,
                    error.retryable(),
                ),
            };
            Ok(WorkerCheckoutSyncResultRequest {
                worker_id,
                lease_id,
                lease_token: job.lease_token.clone(),
                status,
                remote_ref: None,
                remote_head: None,
                integration_branch: None,
                local_merge_commit: None,
                remote_merge_commit: None,
                ancestry_verified: false,
                error_code: Some(error.code().to_owned()),
                error_message: Some(error.safe_message().to_owned()),
                classification: Some(classification),
                retryable,
            })
        }
    }
}

async fn submit_result_with_retry(
    client: &WorkerClient,
    job_id: &str,
    request: &WorkerCheckoutSyncResultRequest,
) -> Result<atrium_contracts::updates::WorkerCheckoutSyncResultResponse, ClientError> {
    let mut retries = 0usize;
    let mut backoff = INITIAL_RETRY_BACKOFF;
    loop {
        match client.submit_checkout_sync_result(job_id, request).await {
            Ok(response) => return Ok(response),
            Err(error) if error.is_retryable() && retries < MAX_RESULT_RETRIES => {
                retries += 1;
                let delay = error
                    .retry_after_ms()
                    .map_or(backoff, Duration::from_millis)
                    .min(MAX_RETRY_BACKOFF);
                warn!(
                    job_id = %job_id,
                    retry = retries,
                    retry_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
                    "checkout sync result submission failed; retrying idempotently"
                );
                tokio::time::sleep(delay).await;
                backoff = backoff.saturating_mul(2).min(MAX_RETRY_BACKOFF);
            }
            Err(error) => return Err(error),
        }
    }
}
