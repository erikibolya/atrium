//! Worker-side trusted update configuration, signature verifier wiring, build reporting and
//! stale-renderer/design.render gate (P3-09).
//!
//! Production verification requires explicit single-release approval;
//! the deterministic fixture verifier is for tests/fixtures only and must never be
//! configured in production. Unknown build/commit/renderer values are reported honestly and never
//! fabricated.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use atrium_contracts::domain::ProtocolFailureClass;
use atrium_contracts::renderer::RendererRegistration;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    PlatformExpectation, StaleBuildEvaluation, TrustedUpdateKey, TrustedUpdateKeys, UpdateManifest,
    UpdateSignatureVerifier, UpdateVerificationFailure, UpdateVerificationRequest,
    WorkerBuildReport, evaluate_stale_build, verify_fixture_signature, verify_signed_update,
};
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{CommandEnvelope, CommandError, CommandPayload};

use super::delivery::Approval;
use crate::config::{build_commit, worker_version};

/// Environment variable selecting the worker update/release root (defaults to `<data>/updates`).
pub const UPDATE_ROOT_ENV: &str = "ATRIUM_WORKER_UPDATE_ROOT";
/// Owner-selected job, provisioned while the fixed worker is stopped.
pub const UPDATE_JOB_ENV: &str = "ATRIUM_WORKER_UPDATE_JOB_ID";
/// Environment variable holding trusted update public keys (`key_id=public_key,...`).
pub const UPDATE_TRUSTED_KEYS_ENV: &str = "ATRIUM_WORKER_UPDATE_TRUSTED_KEYS";
/// Environment variable holding a file with trusted update public keys (one `key_id=key` per line).
pub const UPDATE_TRUSTED_KEYS_FILE_ENV: &str = "ATRIUM_WORKER_UPDATE_TRUSTED_KEYS_FILE";
/// Environment variable selecting the restart handoff mode (currently `exit`).
pub const UPDATE_RESTART_MODE_ENV: &str = "ATRIUM_WORKER_UPDATE_RESTART_MODE";
/// Environment variable capping downloaded update artifact bytes.
pub const UPDATE_MAX_ARTIFACT_BYTES_ENV: &str = "ATRIUM_WORKER_UPDATE_MAX_ARTIFACT_BYTES";
/// Environment variable permitting local filesystem git remotes (tests/local only; default false).
pub const GIT_ALLOW_LOCAL_REMOTE_ENV: &str = "ATRIUM_WORKER_GIT_ALLOW_LOCAL_REMOTE";
/// Environment variable pointing at an owner-managed git credential helper executable.
pub const GIT_CREDENTIAL_HELPER_ENV: &str = "ATRIUM_WORKER_GIT_CREDENTIAL_HELPER";

/// Default maximum update artifact size accepted by the worker fetcher (256 MiB).
pub const DEFAULT_MAX_ARTIFACT_BYTES: u64 = 256 * 1024 * 1024;
/// Hard maximum update artifact size (aligned with the contract manifest cap).
pub const MAX_ALLOWED_ARTIFACT_BYTES: u64 = 1_073_741_824;

/// Worker update configuration errors (fixed, secret-free messages).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateConfigError {
    /// A production approval needs the fixed Linux launcher and a private state directory.
    #[error(
        "Approved delivery requires Linux --launch-managed, a job UUIDv7 and a private update root"
    )]
    InvalidLauncher,
    /// Missing or invalid single-release policy.
    #[error(
        "Worker update requires Ed25519 keys, a manifest pin, HTTPS base and matching restart approval"
    )]
    InvalidApproval,
    /// Trusted key list is malformed or duplicated.
    #[error("ATRIUM_WORKER_UPDATE_TRUSTED_KEYS is malformed")]
    InvalidTrustedKeys,
    /// Trusted key file cannot be read or is malformed.
    #[error("ATRIUM_WORKER_UPDATE_TRUSTED_KEYS_FILE is unavailable or malformed")]
    InvalidTrustedKeyFile,
    /// Restart mode is not recognized.
    #[error("ATRIUM_WORKER_UPDATE_RESTART_MODE must be exit")]
    InvalidRestartMode,
    /// Artifact byte cap is out of range.
    #[error("ATRIUM_WORKER_UPDATE_MAX_ARTIFACT_BYTES has an invalid value")]
    InvalidMaxArtifactBytes,
    /// Local remote flag is not a boolean (`0|1|true|false`).
    #[error("ATRIUM_WORKER_GIT_ALLOW_LOCAL_REMOTE has an invalid value")]
    InvalidLocalRemoteFlag,
    /// Credential helper path is malformed.
    #[error("ATRIUM_WORKER_GIT_CREDENTIAL_HELPER is malformed")]
    InvalidCredentialHelper,
}

/// Restart handoff mode for installed updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartMode {
    /// Exit with the documented exit-for-restart status; systemd `Restart=always` (P2-08
    /// template) starts the worker into the new release.
    ExitForRestart,
}

impl RestartMode {
    /// Stable configuration value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExitForRestart => "exit",
        }
    }
}

/// Validated worker update/git configuration loaded from explicit lookup (no hidden host env).
#[derive(Debug, Clone)]
pub struct WorkerUpdateConfig {
    /// Confined update root (staging/releases/current pointer).
    pub update_root: PathBuf,
    /// Trusted update signing keys; empty means signature verification fails closed.
    pub trusted_keys: TrustedUpdateKeys,
    /// Restart handoff mode.
    pub restart_mode: RestartMode,
    /// Maximum bytes fetched per artifact.
    pub max_artifact_bytes: u64,
    /// Whether local/file git remotes are allowed (tests/local; default false).
    pub allow_local_remote: bool,
    /// Optional owner-managed git credential helper path (never a secret value in argv/logs).
    pub credential_helper: Option<PathBuf>,
}

// Pin each component before traversing it. O_PATH opens even a device or FIFO
// without invoking its driver; reopen only the checked regular inode for data.
#[cfg(target_os = "linux")]
fn open_key_file(path: &Path) -> std::io::Result<std::fs::File> {
    use std::fs::File;
    use std::io::ErrorKind;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::Component;

    let mut pinned = File::open("/")?;
    let mut parts = path
        .strip_prefix("/")
        .map_err(|_| ErrorKind::InvalidInput)?
        .components()
        .peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(ErrorKind::InvalidInput.into());
        };
        let parent = PathBuf::from(format!("/proc/self/fd/{}", pinned.as_raw_fd()));
        let directory = if parts.peek().is_some() {
            libc::O_DIRECTORY
        } else {
            0
        };
        pinned = File::options()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW | directory)
            .open(parent.join(name))?;
    }
    let metadata = pinned.metadata()?;
    if !metadata.is_file() || metadata.nlink() != 1 {
        return Err(ErrorKind::InvalidData.into());
    }
    File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(format!("/proc/self/fd/{}", pinned.as_raw_fd()))
}

#[cfg(not(target_os = "linux"))]
fn open_key_file(path: &Path) -> std::io::Result<std::fs::File> {
    crate::cleanup::cargo::regular(path)?;
    let mut options = std::fs::File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    options.read(true).open(path)
}

fn read_key_file(path: &Path) -> std::io::Result<String> {
    use std::io::{ErrorKind, Read};
    const LIMIT: u64 = 64 * 1024;
    let file = open_key_file(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > LIMIT {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text)?;
    if text.len() as u64 != metadata.len() {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(text)
}

impl WorkerUpdateConfig {
    /// Loads update configuration using an explicit environment lookup and worker data dir.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateConfigError`] when a configured value is malformed.
    pub fn from_lookup<F>(
        data_dir: &Path,
        _tmp_root: &Path,
        lookup: F,
    ) -> Result<Self, UpdateConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let update_root = match lookup(UPDATE_ROOT_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            Some(raw) => {
                if raw.contains('\0') || raw.chars().any(char::is_control) {
                    return Err(UpdateConfigError::InvalidTrustedKeys);
                }
                let path = PathBuf::from(raw);
                if !path.is_absolute() {
                    return Err(UpdateConfigError::InvalidTrustedKeys);
                }
                path
            }
            None => data_dir.join("updates"),
        };
        let trusted_keys = if let Some(raw) = lookup(UPDATE_TRUSTED_KEYS_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            parse_trusted_keys(&raw)?
        } else if let Some(path) = lookup(UPDATE_TRUSTED_KEYS_FILE_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            let path = PathBuf::from(&path);
            if !path.is_absolute() || path.to_string_lossy().chars().any(char::is_control) {
                return Err(UpdateConfigError::InvalidTrustedKeyFile);
            }
            let content =
                read_key_file(&path).map_err(|_| UpdateConfigError::InvalidTrustedKeyFile)?;
            parse_trusted_keys(&content)?
        } else {
            TrustedUpdateKeys::default()
        };
        let restart_mode = match lookup(UPDATE_RESTART_MODE_ENV)
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty())
            .as_deref()
        {
            None | Some("exit" | "exit_for_restart") => RestartMode::ExitForRestart,
            Some(_) => return Err(UpdateConfigError::InvalidRestartMode),
        };
        let max_artifact_bytes = match lookup(UPDATE_MAX_ARTIFACT_BYTES_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            Some(raw) => {
                let parsed = raw
                    .parse::<u64>()
                    .map_err(|_| UpdateConfigError::InvalidMaxArtifactBytes)?;
                if parsed == 0 || parsed > MAX_ALLOWED_ARTIFACT_BYTES {
                    return Err(UpdateConfigError::InvalidMaxArtifactBytes);
                }
                parsed
            }
            None => DEFAULT_MAX_ARTIFACT_BYTES.min(MAX_ALLOWED_ARTIFACT_BYTES),
        };
        let allow_local_remote = match lookup(GIT_ALLOW_LOCAL_REMOTE_ENV)
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty())
            .as_deref()
        {
            None | Some("0" | "false") => false,
            Some("1" | "true") => true,
            Some(_) => return Err(UpdateConfigError::InvalidLocalRemoteFlag),
        };
        let credential_helper = match lookup(GIT_CREDENTIAL_HELPER_ENV)
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
        {
            Some(raw) => {
                if raw.contains('\0')
                    || raw.chars().any(char::is_control)
                    || raw.chars().any(char::is_whitespace)
                {
                    return Err(UpdateConfigError::InvalidCredentialHelper);
                }
                let path = PathBuf::from(raw);
                if !path.is_absolute() {
                    return Err(UpdateConfigError::InvalidCredentialHelper);
                }
                Some(path)
            }
            None => None,
        };
        Ok(Self {
            update_root,
            trusted_keys,
            restart_mode,
            max_artifact_bytes,
            allow_local_remote,
            credential_helper,
        })
    }
}

/// Parses `key_id=public_key` entries separated by commas/newlines.
///
/// # Errors
///
/// Returns [`UpdateConfigError::InvalidTrustedKeys`] for malformed/duplicate entries.
pub fn parse_trusted_keys(raw: &str) -> Result<TrustedUpdateKeys, UpdateConfigError> {
    let mut keys = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in raw.split([',', '\n']) {
        let entry = entry.trim();
        if entry.is_empty() || entry.starts_with('#') {
            continue;
        }
        let Some((key_id, public_key)) = entry.split_once('=') else {
            return Err(UpdateConfigError::InvalidTrustedKeys);
        };
        let key_id = key_id.trim();
        let public_key = public_key.trim();
        if key_id.is_empty()
            || key_id.len() > 128
            || !key_id.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
            })
            || public_key.is_empty()
            || public_key.len() > 4096
            || public_key
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
        {
            return Err(UpdateConfigError::InvalidTrustedKeys);
        }
        if !seen.insert(key_id.to_owned()) {
            return Err(UpdateConfigError::InvalidTrustedKeys);
        }
        keys.push(TrustedUpdateKey {
            key_id: key_id.to_owned(),
            public_key: public_key.to_owned(),
        });
    }
    if keys.is_empty() {
        return Ok(TrustedUpdateKeys::default());
    }
    let set = TrustedUpdateKeys::new(keys);
    if set.validation_issues().is_empty() {
        Ok(set)
    } else {
        Err(UpdateConfigError::InvalidTrustedKeys)
    }
}

/// Reject every signature when no specific release was approved.
#[derive(Debug, Clone, Copy, Default)]
pub struct FailClosedUpdateVerifier;

impl UpdateSignatureVerifier for FailClosedUpdateVerifier {
    fn verify(
        &self,
        _key: &TrustedUpdateKey,
        _message: &[u8],
        _signature: &str,
    ) -> Result<(), UpdateVerificationFailure> {
        Err(UpdateVerificationFailure::VerifierUnavailable)
    }
}

/// Deterministic fixture-only verifier using `atrium_contracts::updates::verify_fixture_signature`.
///
/// This is **not cryptography** and must only be used in tests/fixtures with fixture keys.
#[derive(Debug, Clone, Copy, Default)]
pub struct FixtureUpdateVerifier;

impl UpdateSignatureVerifier for FixtureUpdateVerifier {
    fn verify(
        &self,
        key: &TrustedUpdateKey,
        message: &[u8],
        signature: &str,
    ) -> Result<(), UpdateVerificationFailure> {
        verify_fixture_signature(key, message, signature)
    }
}

/// Update verification context combining configured trusted keys and an injected verifier.
#[derive(Clone)]
pub struct UpdateVerifierConfig {
    trusted_keys: TrustedUpdateKeys,
    verifier: Arc<dyn UpdateSignatureVerifier>,
    pub(super) approval: Option<Arc<Approval>>,
    pub(super) managed_job: Option<String>,
}

impl std::fmt::Debug for UpdateVerifierConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UpdateVerifierConfig")
            .field("trusted_key_count", &self.trusted_keys.keys.len())
            .field("verifier", &"<injected>")
            .finish_non_exhaustive()
    }
}

impl UpdateVerifierConfig {
    /// Scope a pinned release to one owner-selected Linux launcher job.
    ///
    /// # Errors
    /// Rejects unapproved verifiers, unsupported platforms and invalid job IDs.
    pub fn for_managed_job(mut self, job: String) -> Result<Self, UpdateConfigError> {
        if self.approval.is_none()
            || !cfg!(target_os = "linux")
            || !atrium_contracts::ids::is_canonical_uuid_v7(&job)
        {
            return Err(UpdateConfigError::InvalidLauncher);
        }
        self.managed_job = Some(job);
        Ok(self)
    }

    /// Keys alone never authorize a release.
    #[must_use]
    pub fn production(trusted_keys: TrustedUpdateKeys) -> Self {
        Self {
            trusted_keys,
            verifier: Arc::new(FailClosedUpdateVerifier),
            approval: None,
            managed_job: None,
        }
    }

    /// Builds a configuration from `WorkerUpdateConfig` (production verifier fails closed).
    #[must_use]
    pub fn from_worker_config(config: &WorkerUpdateConfig) -> Self {
        Self::production(config.trusted_keys.clone())
    }

    /// Configure an explicitly approved release using the same settings as the production bridge.
    ///
    /// # Errors
    /// Rejects incomplete approval, malformed keys and unsafe release bases.
    pub fn approved(
        trusted_keys: TrustedUpdateKeys,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, UpdateConfigError> {
        if !trusted_keys.validation_issues().is_empty() {
            return Err(UpdateConfigError::InvalidTrustedKeys);
        }
        let approval = Arc::new(Approval::load(&trusted_keys, lookup)?);
        Ok(Self {
            trusted_keys,
            verifier: approval.clone(),
            approval: Some(approval),
            managed_job: None,
        })
    }

    /// Injects a verifier (tests/fixtures or the release Ed25519/RSA verifier).
    #[must_use]
    pub fn with_verifier(
        trusted_keys: TrustedUpdateKeys,
        verifier: Arc<dyn UpdateSignatureVerifier>,
    ) -> Self {
        Self {
            trusted_keys,
            verifier,
            approval: None,
            managed_job: None,
        }
    }

    /// Returns configured trusted keys.
    #[must_use]
    pub const fn trusted_keys(&self) -> &TrustedUpdateKeys {
        &self.trusted_keys
    }

    /// Verifies a signed manifest against expected version/commit/hash and the injected verifier.
    ///
    /// # Errors
    ///
    /// Returns a typed [`UpdateVerificationFailure`] on any mismatch, missing trusted key,
    /// missing verifier, invalid signature, expiry or hash mismatch.
    #[allow(clippy::too_many_arguments)]
    pub fn verify(
        &self,
        signed: &atrium_contracts::updates::SignedUpdateManifest,
        expected_version: &str,
        expected_commit: &str,
        payload_artifact_url: &str,
        payload_sha256: &atrium_contracts::ids::Sha256Hash,
        artifact_sha256: &atrium_contracts::ids::Sha256Hash,
        now: Timestamp,
    ) -> Result<atrium_contracts::updates::VerifiedUpdate, UpdateVerificationFailure> {
        let request = UpdateVerificationRequest {
            signed,
            expected_version,
            expected_commit,
            payload_artifact_url,
            payload_sha256,
            artifact_sha256,
            now,
        };
        let verified = verify_signed_update(&request, &self.trusted_keys, self.verifier.as_ref())?;
        if self
            .approval
            .as_ref()
            .is_some_and(|policy| !policy.allows(&verified.manifest))
        {
            return Err(UpdateVerificationFailure::ManifestInvalid);
        }
        Ok(verified)
    }
}

/// Worker build profile reported for stale evaluation (never fabricates missing values).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerBuildProfile {
    /// Compile-time worker version.
    pub version: String,
    /// Compile-time build commit (`unknown` when not supplied at build time).
    pub build_commit: String,
    /// Installed renderer adapter registrations.
    pub renderers: Vec<RendererRegistration>,
}

impl WorkerBuildProfile {
    /// Creates a profile from compile-time worker metadata and detected renderer registrations.
    #[must_use]
    pub fn current(renderers: Vec<RendererRegistration>) -> Self {
        Self {
            version: worker_version().to_owned(),
            build_commit: build_commit(),
            renderers,
        }
    }

    /// Converts to the shared stale-evaluation report.
    #[must_use]
    pub fn report(&self) -> WorkerBuildReport {
        WorkerBuildReport {
            version: self.version.clone(),
            build_commit: self.build_commit.clone(),
            renderers: self.renderers.clone(),
        }
    }

    /// Evaluates staleness against the configured platform expectation.
    #[must_use]
    pub fn evaluate(&self, expected: &PlatformExpectation) -> StaleBuildEvaluation {
        evaluate_stale_build(&self.report(), expected)
    }

    /// Both Design commands need a current binary. Only manual rendering
    /// loads the registered renderer adapters.
    #[must_use]
    pub fn design_render_gate_error(
        &self,
        expected: &PlatformExpectation,
        command: &CommandEnvelope,
    ) -> Option<CommandError> {
        let manual = match command.payload {
            CommandPayload::DesignRender(_) => true,
            CommandPayload::DesignGenerate(_) => false,
            _ => return None,
        };
        let evaluation = self.evaluate(expected);
        (evaluation.stale_build || (manual && !evaluation.design_render_allowed))
            .then(|| renderer_stale_command_error(&evaluation))
    }
}

/// Builds the typed infrastructure `renderer_stale_build` error for stale renderer/build gates.
#[must_use]
pub fn renderer_stale_command_error(evaluation: &StaleBuildEvaluation) -> CommandError {
    let mut error = CommandError::new(
        "renderer_stale_build",
        ProtocolFailureClass::Infrastructure,
        false,
        "The Design command requires a compatible worker build and applicable renderer adapters.",
    );
    error.details.insert(
        "stale_build".to_owned(),
        serde_json::Value::Bool(evaluation.stale_build),
    );
    error.details.insert(
        "stale_renderer".to_owned(),
        serde_json::Value::Bool(evaluation.stale_renderer),
    );
    error.details.insert(
        "reason_count".to_owned(),
        serde_json::Value::from(evaluation.reasons.len()),
    );
    error
}

/// Evaluates whether a worker manifest/bundle matches the expected platform build version/commit.
#[must_use]
pub fn manifest_matches_expectation(
    manifest: &UpdateManifest,
    expected: &PlatformExpectation,
) -> bool {
    manifest.validate().is_ok() && manifest.target_issue(expected).is_none()
}
