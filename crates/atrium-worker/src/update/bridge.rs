//! Worker update-job bridge: signed dispatch store, update-job claim/state reporting and
//! `worker.update` command routing using the existing P3-09 update executor.
//!
//! Production wiring enables pinned HTTPS delivery only for an explicitly approved release.

use std::fmt;
use std::sync::{Arc, Mutex};

use atrium_contracts::ids::WorkerId;
use atrium_contracts::renderer::RendererRegistration;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    UpdateJobStatus, WorkerUpdateJobDispatch, WorkerUpdateStateReport,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::WorkerUpdateCommandPayload;

use crate::client::{ClientError, WorkerClient};
use crate::config::WorkerConfig;

use super::delivery::{MANIFEST_PIN_ENV, RELEASE_BASE_ENV, RESTART_APPROVAL_ENV};
use super::drain::{DrainGate, ImmediateDrainGate};
use super::gate::PendingUpdateDispatchProvider;
use super::install::{
    ExitForRestartRequester, RestartOutcome, RestartPlan, RestartRequester,
    UnavailableArtifactFetcher, UpdateArtifactFetcher, UpdateExecutor, UpdateFailure,
    VerificationStart, VerifiedRelease,
};
use super::policy::{UpdateVerifierConfig, WorkerUpdateConfig};

/// Holds the latest signed update dispatch claimed from the server for `worker.update` routing.
#[derive(Default)]
pub struct LatestUpdateDispatch {
    slot: Mutex<Option<WorkerUpdateJobDispatch>>,
}

impl LatestUpdateDispatch {
    fn clear(&self) {
        if let Ok(mut slot) = self.slot.lock() {
            *slot = None;
        }
    }

    /// Stores a claimed signed dispatch for matching `worker.update` command payloads.
    pub fn store(&self, dispatch: WorkerUpdateJobDispatch) {
        if let Ok(mut slot) = self.slot.lock() {
            *slot = Some(dispatch);
        }
    }

    /// Returns the latest dispatch when its payload matches the command payload exactly.
    #[must_use]
    pub fn matching(
        &self,
        payload: &WorkerUpdateCommandPayload,
    ) -> Option<WorkerUpdateJobDispatch> {
        self.slot
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .filter(|dispatch| dispatch.payload == *payload)
    }
}

impl PendingUpdateDispatchProvider for LatestUpdateDispatch {
    fn dispatch_for(
        &self,
        payload: &WorkerUpdateCommandPayload,
    ) -> Option<WorkerUpdateJobDispatch> {
        self.matching(payload)
    }
}

/// Result of one update-job poll/claim cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateJobOutcome {
    /// No active update job was available (`204 No Content`).
    NoJob,
    /// One update job was claimed and executed (successfully or with a typed failure reported).
    Executed {
        /// Update job id.
        job_id: String,
        /// True when the update installed and requested a restart handoff.
        succeeded: bool,
        /// Restart exit code when exit-for-restart was requested.
        restart_exit_code: Option<i32>,
    },
}

/// Worker update-job bridge owning the update executor and latest signed dispatch.
#[derive(Clone)]
pub struct WorkerUpdateBridge {
    dispatcher: Arc<LatestUpdateDispatch>,
    executor: Arc<UpdateExecutor>,
    update_root: std::path::PathBuf,
    // Approved releases cannot be installed again to recover a missing ACK.
    pinned: bool,
    delivery: Arc<tokio::sync::Mutex<Delivery>>,
}

const MAX_DELIVERY_FAILURES: u8 = 8;

#[derive(Default)]
struct Delivery {
    pending: Option<PendingReport>,
    redelivery: Option<(WorkerId, WorkerUpdateJobDispatch, VerificationStart)>,
    failures: u8,
    stopped: Option<ClientError>,
}

// Delivery and activation have different commit points. Hold the same lock
// until the runtime has processed any in-flight control response. Dropping
// this receipt leaves a managed selection pending and cannot replay it.
pub(crate) struct UpdateReceipt<'a> {
    bridge: &'a WorkerUpdateBridge,
    delivery: tokio::sync::MutexGuard<'a, Delivery>,
}

fn reconciliation() -> ClientError {
    ClientError::Conflict {
        code: "update_reconciliation_required".into(),
        message: "Managed update requires manual reconciliation before restart.".into(),
    }
}

impl UpdateReceipt<'_> {
    pub(crate) fn requires_heartbeat(&self) -> bool {
        self.bridge.executor.is_managed()
            && self
                .delivery
                .pending
                .as_ref()
                .is_some_and(|p| p.report.status == UpdateJobStatus::Restarted)
    }

    pub(crate) async fn finish(
        mut self,
        heartbeat_confirmed: bool,
    ) -> Result<UpdateJobOutcome, ClientError> {
        let Some(mut delivered) = self.delivery.pending.take() else {
            return Ok(UpdateJobOutcome::NoJob);
        };
        let succeeded = delivered.report.status == UpdateJobStatus::Restarted;
        if self.bridge.executor.is_managed() {
            if !succeeded || !heartbeat_confirmed {
                return Err(reconciliation());
            }
            #[cfg(target_os = "linux")]
            {
                let executor = self.bridge.executor();
                let dispatch = delivered.dispatch.clone();
                let started = delivered.started;
                tokio::task::spawn_blocking(move || executor.commit_managed(&dispatch, started))
                    .await
                    .map_err(|_| reconciliation())?
                    .map_err(|_| reconciliation())?;
            }
        }
        let job_id = delivered.dispatch.job_id.clone();
        if succeeded {
            // Legacy command routing can see the receipt but cannot perform
            // the installation again using a completed dispatch.
            delivered.dispatch.status = UpdateJobStatus::Restarted;
            self.bridge.dispatcher.store(delivered.dispatch);
        }
        Ok(UpdateJobOutcome::Executed {
            job_id,
            succeeded,
            restart_exit_code: delivered.restart_exit_code,
        })
    }
}

struct PendingReport {
    #[cfg(target_os = "linux")]
    started: VerificationStart,
    dispatch: WorkerUpdateJobDispatch,
    report: WorkerUpdateStateReport,
    restart: Option<(VerifiedRelease, RestartPlan)>,
    restart_exit_code: Option<i32>,
}

impl PendingReport {
    fn fail(&mut self, failure: UpdateFailure) {
        self.report = state_report(
            self.report.worker_id,
            &self.dispatch,
            UpdateJobStatus::Failed,
        );
        self.report.error_code = Some(failure.code);
        self.report.error_message = Some(failure.message);
    }

    async fn handoff(&mut self, executor: Arc<UpdateExecutor>) -> Result<(), ClientError> {
        // Consume before yielding. If this future is cancelled or the task
        // panics, no later poll can submit a second restart request.
        let (release, plan) = self.restart.take().ok_or(ClientError::Encode)?;
        self.dispatch.status = UpdateJobStatus::Installed;
        match tokio::task::spawn_blocking(move || executor.restart(&release, &plan))
            .await
            .map_err(|_| ClientError::Encode)?
        {
            Ok(outcome) => {
                self.restart_exit_code = match outcome {
                    RestartOutcome::ExitForRestart { exit_code } => Some(exit_code),
                    RestartOutcome::HandedOff => None,
                };
                self.report = state_report(
                    self.report.worker_id,
                    &self.dispatch,
                    UpdateJobStatus::Restarted,
                );
            }
            Err(failure) => self.fail(failure),
        }
        Ok(())
    }
}

/// A denied optional poll is different from losing the right to finish an
/// update already in progress. Terminal includes an installed receipt waiting
/// for handoff: neither case requires another claim or staging space.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdatePhase {
    Claim,
    Transition,
    Terminal,
}

#[derive(Debug, thiserror::Error)]
enum StepError {
    #[error(transparent)]
    Local(#[from] UpdateFailure),
    #[error(transparent)]
    Delivery(#[from] ClientError),
}

impl fmt::Debug for WorkerUpdateBridge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerUpdateBridge")
            .field("update_root", &self.update_root)
            .finish_non_exhaustive()
    }
}

impl WorkerUpdateBridge {
    // Keep approval, delivery budget and pending receipts shared, while
    // passing the control loop's cancellation to every blocking stage.
    pub(crate) fn for_runtime(&self, shutdown: crate::exec::CancelToken) -> Self {
        let mut bridge = self.clone();
        Arc::make_mut(&mut bridge.executor).shutdown = shutdown;
        bridge
    }

    /// Creates a production bridge from worker configuration using the existing fail-closed
    /// update verifier/fetcher.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error when the update environment settings are malformed.
    pub fn production(
        worker: &WorkerConfig,
        renderers: &[RendererRegistration],
    ) -> Result<Self, String> {
        let (bridge, _) = Self::production_with_config(worker, renderers)?;
        Ok(bridge)
    }

    /// Creates the production bridge and returns the validated update/git configuration so the
    /// runtime can also wire the checkout-sync policy from the same settings.
    ///
    /// # Errors
    ///
    /// Returns a fixed configuration error when the update environment settings are malformed.
    pub fn production_with_config(
        worker: &WorkerConfig,
        _renderers: &[RendererRegistration],
    ) -> Result<(Self, WorkerUpdateConfig), String> {
        Self::for_launch(worker, false)
    }

    /// Shared startup and preflight configuration. Only the fixed Linux launcher
    /// may opt into delivery. Never infer permission from the environment alone.
    ///
    /// # Errors
    /// Returns fixed diagnostics for inconsistent settings or unsafe state.
    pub fn for_launch(
        worker: &WorkerConfig,
        managed: bool,
    ) -> Result<(Self, WorkerUpdateConfig), String> {
        use super::policy::{UPDATE_JOB_ENV, UpdateConfigError};
        let update_config =
            WorkerUpdateConfig::from_lookup(worker.data_dir(), worker.tmp_root(), |name| {
                std::env::var(name).ok()
            })
            .map_err(|error| error.to_string())?;
        let configured = |name| std::env::var_os(name).is_some();
        let verifier = if managed
            || [
                MANIFEST_PIN_ENV,
                RELEASE_BASE_ENV,
                RESTART_APPROVAL_ENV,
                UPDATE_JOB_ENV,
            ]
            .into_iter()
            .any(configured)
        {
            if configured(super::policy::UPDATE_TRUSTED_KEYS_ENV)
                && configured(super::policy::UPDATE_TRUSTED_KEYS_FILE_ENV)
            {
                return Err(super::policy::UpdateConfigError::InvalidTrustedKeys.to_string());
            }
            let verifier =
                UpdateVerifierConfig::approved(update_config.trusted_keys.clone(), |name| {
                    std::env::var(name).ok()
                })
                .map_err(|error| error.to_string())?;
            let job = std::env::var(UPDATE_JOB_ENV).unwrap_or_default();
            if !managed
                || std::env::var_os(super::policy::UPDATE_ROOT_ENV)
                    .is_some_and(|s| s.is_empty() || s.to_str().is_none_or(|v| v.trim() != v))
            {
                return Err(UpdateConfigError::InvalidLauncher.to_string());
            }
            #[cfg(target_os = "linux")]
            super::install::managed::validate_root(&update_config.update_root)
                .map_err(|_| UpdateConfigError::InvalidLauncher.to_string())?;
            verifier
                .for_managed_job(job)
                .map_err(|error| error.to_string())?
        } else {
            UpdateVerifierConfig::from_worker_config(&update_config)
        };
        let fetcher: Arc<dyn UpdateArtifactFetcher> = match &verifier.approval {
            Some(approval) => approval.clone(),
            None => Arc::new(UnavailableArtifactFetcher),
        };
        let bridge = Self::with_verifier(
            update_config.clone(),
            verifier,
            fetcher,
            Arc::new(ImmediateDrainGate),
            Arc::new(ExitForRestartRequester::default()),
        );
        Ok((bridge, update_config))
    }

    /// Creates a bridge with explicit update configuration and injectable adapters.
    #[must_use]
    pub fn new(
        update_config: WorkerUpdateConfig,
        fetcher: Arc<dyn UpdateArtifactFetcher>,
        drain_gate: Arc<dyn DrainGate>,
        restart_requester: Arc<dyn RestartRequester>,
    ) -> Self {
        let verifier = UpdateVerifierConfig::from_worker_config(&update_config);
        Self::with_verifier(
            update_config,
            verifier,
            fetcher,
            drain_gate,
            restart_requester,
        )
    }

    /// Creates a bridge with an explicit verifier configuration (tests/release-pipeline wiring).
    #[must_use]
    pub fn with_verifier(
        update_config: WorkerUpdateConfig,
        verifier: UpdateVerifierConfig,
        fetcher: Arc<dyn UpdateArtifactFetcher>,
        drain_gate: Arc<dyn DrainGate>,
        restart_requester: Arc<dyn RestartRequester>,
    ) -> Self {
        let pinned = verifier.approval.is_some();
        let executor = UpdateExecutor::new(
            update_config.update_root.clone(),
            verifier,
            fetcher,
            drain_gate,
            restart_requester,
            update_config.max_artifact_bytes,
        );
        Self {
            dispatcher: Arc::new(LatestUpdateDispatch::default()),
            executor: Arc::new(executor),
            update_root: update_config.update_root,
            pinned,
            delivery: Arc::default(),
        }
    }

    /// Returns the pending dispatch provider for [`super::UpdateAwareExecutor`].
    #[must_use]
    pub fn dispatcher(&self) -> Arc<dyn PendingUpdateDispatchProvider> {
        Arc::clone(&self.dispatcher) as Arc<dyn PendingUpdateDispatchProvider>
    }

    /// Returns the shared update executor.
    #[must_use]
    pub fn executor(&self) -> Arc<UpdateExecutor> {
        Arc::clone(&self.executor)
    }

    /// Update root directory.
    #[must_use]
    pub fn update_root(&self) -> &std::path::Path {
        &self.update_root
    }

    /// Claims the active update job (if any), executes it with the existing update module and
    /// reports each lifecycle state back to the server.
    ///
    /// # Errors
    ///
    /// Returns typed client transport/auth/API errors. Managed activation requires
    /// the runtime's control exchange and cannot use this standalone entry point.
    pub async fn claim_and_execute(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        now: Timestamp,
    ) -> Result<UpdateJobOutcome, ClientError> {
        if self.executor.is_managed() {
            return Err(reconciliation());
        }
        let receipt = self
            .poll(client, worker_id, now)
            .await
            .map_err(|(_, e)| e)?;
        receipt.finish(false).await
    }

    pub(crate) async fn poll(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        now: Timestamp,
    ) -> Result<UpdateReceipt<'_>, (UpdatePhase, ClientError)> {
        let started = VerificationStart::capture(now);
        let mut delivery = self.delivery.lock().await;
        if let Some(error) = &delivery.stopped {
            return Err((UpdatePhase::Terminal, error.clone()));
        }
        let result = self
            .advance(client, worker_id, started, &mut delivery)
            .await;
        match result {
            Ok(()) => {
                delivery.failures = 0;
                if delivery.pending.is_some() && self.executor.is_managed() {
                    // This launcher approves one job. Never claim another
                    // after a terminal ACK, including failed local handoffs.
                    delivery.stopped = Some(reconciliation());
                }
                Ok(UpdateReceipt {
                    bridge: self,
                    delivery,
                })
            }
            // Idle transport outages do not spend a job's delivery budget.
            // Only ordinary workers may disable optional polling on denial.
            Err((UpdatePhase::Claim, error))
                if delivery.failures == 0
                    && error != ClientError::Decode
                    && (!self.executor.is_managed() || error.is_retryable()) =>
            {
                Err((UpdatePhase::Claim, error))
            }
            Err((phase, error)) => {
                delivery.failures += 1;
                let stop = if !error.is_retryable() && error != ClientError::Decode {
                    error
                } else if delivery.failures >= MAX_DELIVERY_FAILURES {
                    ClientError::Conflict {
                        code: "update_delivery_exhausted".into(),
                        message:
                            "Update acknowledgement unavailable; inspect the job and local state."
                                .into(),
                    }
                } else {
                    return Err((
                        if phase == UpdatePhase::Claim {
                            UpdatePhase::Transition
                        } else {
                            phase
                        },
                        error,
                    ));
                };
                delivery.stopped = Some(stop.clone());
                Err((UpdatePhase::Terminal, stop))
            }
        }
    }

    async fn advance(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        started: VerificationStart,
        delivery: &mut Delivery,
    ) -> Result<(), (UpdatePhase, ClientError)> {
        self.dispatcher.clear();
        let pending = &mut delivery.pending;
        if pending.is_none() {
            let expected = match &delivery.redelivery {
                Some((worker, _, _)) if *worker != worker_id => {
                    return Err((UpdatePhase::Transition, reconciliation()));
                }
                Some((_, job, _)) => Some(job.job_id.as_str()),
                None => self.executor.managed_job(),
            };
            let Some(dispatch) = client
                .claim_expected_update_job(worker_id, expected)
                .await
                .map_err(|error| match error {
                    ClientError::Conflict { .. } if expected.is_some() => {
                        (UpdatePhase::Transition, reconciliation())
                    }
                    other => (UpdatePhase::Claim, other),
                })?
            else {
                // A malformed poll alone never accepted a job. Once an
                // acknowledged transition may be missing, even SKIP LOCKED
                // must keep work paused until the same job is redelivered.
                if delivery.redelivery.is_some() {
                    return Err((
                        UpdatePhase::Transition,
                        ClientError::Transport {
                            operation: "update_job",
                            message: "update redelivery unavailable".into(),
                        },
                    ));
                }
                return Ok(());
            };
            // Check independently of the server. Never issue a failed
            // receipt for a job outside this launcher's approval.
            if expected.is_some_and(|id| id != dispatch.job_id) {
                return Err((UpdatePhase::Transition, reconciliation()));
            }
            if dispatch.status.is_terminal()
                || dispatch.attempt == 0
                || !atrium_contracts::ids::is_canonical_uuid_v7(&dispatch.job_id)
            {
                return Err((UpdatePhase::Transition, ClientError::Decode));
            }
            let started = if let Some((_, prior, original)) = &delivery.redelivery {
                if prior.signed_manifest != dispatch.signed_manifest
                    || prior.payload != dispatch.payload
                    || dispatch.attempt <= prior.attempt
                {
                    return Err((UpdatePhase::Transition, reconciliation()));
                }
                *original
            } else {
                started
            };
            delivery.redelivery = Some((worker_id, dispatch.clone(), started));
            let mut next = PendingReport {
                #[cfg(target_os = "linux")]
                started,
                report: state_report(worker_id, &dispatch, UpdateJobStatus::Installed),
                dispatch,
                restart: None,
                restart_exit_code: None,
            };
            match self
                .install(client, worker_id, &next.dispatch, started)
                .await
            {
                Ok(restart) => next.restart = Some(restart),
                Err(StepError::Local(failure)) => next.fail(failure),
                Err(StepError::Delivery(error)) => return Err((UpdatePhase::Transition, error)),
            }
            *pending = Some(next);
        }
        let terminal = pending
            .as_mut()
            .ok_or((UpdatePhase::Terminal, ClientError::Decode))?;
        if terminal.report.worker_id != worker_id {
            return Err((UpdatePhase::Terminal, ClientError::Encode));
        }
        if terminal.report.status == UpdateJobStatus::Installed {
            if let Err(error) = acknowledge(client, &terminal.dispatch, &terminal.report).await {
                // Legacy unpinned executors can resume an existing installation
                // via authoritative redelivery. A pinned release is single-use.
                if !self.pinned {
                    *pending = None;
                    return Err((UpdatePhase::Transition, error));
                }
                return Err((UpdatePhase::Terminal, error));
            }
            terminal
                .handoff(self.executor())
                .await
                .map_err(|error| (UpdatePhase::Terminal, error))?;
        }
        acknowledge(client, &terminal.dispatch, &terminal.report)
            .await
            .map_err(|error| (UpdatePhase::Terminal, error))?;
        delivery.redelivery = None;
        Ok(())
    }

    async fn install(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        dispatch: &WorkerUpdateJobDispatch,
        started: VerificationStart,
    ) -> Result<(VerifiedRelease, RestartPlan), StepError> {
        let release = self.executor.verify(dispatch, started)?;
        // An active state can be redelivered after a lost response. Repeat
        // that state with its new claim attempt, never an earlier transition.
        if matches!(
            dispatch.status,
            UpdateJobStatus::Requested | UpdateJobStatus::Verified
        ) {
            acknowledge(
                client,
                dispatch,
                &state_report(worker_id, dispatch, UpdateJobStatus::Verified),
            )
            .await?;
        }
        if dispatch.status != UpdateJobStatus::Installed {
            acknowledge(
                client,
                dispatch,
                &state_report(worker_id, dispatch, UpdateJobStatus::Draining),
            )
            .await?;
        }
        let executor = Arc::clone(&self.executor);
        let (release, plan) = tokio::task::spawn_blocking(move || {
            executor.drain(&release)?;
            let plan = executor.install(&release)?;
            Ok::<_, UpdateFailure>((release, plan))
        })
        .await
        .map_err(executor_error)??;
        Ok((release, plan))
    }
}

fn executor_error(_: tokio::task::JoinError) -> ClientError {
    ClientError::Transport {
        operation: "update_job",
        message: "update executor task failed".to_owned(),
    }
}

fn state_report(
    worker_id: WorkerId,
    dispatch: &WorkerUpdateJobDispatch,
    status: UpdateJobStatus,
) -> WorkerUpdateStateReport {
    let installed = matches!(
        status,
        UpdateJobStatus::Installed | UpdateJobStatus::Restarted
    );
    WorkerUpdateStateReport {
        worker_id,
        attempt: dispatch.attempt,
        status,
        installed_version: installed.then(|| dispatch.payload.target_version.clone()),
        drained: installed.then_some(true),
        restart_scheduled: installed.then_some(status == UpdateJobStatus::Restarted),
        error_code: None,
        error_message: None,
    }
}

async fn acknowledge(
    client: &WorkerClient,
    dispatch: &WorkerUpdateJobDispatch,
    report: &WorkerUpdateStateReport,
) -> Result<(), ClientError> {
    report.validate().map_err(|_| ClientError::Encode)?;
    let view = client
        .report_update_state(&dispatch.job_id, report)
        .await?
        .job;
    let payload = &dispatch.payload;
    let expected_message = report.error_message.as_deref().map(|message| {
        atrium_core::redaction::RedactionConfig::default()
            .with_max_chars(1000)
            .redact_text(message)
    });
    let retained =
        report.status == UpdateJobStatus::Failed && dispatch.status == UpdateJobStatus::Installed;
    let installed = retained
        .then_some(payload.target_version.as_str())
        .or(report.installed_version.as_deref());
    if view.job_id != dispatch.job_id
        || view.worker_id != report.worker_id
        || view.status != report.status
        || view.attempt != dispatch.attempt
        || view.manifest != dispatch.signed_manifest.manifest
        || view.signing_key_id != dispatch.signed_manifest.signing_key_id
        || view.target_version != payload.target_version
        || view.expected_commit != payload.expected_commit
        || view.sha256 != payload.sha256
        || view.artifact_url != payload.artifact_url
        || view.restart_policy != payload.restart_policy
        || view.drain_timeout_ms != payload.drain_timeout_ms
        || view.finished_at.is_some() != report.status.is_terminal()
        || (report.status == UpdateJobStatus::Draining && view.drain_deadline_at.is_none())
        || view.last_error_code != report.error_code
        || view.last_error_message != expected_message
        || view.installed_version.as_deref() != installed
        || view.drained != retained.then_some(true).or(report.drained)
        || view.restart_scheduled != retained.then_some(false).or(report.restart_scheduled)
    {
        return Err(ClientError::Decode);
    }
    Ok(())
}
