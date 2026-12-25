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
use std::time::Duration;

use atrium_contracts::ids::{LeaseId, WorkerId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    CheckoutSyncResultStatus, CheckoutSyncStatus, SyncFailureClass, WorkerCheckoutSyncJobDispatch,
    WorkerCheckoutSyncResultRequest,
};
use tracing::warn;

use crate::client::{ClientError, WorkerClient};
use crate::exec::CancelToken;
use crate::protocol::timestamp_now;
use crate::runtime::WorkerServices;

use super::policy::WorkerUpdateConfig;
use super::sync::{
    CheckoutSyncOutcome, CheckoutSyncPolicy, CheckoutSyncRequest, CheckoutSyncService, SyncError,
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
    /// Shutdown/cancellation interrupted execution; no result was submitted (lease recovery owns
    /// reconciliation).
    Cancelled {
        /// Server job id.
        job_id: String,
    },
    /// The claimed lease had already expired; no result was submitted.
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
        let Some(job) = client.claim_checkout_sync(worker_id).await? else {
            return Ok(CheckoutSyncJobOutcome::NoJob);
        };
        let job_id = job.job_id.clone();
        if is_cancelled(cancel.as_ref()) {
            return Ok(CheckoutSyncJobOutcome::Cancelled { job_id });
        }
        if now.unix_millis() > job.lease_expires_at.unix_millis() {
            return Ok(CheckoutSyncJobOutcome::LeaseExpired { job_id });
        }
        let request = CheckoutSyncRequest {
            project_id: job.project_id.as_uuid().to_string(),
            target_branch: job.target_branch.clone(),
            target_commit: job.target_commit.clone(),
        };
        let service = match cancel.as_ref() {
            Some(token) => self.service.clone().with_cancel_token(token.clone()),
            None => self.service.clone(),
        };
        let sync_result =
            match tokio::task::spawn_blocking(move || service.sync_reviewed_commit(&request)).await
            {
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
        if timestamp_now().unix_millis() > job.lease_expires_at.unix_millis() {
            return Ok(CheckoutSyncJobOutcome::LeaseExpired { job_id });
        }
        let result_request = build_result_request(worker_id, &job, sync_result)?;
        let response = submit_result_with_retry(client, &job_id, &result_request).await?;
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

fn build_result_request(
    worker_id: WorkerId,
    job: &WorkerCheckoutSyncJobDispatch,
    sync_result: Result<CheckoutSyncOutcome, SyncError>,
) -> Result<WorkerCheckoutSyncResultRequest, ClientError> {
    let lease_id = LeaseId::parse(&job.lease_id).map_err(|_| ClientError::Decode)?;
    match sync_result {
        Ok(outcome) => Ok(WorkerCheckoutSyncResultRequest {
            worker_id,
            lease_id,
            lease_token: job.lease_token.clone(),
            status: CheckoutSyncResultStatus::Succeeded,
            remote_ref: Some(outcome.remote_ref),
            remote_head: outcome
                .remote_head
                .or_else(|| Some(outcome.target_commit.clone())),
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
