//! Signed update verification, staged confinement, atomic release swap and restart handoff
//! (P3-09).
//!
//! The executor verifies the signed manifest (trusted key, expiry, expected version/commit,
//! payload consistency, artifact hash), drains active leases through a runtime `DrainGate`, fetches
//! the worker + first-party renderer + dependency bundle through an injected
//! `UpdateArtifactFetcher` (production requires an approved HTTPS base),
//! stages every component in a confined directory under the configured update root, verifies all
//! component hashes, moves the complete release into `releases/<version>-<hash>` and atomically
//! swaps the `current` pointer. Any failure before the pointer swap leaves the old release and
//! pointer intact. Restart is requested through an injected `RestartRequester` (default
//! exit-for-restart handoff for systemd `Restart=always`).

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    UpdateJobStatus, UpdateManifest, UpdateVerificationFailure, WorkerUpdateJobDispatch,
    canonical_manifest_bytes, verify_staged_bundle_hashes, verify_update_payload_matches_manifest,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

static UNIQUE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn unique_suffix() -> String {
    let sequence = UNIQUE_SEQUENCE.fetch_add(1, Ordering::SeqCst);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    format!("{}-{sequence}-{nanos}", std::process::id())
}

use super::drain::DrainGate;
use super::policy::UpdateVerifierConfig;
use crate::cleanup::cargo::{directory, is_link};
use crate::exec::CancelToken;

#[cfg(target_os = "linux")]
pub(super) mod managed;
mod release;
mod replay;
pub(super) use release::{VerificationStart, VerifiedRelease};
use release::{conflict, read_pointer};

/// Update artifact fetch transport abstraction.
pub trait UpdateArtifactFetcher: Send + Sync {
    /// Fetches the artifact bytes for a validated https URL, returning an error when the bundle
    /// transport is unavailable or the download fails. Implementations must enforce `max_bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateFailure`] with a typed stage/code on failure.
    fn fetch(&self, artifact_url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateFailure>;

    /// Interrupt network I/O on shutdown or revocation. Synchronous adapters
    /// can use the default; the caller checks cancellation again on return.
    ///
    /// # Errors
    /// Returns a typed transport failure when cancelled or unavailable.
    fn fetch_cancellable(
        &self,
        artifact_url: &str,
        max_bytes: u64,
        _shutdown: &CancelToken,
    ) -> Result<Vec<u8>, UpdateFailure> {
        self.fetch(artifact_url, max_bytes)
    }
}

/// Fail-closed artifact fetcher used without an explicit approval.
#[derive(Debug, Clone, Copy, Default)]
pub struct UnavailableArtifactFetcher;

impl UpdateArtifactFetcher for UnavailableArtifactFetcher {
    fn fetch(&self, _artifact_url: &str, _max_bytes: u64) -> Result<Vec<u8>, UpdateFailure> {
        Err(UpdateFailure::new(
            "verified",
            "artifact_fetch_unavailable",
            "No update artifact fetcher is configured on this worker.",
            false,
        ))
    }
}

/// Restart plan passed to the configured restart requester.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestartPlan {
    /// Update job id.
    pub job_id: String,
    /// Release id now active.
    pub release_id: String,
    /// Previous release id (if any).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_release: Option<String>,
    /// Installed version.
    pub installed_version: String,
    /// Expected/installed commit.
    pub expected_commit: String,
}

/// Restart handoff result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestartOutcome {
    /// Process should exit for restart (for example systemd `Restart=always`/exit-for-restart).
    ExitForRestart {
        /// Proposed exit code.
        exit_code: i32,
    },
    /// Restart was handed off to an external supervisor (tests/simulation).
    HandedOff,
}

/// Restart requester abstraction.
pub trait RestartRequester: Send + Sync {
    /// Requests restart into the installed release.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateFailure`] when restart handoff fails.
    fn request_restart(&self, plan: &RestartPlan) -> Result<RestartOutcome, UpdateFailure>;
}

/// Default production restart requester: exit-for-restart handoff (`EX_TEMPFAIL` exit code so
/// systemd `Restart=always` starts the new release).
#[derive(Debug, Clone, Copy)]
pub struct ExitForRestartRequester {
    exit_code: i32,
}

impl Default for ExitForRestartRequester {
    fn default() -> Self {
        Self { exit_code: 75 }
    }
}

impl ExitForRestartRequester {
    /// Creates a requester with a custom exit code.
    #[must_use]
    pub const fn new(exit_code: i32) -> Self {
        Self { exit_code }
    }
}

impl RestartRequester for ExitForRestartRequester {
    fn request_restart(&self, _plan: &RestartPlan) -> Result<RestartOutcome, UpdateFailure> {
        Ok(RestartOutcome::ExitForRestart {
            exit_code: self.exit_code,
        })
    }
}

/// Typed update execution failure (fixed, secret-free message; stage identifies lifecycle point).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFailure {
    /// Lifecycle stage where failure occurred.
    pub stage: &'static str,
    /// Stable error code.
    pub code: String,
    /// Fixed safe message.
    pub message: String,
    /// Advisory retryability.
    pub retryable: bool,
}

impl UpdateFailure {
    /// Creates a failure.
    #[must_use]
    pub fn new(
        stage: &'static str,
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Self {
            stage,
            code: code.into(),
            message: message.into(),
            retryable,
        }
    }

    /// Maps a verification failure to a typed update failure.
    #[must_use]
    pub fn from_verification(stage: &'static str, failure: UpdateVerificationFailure) -> Self {
        Self::new(stage, failure.code(), failure.message(), false)
    }
}

impl std::fmt::Display for UpdateFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for UpdateFailure {}

/// Current release pointer content stored at `<update_root>/current`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentReleasePointer {
    /// Active release id.
    pub release_id: String,
    /// Installed version.
    pub version: String,
    /// Installed commit.
    pub commit: String,
    /// Canonical manifest hash (`sha256:...`).
    pub manifest_hash: String,
}

/// Successful/terminal update execution report with lifecycle event trail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateExecutionReport {
    /// Lifecycle states reached in order (ends with `Restarted` or `Failed`).
    pub events: Vec<UpdateJobStatus>,
    /// Installed version on success (or target version when installed before failure).
    pub installed_version: Option<String>,
    /// Whether active leases were drained.
    pub drained: bool,
    /// Whether restart was scheduled/requested.
    pub restart_scheduled: bool,
    /// Release id installed/active after execution.
    pub release_id: Option<String>,
    /// Previous release id before this update.
    pub previous_release: Option<String>,
    /// Restart exit code when exit-for-restart was requested.
    pub restart_exit_code: Option<i32>,
    /// True when the target release was already active and fetch/swap was skipped.
    pub already_installed: bool,
    /// Typed failure when execution failed.
    pub failure: Option<UpdateFailure>,
}

impl UpdateExecutionReport {
    /// True when the update succeeded.
    #[must_use]
    pub const fn succeeded(&self) -> bool {
        self.failure.is_none()
    }

    /// Terminal status (`restarted` on success, `failed` otherwise).
    #[must_use]
    pub const fn terminal_status(&self) -> UpdateJobStatus {
        if self.failure.is_none() {
            UpdateJobStatus::Restarted
        } else {
            UpdateJobStatus::Failed
        }
    }

    /// Error code when failed.
    #[must_use]
    pub fn error_code(&self) -> Option<&str> {
        self.failure.as_ref().map(|failure| failure.code.as_str())
    }
}

/// Worker update executor with injected verifier/fetcher/drain/restart adapters.
#[derive(Clone)]
pub struct UpdateExecutor {
    pub(super) shutdown: CancelToken,
    update_root: PathBuf,
    verifier: UpdateVerifierConfig,
    fetcher: Arc<dyn UpdateArtifactFetcher>,
    drain_gate: Arc<dyn DrainGate>,
    restart_requester: Arc<dyn RestartRequester>,
    max_artifact_bytes: u64,
}

impl std::fmt::Debug for UpdateExecutor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UpdateExecutor")
            .field("update_root", &self.update_root)
            .field("verifier", &self.verifier)
            .field("max_artifact_bytes", &self.max_artifact_bytes)
            .finish_non_exhaustive()
    }
}

impl UpdateExecutor {
    /// Creates an executor with explicit adapters.
    #[must_use]
    pub fn new(
        update_root: impl Into<PathBuf>,
        verifier: UpdateVerifierConfig,
        fetcher: Arc<dyn UpdateArtifactFetcher>,
        drain_gate: Arc<dyn DrainGate>,
        restart_requester: Arc<dyn RestartRequester>,
        max_artifact_bytes: u64,
    ) -> Self {
        Self {
            shutdown: CancelToken::new(),
            update_root: update_root.into(),
            verifier,
            fetcher,
            drain_gate,
            restart_requester,
            max_artifact_bytes,
        }
    }

    /// Returns the configured update root.
    #[must_use]
    pub fn update_root(&self) -> &Path {
        &self.update_root
    }

    pub(super) fn is_managed(&self) -> bool {
        self.managed_job().is_some()
    }

    pub(super) fn managed_job(&self) -> Option<&str> {
        self.verifier.managed_job.as_deref()
    }

    // Only the runtime bridge interleaves installation with server receipts
    // and a heartbeat. Neither standalone entry point can consume this job.
    pub(super) fn standalone_rejection(&self) -> Option<UpdateExecutionReport> {
        self.is_managed().then(|| {
            Self::fail(
                Vec::new(),
                None,
                None,
                false,
                UpdateFailure::new(
                    "requested",
                    "managed_runtime_required",
                    "Managed updates require the worker runtime control exchange.",
                    false,
                ),
            )
        })
    }

    /// Reads the active release pointer (if any).
    #[must_use]
    pub fn current_pointer(&self) -> Option<CurrentReleasePointer> {
        read_current_pointer(&self.update_root)
    }

    /// Executes one unmanaged signed dispatch. Managed jobs require the runtime bridge.
    #[must_use]
    pub fn execute(
        &self,
        dispatch: &WorkerUpdateJobDispatch,
        now: Timestamp,
    ) -> UpdateExecutionReport {
        if let Some(rejection) = self.standalone_rejection() {
            return rejection;
        }
        let mut events = Vec::new();
        let release = match self.verify(dispatch, VerificationStart::capture(now)) {
            Ok(release) => release,
            Err(error) => return Self::fail(events, None, None, false, error),
        };
        events.push(UpdateJobStatus::Verified);
        events.push(UpdateJobStatus::Draining);
        let previous = || self.current_pointer().map(|p| p.release_id);
        if let Err(error) = self.drain(&release) {
            return Self::fail(events, None, previous(), false, error);
        }
        let plan = match self.install(&release) {
            Ok(plan) => plan,
            Err(error) => return Self::fail(events, None, previous(), true, error),
        };
        events.push(UpdateJobStatus::Installed);
        match self.restart(&release, &plan) {
            Ok(outcome) => {
                events.push(UpdateJobStatus::Restarted);
                UpdateExecutionReport {
                    events,
                    installed_version: Some(plan.installed_version),
                    drained: true,
                    restart_scheduled: true,
                    already_installed: plan.previous_release.as_ref() == Some(&plan.release_id),
                    release_id: Some(plan.release_id),
                    previous_release: plan.previous_release,
                    restart_exit_code: match outcome {
                        RestartOutcome::ExitForRestart { exit_code } => Some(exit_code),
                        RestartOutcome::HandedOff => None,
                    },
                    failure: None,
                }
            }
            Err(failure) => Self::fail(
                events,
                Some(plan.installed_version),
                Some(plan.release_id),
                true,
                failure,
            ),
        }
    }

    // The polling bridge uses the same stages as the command handler, with
    // a committed state acknowledgement between consecutive stages.
    pub(super) fn verify(
        &self,
        dispatch: &WorkerUpdateJobDispatch,
        started: VerificationStart,
    ) -> Result<VerifiedRelease, UpdateFailure> {
        if dispatch.status.is_terminal()
            || self.managed_job().is_some_and(|job| job != dispatch.job_id)
            || dispatch.attempt == 0
            || !atrium_contracts::ids::is_canonical_uuid_v7(&dispatch.job_id)
        {
            return Err(UpdateFailure::new(
                "verified",
                "invalid_dispatch",
                "Expected an active worker update delivery.",
                false,
            ));
        }
        let signed = &dispatch.signed_manifest;
        let payload = &dispatch.payload;
        let rejected = |failure| UpdateFailure::from_verification("verified", failure);
        verify_update_payload_matches_manifest(&signed.manifest, payload).map_err(rejected)?;
        let verified = self
            .verifier
            .verify(
                signed,
                &payload.target_version,
                &payload.expected_commit,
                &payload.artifact_url,
                &payload.sha256,
                &payload.sha256,
                started.now,
            )
            .map_err(rejected)?;
        if payload.signature != signed.signature {
            return Err(rejected(UpdateVerificationFailure::PayloadManifestMismatch));
        }
        VerifiedRelease::new(verified, dispatch, started, self.shutdown.clone())
    }

    pub(super) fn drain(&self, release: &VerifiedRelease) -> Result<(), UpdateFailure> {
        release.check_time()?;
        let timeout = release.manifest.drain_timeout_ms;
        let started = Instant::now();
        let report = self
            .drain_gate
            .drain(timeout)
            .map_err(|error| match error {
                super::drain::DrainGateError::Unavailable => UpdateFailure::new(
                    "draining",
                    "drain_gate_unavailable",
                    "Worker drain gate is not wired to the runtime.",
                    false,
                ),
                super::drain::DrainGateError::Failed => {
                    UpdateFailure::new("draining", "drain_failed", "Worker drain failed.", true)
                }
            })?;
        if !report.drained
            || report.timed_out
            || report.cancelled
            || report.active_at_end != 0
            || report.waited_ms > timeout
            || started.elapsed() > Duration::from_millis(timeout)
        {
            return Err(UpdateFailure::new(
                "draining",
                "drain_timeout",
                "Active leases did not drain within the update timeout.",
                true,
            ));
        }
        release.check_time()
    }

    pub(super) fn install(&self, release: &VerifiedRelease) -> Result<RestartPlan, UpdateFailure> {
        release.check_time()?;
        #[cfg(target_os = "linux")]
        if self.verifier.managed_job.is_some() {
            managed::validate_root(&self.update_root)?;
        }
        let root = prepare_update_root(&self.update_root)?;
        let _lock = self
            .verifier
            .approval
            .as_ref()
            .map(|_| replay::lock(&root))
            .transpose()?;
        let previous = read_pointer(&root.join("current"))?;
        if self.verifier.managed_job.is_some() && previous.is_some() {
            return Err(conflict());
        }
        if self.verifier.approval.is_some() {
            replay::check(&root, release, previous.as_ref())?;
        }
        if previous.as_ref() == Some(&release.pointer) {
            release.verify_files(&root, self.max_artifact_bytes)?;
        } else if release.resume_installed
            || previous.as_ref().is_some_and(|p| {
                p.manifest_hash == release.pointer.manifest_hash
                    || p.release_id == release.pointer.release_id
            })
        {
            return Err(conflict());
        } else {
            self.stage_verify_and_swap(&root, release, previous.as_ref())?;
        }
        Ok(RestartPlan {
            job_id: release.job_id.clone(),
            release_id: release.pointer.release_id.clone(),
            previous_release: previous.map(|p| p.release_id),
            installed_version: release.pointer.version.clone(),
            expected_commit: release.pointer.commit.clone(),
        })
    }

    pub(super) fn restart(
        &self,
        release: &VerifiedRelease,
        plan: &RestartPlan,
    ) -> Result<RestartOutcome, UpdateFailure> {
        // The server acknowledgement may have waited on authorization or
        // network I/O. Verify the active files again before the handoff.
        let _lock = self
            .verifier
            .approval
            .as_ref()
            .map(|_| replay::lock(&self.update_root))
            .transpose()?;
        release.verify_files(&self.update_root, self.max_artifact_bytes)?;
        if read_pointer(&self.update_root.join("current"))?.as_ref() != Some(&release.pointer) {
            return Err(conflict());
        }
        if self.verifier.approval.is_some() {
            release.check_time()?;
            replay::consume(&self.update_root, release)?;
        }
        release.check_time()?;
        self.restart_requester.request_restart(plan)
    }

    fn fail(
        mut events: Vec<UpdateJobStatus>,
        installed_version: Option<String>,
        previous_release: Option<String>,
        drained: bool,
        failure: UpdateFailure,
    ) -> UpdateExecutionReport {
        events.push(UpdateJobStatus::Failed);
        UpdateExecutionReport {
            events,
            installed_version,
            drained,
            restart_scheduled: false,
            release_id: previous_release.clone(),
            previous_release,
            restart_exit_code: None,
            already_installed: false,
            failure: Some(failure),
        }
    }

    fn stage_verify_and_swap(
        &self,
        root: &Path,
        release: &VerifiedRelease,
        previous_pointer: Option<&CurrentReleasePointer>,
    ) -> Result<(), UpdateFailure> {
        let pointer_json = serde_json::to_vec_pretty(&release.pointer).map_err(|_| conflict())?;
        create_confined_dir(root, &root.join("releases"))?;
        let final_dir = release_dir(root, &release.pointer.release_id);
        if !final_dir.try_exists().map_err(|_| conflict())? {
            self.stage(root, release, &pointer_json, &final_dir)?;
        }
        // A previous attempt might have moved the directory just before
        // losing its response. Verify all bytes before choosing it.
        release.verify_files(root, self.max_artifact_bytes)?;
        if self.verifier.approval.is_some() {
            replay::same_job(root, release)?;
        }
        #[cfg(target_os = "linux")]
        if self.verifier.managed_job.is_some() {
            managed::prepare(root, release)?;
        }
        let current_path = root.join("current");
        let temp_path = root.join(format!("current.next-{}", unique_suffix()));
        let mut file = fs::File::create_new(&temp_path).map_err(|_| install_io())?;
        let result = (|| {
            file.write_all(&pointer_json)
                .and_then(|()| file.sync_all())
                .map_err(|_| install_io())?;
            drop(file);
            if read_pointer(&current_path)?.as_ref() != previous_pointer
                || read_pointer(&temp_path)?.as_ref() != Some(&release.pointer)
            {
                return Err(conflict());
            }
            release.check_time()?;
            // Same-directory atomic replacement. Never move the old pointer
            // away first, even if a sharing violation prevents the rename.
            fs::rename(&temp_path, &current_path).map_err(|_| install_io())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp_path);
        }
        result
    }

    fn stage(
        &self,
        root: &Path,
        release: &VerifiedRelease,
        pointer_json: &[u8],
        final_dir: &Path,
    ) -> Result<(), UpdateFailure> {
        let manifest = &release.manifest;
        let job_component = sanitize_component(&release.job_id)?;
        create_confined_dir(root, &root.join("staging"))?;
        let staging = root
            .join("staging")
            .join(format!("{job_component}-{}", unique_suffix()));
        fs::create_dir(&staging).map_err(|_| install_io())?;
        let result = (|| -> Result<(), UpdateFailure> {
            let mut hashes = BTreeMap::new();

            // Fetch and stage worker artifact.
            release.check_time()?;
            let worker_bytes =
                self.fetch_component(&manifest.worker.artifact_url, manifest.worker.size_bytes)?;
            verify_component_hash(
                "worker",
                &worker_bytes,
                &manifest.worker.sha256,
                UpdateVerificationFailure::HashMismatch,
            )?;
            write_component_file(&staging, "worker/atrium-worker", &worker_bytes)?;
            hashes.insert("worker".to_owned(), sha256_prefixed(&worker_bytes));
            drop(worker_bytes);

            // Fetch and stage first-party renderer adapters.
            for renderer in &manifest.renderers {
                release.check_time()?;
                let name = renderer_component_name(renderer.name);
                let bytes = self.fetch_component(&renderer.artifact_url, renderer.size_bytes)?;
                verify_component_hash(
                    &format!("renderer:{name}"),
                    &bytes,
                    &renderer.sha256,
                    UpdateVerificationFailure::BundleMismatch,
                )?;
                write_component_file(&staging, &format!("renderers/{name}/adapter"), &bytes)?;
                hashes.insert(format!("renderer:{name}"), sha256_prefixed(&bytes));
            }

            // Fetch and stage dependency bundles.
            for dependency in &manifest.dependencies {
                release.check_time()?;
                let name = sanitize_component(&dependency.name)?;
                let bytes =
                    self.fetch_component(&dependency.artifact_url, dependency.size_bytes)?;
                verify_component_hash(
                    &format!("dependency:{name}"),
                    &bytes,
                    &dependency.sha256,
                    UpdateVerificationFailure::BundleMismatch,
                )?;
                write_component_file(&staging, &format!("dependencies/{name}/bundle"), &bytes)?;
                hashes.insert(format!("dependency:{name}"), sha256_prefixed(&bytes));
            }

            verify_staged_bundle_hashes(manifest, &hashes)
                .map_err(|failure| UpdateFailure::from_verification("installed", failure))?;

            write_component_file(&staging, "manifest.json", pointer_json)?;
            if self.verifier.approval.is_some() {
                write_component_file(&staging, "delivery", release.job_id.as_bytes())?;
            }
            #[cfg(target_os = "linux")]
            if self.verifier.managed_job.is_some() {
                managed::stage(&staging, release)?;
            }
            release.check_time()?;
            if !directory(&root.join("releases")) || !directory(&root.join("staging")) {
                return Err(conflict());
            }
            fs::rename(&staging, final_dir).map_err(|_| install_io())
        })();
        if result.is_err() && directory(&root.join("staging")) && directory(&staging) {
            let _ = fs::remove_dir_all(&staging);
        }
        result
    }

    fn fetch_component(
        &self,
        artifact_url: &str,
        expected_size: u64,
    ) -> Result<Vec<u8>, UpdateFailure> {
        if expected_size == 0 || expected_size > self.max_artifact_bytes {
            return Err(UpdateFailure::new(
                "verified",
                "artifact_too_large",
                "Update artifact exceeds the configured size cap.",
                false,
            ));
        }
        // The approved transport requires the exact signed Content-Length.
        // Existing injected adapters take a ceiling and report short/long
        // bodies through the executor's size_mismatch check below.
        let limit = if self.verifier.approval.is_some() {
            expected_size
        } else {
            self.max_artifact_bytes
        };
        let bytes = self
            .fetcher
            .fetch_cancellable(artifact_url, limit, &self.shutdown)?;
        if self.shutdown.is_cancelled() {
            return Err(cancelled());
        }
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) != expected_size {
            return Err(UpdateFailure::new(
                "verified",
                "size_mismatch",
                "Update artifact size does not match the manifest.",
                false,
            ));
        }
        Ok(bytes)
    }
}

/// Fixed diagnostic for transports interrupted by worker shutdown or revocation.
#[must_use]
pub fn cancelled() -> UpdateFailure {
    UpdateFailure::new(
        "draining",
        "update_cancelled",
        "Worker update cancelled.",
        false,
    )
}

fn verify_component_hash(
    _component: &str,
    bytes: &[u8],
    expected: &Sha256Hash,
    mismatch_failure: UpdateVerificationFailure,
) -> Result<(), UpdateFailure> {
    if sha256_prefixed(bytes) == expected.as_str() {
        Ok(())
    } else {
        Err(UpdateFailure::from_verification(
            "verified",
            mismatch_failure,
        ))
    }
}

fn sha256_prefixed(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(7 + 64);
    output.push_str("sha256:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn manifest_hash_prefixed(manifest: &UpdateManifest) -> Result<String, UpdateFailure> {
    let bytes = canonical_manifest_bytes(manifest).map_err(|_| {
        UpdateFailure::new(
            "verified",
            "manifest_invalid",
            "Update manifest could not be canonically encoded.",
            false,
        )
    })?;
    Ok(sha256_prefixed(&bytes))
}

fn prepare_update_root(root: &Path) -> Result<PathBuf, UpdateFailure> {
    if !root.is_absolute() {
        return Err(UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Update root must be an absolute path.",
            false,
        ));
    }
    if let Ok(metadata) = fs::symlink_metadata(root) {
        if is_link(&metadata) || !metadata.is_dir() {
            return Err(UpdateFailure::new(
                "installed",
                "path_escape",
                "Update root must be a real directory, not a symlink.",
                false,
            ));
        }
    } else {
        fs::create_dir_all(root).map_err(|_| {
            UpdateFailure::new(
                "installed",
                "install_io_failed",
                "Failed to create update root.",
                false,
            )
        })?;
    }
    let canonical = fs::canonicalize(root).map_err(|_| {
        UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Failed to resolve update root.",
            false,
        )
    })?;
    if !canonical.is_dir() {
        return Err(UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Update root is not a directory.",
            false,
        ));
    }
    Ok(canonical)
}

fn create_confined_dir(root: &Path, dir: &Path) -> Result<(), UpdateFailure> {
    if !directory(root) {
        return Err(conflict());
    }
    let mut path = root.to_path_buf();
    for part in dir.strip_prefix(root).map_err(|_| conflict())?.components() {
        let std::path::Component::Normal(name) = part else {
            return Err(conflict());
        };
        path.push(name);
        if let Err(err) = fs::create_dir(&path)
            && err.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(install_io());
        }
        if !directory(&path) {
            return Err(conflict());
        }
    }
    Ok(())
}

fn install_io() -> UpdateFailure {
    UpdateFailure::new(
        "installed",
        "install_io_failed",
        "Failed to store the verified worker release.",
        false,
    )
}

fn write_component_file(staging: &Path, relative: &str, bytes: &[u8]) -> Result<(), UpdateFailure> {
    if relative.starts_with('/') || relative.contains("..") || relative.contains('\\') {
        return Err(UpdateFailure::new(
            "installed",
            "path_escape",
            "Release component path is invalid.",
            false,
        ));
    }
    let path = staging.join(relative);
    if let Some(parent) = path.parent() {
        create_confined_dir(staging, parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    let mut file = options.open(&path).map_err(|_| {
        UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Failed to create staged release component.",
            false,
        )
    })?;
    file.write_all(bytes).map_err(|_| {
        UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Failed to write staged release component.",
            false,
        )
    })?;
    file.sync_all().map_err(|_| install_io())
}

fn sanitize_component(value: &str) -> Result<String, UpdateFailure> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(UpdateFailure::new(
            "installed",
            "path_escape",
            "Update component identifier is invalid.",
            false,
        ));
    }
    let sanitized: String = trimmed
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.starts_with('.')
        || sanitized.contains("..")
        || sanitized.chars().all(|character| character == '_')
    {
        return Err(UpdateFailure::new(
            "installed",
            "path_escape",
            "Update component identifier is unsafe.",
            false,
        ));
    }
    Ok(sanitized)
}

fn release_id_for(manifest: &UpdateManifest, manifest_hash: &str) -> String {
    let version: String = manifest
        .target_version
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect();
    let commit_prefix = &manifest.expected_commit[..12.min(manifest.expected_commit.len())];
    let hash_prefix = &manifest_hash[7..19.min(manifest_hash.len())];
    format!("{version}-{commit_prefix}-{hash_prefix}")
}

fn release_dir(root: &Path, release_id: &str) -> PathBuf {
    root.join("releases").join(release_id)
}

fn renderer_component_name(adapter: atrium_contracts::renderer::RendererAdapter) -> &'static str {
    match adapter {
        atrium_contracts::renderer::RendererAdapter::StaticHtml => "static-html",
        atrium_contracts::renderer::RendererAdapter::PlaywrightWeb => "playwright-web",
        atrium_contracts::renderer::RendererAdapter::BlazorStatic => "blazor-static",
    }
}

/// Reads `<update_root>/current` if present and valid.
#[must_use]
pub fn read_current_pointer(update_root: &Path) -> Option<CurrentReleasePointer> {
    if !directory(update_root) {
        return None;
    }
    read_pointer(&update_root.join("current")).ok().flatten()
}
