//! Signed update verification, staged confinement, atomic release swap and restart handoff
//! (P3-09).
//!
//! The executor verifies the signed manifest (trusted key, expiry, expected version/commit,
//! payload consistency, artifact hash), drains active leases through a runtime `DrainGate`, fetches
//! the worker + first-party renderer + dependency bundle through an injected
//! `UpdateArtifactFetcher` (production fails closed until the release bundle transport is wired),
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
use std::time::{SystemTime, UNIX_EPOCH};

use atrium_contracts::ids::Sha256Hash;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    UpdateJobStatus, UpdateManifest, UpdateVerificationFailure, VerifiedUpdate,
    WorkerUpdateJobDispatch, canonical_manifest_bytes, verify_staged_bundle_hashes,
    verify_update_payload_matches_manifest,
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

/// Update artifact fetch transport abstraction.
pub trait UpdateArtifactFetcher: Send + Sync {
    /// Fetches the artifact bytes for a validated https URL, returning an error when the bundle
    /// transport is unavailable or the download fails. Implementations must enforce `max_bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateFailure`] with a typed stage/code on failure.
    fn fetch(&self, artifact_url: &str, max_bytes: u64) -> Result<Vec<u8>, UpdateFailure>;
}

/// Fail-closed artifact fetcher used until the release bundle transport is wired.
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

    /// Reads the active release pointer (if any).
    #[must_use]
    pub fn current_pointer(&self) -> Option<CurrentReleasePointer> {
        read_current_pointer(&self.update_root)
    }

    /// Executes one signed update dispatch with an explicit verification instant.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn execute(
        &self,
        dispatch: &WorkerUpdateJobDispatch,
        now: Timestamp,
    ) -> UpdateExecutionReport {
        let mut events = Vec::new();
        let signed = &dispatch.signed_manifest;
        let payload = &dispatch.payload;

        // 1. Validate payload/manifest consistency and signed manifest before any fetch/drain.
        if let Err(failure) = verify_update_payload_matches_manifest(&signed.manifest, payload) {
            return Self::fail(
                events,
                None,
                None,
                false,
                false,
                UpdateFailure::from_verification("verified", failure),
            );
        }
        let verified: VerifiedUpdate = match self.verifier.verify(
            signed,
            &payload.target_version,
            &payload.expected_commit,
            &payload.artifact_url,
            &payload.sha256,
            &payload.sha256,
            now,
        ) {
            Ok(verified) => verified,
            Err(failure) => {
                return Self::fail(
                    events,
                    None,
                    None,
                    false,
                    false,
                    UpdateFailure::from_verification("verified", failure),
                );
            }
        };
        events.push(UpdateJobStatus::Verified);
        let manifest = verified.manifest;
        let manifest_hash = match manifest_hash_prefixed(&manifest) {
            Ok(hash) => hash,
            Err(failure) => {
                return Self::fail(events, None, None, false, false, failure);
            }
        };
        let previous_pointer = read_current_pointer(&self.update_root);

        // Ensure the confined update root exists and is not a symlink.
        let root = match prepare_update_root(&self.update_root) {
            Ok(root) => root,
            Err(failure) => {
                return Self::fail(
                    events,
                    None,
                    previous_pointer.map(|p| p.release_id),
                    false,
                    false,
                    failure,
                );
            }
        };

        // 2. Drain active leases (bounded).
        events.push(UpdateJobStatus::Draining);
        let drain_report = match self.drain_gate.drain(manifest.drain_timeout_ms) {
            Ok(report) => report,
            Err(error) => {
                let failure = match error {
                    super::drain::DrainGateError::Unavailable => UpdateFailure::new(
                        "draining",
                        "drain_gate_unavailable",
                        "Worker drain gate is not wired to the runtime.",
                        false,
                    ),
                    super::drain::DrainGateError::Failed => {
                        UpdateFailure::new("draining", "drain_failed", "Worker drain failed.", true)
                    }
                };
                return Self::fail(
                    events,
                    None,
                    previous_pointer.map(|p| p.release_id),
                    false,
                    false,
                    failure,
                );
            }
        };
        if !drain_report.drained || drain_report.timed_out {
            let failure = UpdateFailure::new(
                "draining",
                "drain_timeout",
                "Active leases did not drain within the update timeout.",
                true,
            );
            return Self::fail(
                events,
                None,
                previous_pointer.map(|p| p.release_id),
                false,
                false,
                failure,
            );
        }
        let drained = true;

        // 3. Idempotent skip when the exact manifest release is already active.
        let already_installed = previous_pointer.as_ref().is_some_and(|pointer| {
            pointer.manifest_hash == manifest_hash
                && release_dir(&root, &pointer.release_id).is_dir()
        });
        let (release_id, previous_release) = if already_installed {
            if let Some(pointer) = previous_pointer.clone() {
                let previous = Some(pointer.release_id.clone());
                (pointer.release_id, previous)
            } else {
                return Self::fail(
                    events,
                    None,
                    None,
                    drained,
                    false,
                    UpdateFailure::new(
                        "installed",
                        "install_conflict",
                        "Active release pointer disappeared during update.",
                        false,
                    ),
                );
            }
        } else {
            match self.stage_verify_and_swap(
                &root,
                &dispatch.job_id,
                &manifest,
                &manifest_hash,
                previous_pointer.as_ref(),
            ) {
                Ok(installed) => installed,
                Err(failure) => {
                    return Self::fail(
                        events,
                        None,
                        previous_pointer.map(|p| p.release_id),
                        drained,
                        false,
                        failure,
                    );
                }
            }
        };
        events.push(UpdateJobStatus::Installed);

        // 4. Request restart handoff.
        let plan = RestartPlan {
            job_id: dispatch.job_id.clone(),
            release_id: release_id.clone(),
            previous_release: previous_release.clone(),
            installed_version: manifest.target_version.clone(),
            expected_commit: manifest.expected_commit.clone(),
        };
        match self.restart_requester.request_restart(&plan) {
            Ok(outcome) => {
                events.push(UpdateJobStatus::Restarted);
                let exit_code = match outcome {
                    RestartOutcome::ExitForRestart { exit_code } => Some(exit_code),
                    RestartOutcome::HandedOff => None,
                };
                UpdateExecutionReport {
                    events,
                    installed_version: Some(manifest.target_version.clone()),
                    drained,
                    restart_scheduled: true,
                    release_id: Some(release_id),
                    previous_release,
                    restart_exit_code: exit_code,
                    already_installed,
                    failure: None,
                }
            }
            Err(failure) => Self::fail(
                events,
                Some(manifest.target_version.clone()),
                Some(release_id),
                drained,
                false,
                failure,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fail(
        mut events: Vec<UpdateJobStatus>,
        installed_version: Option<String>,
        previous_release: Option<String>,
        drained: bool,
        restart_scheduled: bool,
        failure: UpdateFailure,
    ) -> UpdateExecutionReport {
        events.push(UpdateJobStatus::Failed);
        UpdateExecutionReport {
            events,
            installed_version,
            drained,
            restart_scheduled,
            release_id: previous_release.clone(),
            previous_release,
            restart_exit_code: None,
            already_installed: false,
            failure: Some(failure),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn stage_verify_and_swap(
        &self,
        root: &Path,
        job_id: &str,
        manifest: &UpdateManifest,
        manifest_hash: &str,
        previous_pointer: Option<&CurrentReleasePointer>,
    ) -> Result<(String, Option<String>), UpdateFailure> {
        let job_component = sanitize_component(job_id)?;
        let staging = root
            .join("staging")
            .join(format!("{job_component}-{}", unique_suffix()));
        create_confined_dir(root, &staging)?;
        let result = (|| -> Result<(String, Option<String>), UpdateFailure> {
            let mut hashes = BTreeMap::new();

            // Fetch and stage worker artifact.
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

            // Fetch and stage first-party renderer adapters.
            for renderer in &manifest.renderers {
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

            // Write deterministic release metadata inside the staged tree before swap.
            let pointer = CurrentReleasePointer {
                release_id: release_id_for(manifest, manifest_hash),
                version: manifest.target_version.clone(),
                commit: manifest.expected_commit.clone(),
                manifest_hash: manifest_hash.to_owned(),
            };
            let pointer_json = serde_json::to_vec_pretty(&pointer).map_err(|_| {
                UpdateFailure::new(
                    "installed",
                    "install_io_failed",
                    "Failed to encode release metadata.",
                    false,
                )
            })?;
            write_component_file(&staging, "manifest.json", &pointer_json)?;
            fs::create_dir_all(root.join("releases")).map_err(|_| {
                UpdateFailure::new(
                    "installed",
                    "install_io_failed",
                    "Failed to prepare releases directory.",
                    false,
                )
            })?;
            let final_dir = release_dir(root, &pointer.release_id);
            if final_dir.exists() {
                let existing = read_release_pointer_file(&final_dir);
                if existing.as_ref() != Some(&pointer) {
                    return Err(UpdateFailure::new(
                        "installed",
                        "install_conflict",
                        "Target release directory already exists with different metadata.",
                        false,
                    ));
                }
                let _ = fs::remove_dir_all(&staging);
            } else if fs::rename(&staging, &final_dir).is_err() {
                // Another process may have moved the same release; verify metadata.
                if read_release_pointer_file(&final_dir).as_ref() != Some(&pointer) {
                    return Err(UpdateFailure::new(
                        "installed",
                        "install_io_failed",
                        "Failed to move staged release into place.",
                        false,
                    ));
                }
                let _ = fs::remove_dir_all(&staging);
            }

            // Atomic pointer swap (temp file -> current).
            let current_path = root.join("current");
            let temp_path = root.join(format!("current.next-{}", unique_suffix()));
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            let mut file = options.open(&temp_path).map_err(|_| {
                UpdateFailure::new(
                    "installed",
                    "install_io_failed",
                    "Failed to prepare current release pointer.",
                    false,
                )
            })?;
            file.write_all(&pointer_json).map_err(|_| {
                UpdateFailure::new(
                    "installed",
                    "install_io_failed",
                    "Failed to write release pointer.",
                    false,
                )
            })?;
            let _ = file.sync_all();
            drop(file);
            if replace_file(&temp_path, &current_path).is_err() {
                let _ = fs::remove_file(&temp_path);
                return Err(UpdateFailure::new(
                    "installed",
                    "install_io_failed",
                    "Failed to swap current release pointer.",
                    false,
                ));
            }
            Ok((
                pointer.release_id,
                previous_pointer.map(|pointer| pointer.release_id.clone()),
            ))
        })();
        if result.is_err() && staging.exists() {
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
        let bytes = self.fetcher.fetch(artifact_url, self.max_artifact_bytes)?;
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
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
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
    fs::create_dir_all(dir).map_err(|_| {
        UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Failed to create confined staging directory.",
            false,
        )
    })?;
    let canonical = fs::canonicalize(dir).map_err(|_| {
        UpdateFailure::new(
            "installed",
            "install_io_failed",
            "Failed to resolve confined staging directory.",
            false,
        )
    })?;
    if !canonical.starts_with(root) || !canonical.is_dir() {
        return Err(UpdateFailure::new(
            "installed",
            "path_escape",
            "Staging directory escaped the update root.",
            false,
        ));
    }
    Ok(())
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
        fs::create_dir_all(parent).map_err(|_| {
            UpdateFailure::new(
                "installed",
                "install_io_failed",
                "Failed to create release component directory.",
                false,
            )
        })?;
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
    let _ = file.sync_all();
    Ok(())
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
    let content = fs::read(update_root.join("current")).ok()?;
    serde_json::from_slice::<CurrentReleasePointer>(&content).ok()
}

fn read_release_pointer_file(release_dir: &Path) -> Option<CurrentReleasePointer> {
    let content = fs::read(release_dir.join("manifest.json")).ok()?;
    serde_json::from_slice::<CurrentReleasePointer>(&content).ok()
}

fn replace_file(temp: &Path, target: &Path) -> std::io::Result<()> {
    match fs::rename(temp, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            // Windows may not replace an existing destination atomically; perform a bounded
            // backup-swap fallback confined to the same update root (old pointer restored on
            // failure). On Unix the rename above is atomic and this path is not taken.
            if !target.exists() {
                return Err(error);
            }
            let backup = target.with_extension(format!("prev-{}", unique_suffix()));
            fs::rename(target, &backup)?;
            match fs::rename(temp, target) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                    Ok(())
                }
                Err(swap_error) => {
                    let _ = fs::rename(&backup, target);
                    Err(swap_error)
                }
            }
        }
    }
}
