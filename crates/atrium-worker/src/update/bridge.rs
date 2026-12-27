//! Worker update-job bridge: signed dispatch store, update-job claim/state reporting and
//! `worker.update` command routing using the existing P3-09 update executor.
//!
//! Production wiring uses the existing fail-closed update verifier and artifact fetcher from
//! [`super::install`] / [`super::policy`]; deployments must inject a real release verifier and
//! fetcher through [`WorkerUpdateBridge::new`] before updates can install.

use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Instant;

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

use super::drain::{DrainGate, ImmediateDrainGate};
use super::gate::PendingUpdateDispatchProvider;
use super::install::{
    ExitForRestartRequester, RestartOutcome, RestartRequester, UnavailableArtifactFetcher,
    UpdateArtifactFetcher, UpdateExecutor, UpdateFailure,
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
    // Serialize polls from all clones. When a terminal POST loses its reply,
    // the next poll can only repeat that POST, never the restart request.
    pending: Arc<tokio::sync::Mutex<Option<TerminalReport>>>,
}

struct TerminalReport {
    dispatch: WorkerUpdateJobDispatch,
    report: WorkerUpdateStateReport,
    restart_exit_code: Option<i32>,
}

/// A denied optional poll is different from losing the right to finish an
/// update already in progress. Only a terminal receipt can be retried without
/// a new claim (and without any more disk space for staging).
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
        let update_config =
            WorkerUpdateConfig::from_lookup(worker.data_dir(), worker.tmp_root(), |name| {
                std::env::var(name).ok()
            })
            .map_err(|error| error.to_string())?;
        let bridge = Self::new(
            update_config.clone(),
            Arc::new(UnavailableArtifactFetcher),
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
            pending: Arc::default(),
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
    /// Returns typed client transport/auth/API errors from the claim or state report calls.
    pub async fn claim_and_execute(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        now: Timestamp,
    ) -> Result<UpdateJobOutcome, ClientError> {
        self.poll(client, worker_id, now)
            .await
            .map_err(|(_, error)| error)
    }

    pub(crate) async fn poll(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        now: Timestamp,
    ) -> Result<UpdateJobOutcome, (UpdatePhase, ClientError)> {
        let started = Instant::now();
        let mut pending = self.pending.lock().await;
        self.dispatcher.clear();
        if pending.is_none() {
            let Some(mut dispatch) = client
                .claim_update_job(worker_id)
                .await
                .map_err(|error| (UpdatePhase::Claim, error))?
            else {
                return Ok(UpdateJobOutcome::NoJob);
            };
            if dispatch.status.is_terminal()
                || dispatch.attempt == 0
                || !atrium_contracts::ids::is_canonical_uuid_v7(&dispatch.job_id)
            {
                return Err((UpdatePhase::Transition, ClientError::Decode));
            }
            let (report, restart_exit_code) = match self
                .run(client, worker_id, &mut dispatch, now, started)
                .await
            {
                Ok(outcome) => {
                    let code = match outcome {
                        RestartOutcome::ExitForRestart { exit_code } => Some(exit_code),
                        RestartOutcome::HandedOff => None,
                    };
                    (
                        state_report(worker_id, &dispatch, UpdateJobStatus::Restarted),
                        code,
                    )
                }
                Err(StepError::Local(failure)) => {
                    let mut failed = state_report(worker_id, &dispatch, UpdateJobStatus::Failed);
                    failed.error_code = Some(failure.code);
                    failed.error_message = Some(failure.message);
                    (failed, None)
                }
                // A missing acknowledgement says nothing about the remote
                // state. Leave the job available for authoritative redelivery.
                Err(StepError::Delivery(error)) => return Err((UpdatePhase::Transition, error)),
            };
            *pending = Some(TerminalReport {
                dispatch,
                report,
                restart_exit_code,
            });
        }
        let terminal = pending
            .as_ref()
            .ok_or((UpdatePhase::Terminal, ClientError::Decode))?;
        if terminal.report.worker_id != worker_id {
            return Err((UpdatePhase::Terminal, ClientError::Decode));
        }
        acknowledge(client, &terminal.dispatch, &terminal.report)
            .await
            .map_err(|error| (UpdatePhase::Terminal, error))?;
        let mut delivered = pending
            .take()
            .ok_or((UpdatePhase::Terminal, ClientError::Decode))?;
        let succeeded = delivered.report.status == UpdateJobStatus::Restarted;
        let job_id = delivered.dispatch.job_id.clone();
        if succeeded {
            // Legacy command routing can see the receipt but cannot perform
            // the installation again using a completed dispatch.
            delivered.dispatch.status = UpdateJobStatus::Restarted;
            self.dispatcher.store(delivered.dispatch);
        }
        Ok(UpdateJobOutcome::Executed {
            job_id,
            succeeded,
            restart_exit_code: delivered.restart_exit_code,
        })
    }

    async fn run(
        &self,
        client: &WorkerClient,
        worker_id: WorkerId,
        dispatch: &mut WorkerUpdateJobDispatch,
        now: Timestamp,
        started: Instant,
    ) -> Result<RestartOutcome, StepError> {
        let release = self.executor.verify(dispatch, now, started)?;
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
        acknowledge(
            client,
            dispatch,
            &state_report(worker_id, dispatch, UpdateJobStatus::Installed),
        )
        .await?;
        // A failed handoff must retain this committed installation evidence.
        dispatch.status = UpdateJobStatus::Installed;
        let executor = Arc::clone(&self.executor);
        Ok(
            tokio::task::spawn_blocking(move || executor.restart(&release, &plan))
                .await
                .map_err(executor_error)??,
        )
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
