//! Worker update-job bridge: signed dispatch store, update-job claim/state reporting and
//! `worker.update` command routing using the existing P3-09 update executor.
//!
//! Production wiring uses the existing fail-closed update verifier and artifact fetcher from
//! [`super::install`] / [`super::policy`]; deployments must inject a real release verifier and
//! fetcher through [`WorkerUpdateBridge::new`] before updates can install.

use std::fmt;
use std::sync::{Arc, Mutex};

use atrium_contracts::ids::WorkerId;
use atrium_contracts::renderer::RendererRegistration;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    UpdateJobStatus, WorkerUpdateJobDispatch, WorkerUpdateStateReport,
};
use atrium_contracts::worker::WorkerUpdateCommandPayload;

use crate::client::{ClientError, WorkerClient};
use crate::config::WorkerConfig;

use super::drain::{DrainGate, ImmediateDrainGate};
use super::gate::PendingUpdateDispatchProvider;
use super::install::{
    ExitForRestartRequester, RestartRequester, UnavailableArtifactFetcher, UpdateArtifactFetcher,
    UpdateExecutor,
};
use super::policy::{UpdateVerifierConfig, WorkerUpdateConfig};

/// Holds the latest signed update dispatch claimed from the server for `worker.update` routing.
#[derive(Default)]
pub struct LatestUpdateDispatch {
    slot: Mutex<Option<WorkerUpdateJobDispatch>>,
}

impl LatestUpdateDispatch {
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
        let Some(dispatch) = client.claim_update_job(worker_id).await? else {
            return Ok(UpdateJobOutcome::NoJob);
        };
        self.dispatcher.store(dispatch.clone());
        let executor = Arc::clone(&self.executor);
        let dispatch_for_run = dispatch.clone();
        let report = tokio::task::spawn_blocking(move || executor.execute(&dispatch_for_run, now))
            .await
            .map_err(|_| ClientError::Transport {
                operation: "update_job",
                message: "update executor task failed".to_owned(),
            })?;
        let job_id = dispatch.job_id.clone();
        let mut last_rank = status_rank(dispatch.status).saturating_sub(1);
        for status in report.events.iter().copied() {
            if status == UpdateJobStatus::Requested {
                continue;
            }
            let rank = status_rank(status);
            if rank < status_rank(dispatch.status) || rank <= last_rank {
                continue;
            }
            let state_report = build_state_report(worker_id, status, &report);
            if let Err(issues) = atrium_contracts::validation::Validate::validate(&state_report) {
                let _ = issues;
                continue;
            }
            client.report_update_state(&job_id, &state_report).await?;
            last_rank = rank;
        }
        Ok(UpdateJobOutcome::Executed {
            job_id,
            succeeded: report.succeeded(),
            restart_exit_code: report.restart_exit_code,
        })
    }
}

fn status_rank(status: UpdateJobStatus) -> u8 {
    match status {
        UpdateJobStatus::Requested => 0,
        UpdateJobStatus::Verified => 1,
        UpdateJobStatus::Draining => 2,
        UpdateJobStatus::Installed => 3,
        UpdateJobStatus::Restarted | UpdateJobStatus::Failed => 4,
    }
}

fn build_state_report(
    worker_id: WorkerId,
    status: UpdateJobStatus,
    report: &super::install::UpdateExecutionReport,
) -> WorkerUpdateStateReport {
    let mut state_report = WorkerUpdateStateReport {
        worker_id,
        status,
        installed_version: None,
        drained: None,
        restart_scheduled: None,
        error_code: None,
        error_message: None,
    };
    match status {
        UpdateJobStatus::Installed => {
            state_report
                .installed_version
                .clone_from(&report.installed_version);
            state_report.drained = Some(report.drained);
            state_report.restart_scheduled = Some(report.restart_scheduled);
        }
        UpdateJobStatus::Restarted => {
            state_report
                .installed_version
                .clone_from(&report.installed_version);
            state_report.drained = Some(report.drained);
            state_report.restart_scheduled = Some(report.restart_scheduled || report.succeeded());
        }
        UpdateJobStatus::Failed => {
            state_report.error_code = report.error_code().map(str::to_owned);
            state_report.error_message = report
                .failure
                .as_ref()
                .map(|failure| failure.message.clone());
        }
        UpdateJobStatus::Requested | UpdateJobStatus::Verified | UpdateJobStatus::Draining => {}
    }
    state_report
}
