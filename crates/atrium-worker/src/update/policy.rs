//! Worker-side trusted update configuration, signature verifier wiring, build reporting and
//! stale-renderer/design.render gate (P3-09).
//!
//! Production verification fails closed unless a real signature verifier is wired by the release
//! pipeline; the deterministic fixture verifier is for tests/fixtures only and must never be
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
use atrium_contracts::worker::{CommandEnvelope, CommandError, CommandPayload};

use crate::config::{build_commit, worker_version};

/// Environment variable selecting the worker update/release root (defaults to `<data>/updates`).
pub const UPDATE_ROOT_ENV: &str = "ATRIUM_WORKER_UPDATE_ROOT";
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
            let content = std::fs::read_to_string(&path)
                .map_err(|_| UpdateConfigError::InvalidTrustedKeyFile)?;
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

/// Fail-closed verifier: rejects every signature (used until a real release verifier is wired).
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
}

impl std::fmt::Debug for UpdateVerifierConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UpdateVerifierConfig")
            .field("trusted_key_count", &self.trusted_keys.keys.len())
            .field("verifier", &"<injected>")
            .finish()
    }
}

impl UpdateVerifierConfig {
    /// Production configuration: trusted keys may be configured, but verification fails closed
    /// until the release pipeline injects a real signature verifier.
    #[must_use]
    pub fn production(trusted_keys: TrustedUpdateKeys) -> Self {
        Self {
            trusted_keys,
            verifier: Arc::new(FailClosedUpdateVerifier),
        }
    }

    /// Builds a configuration from `WorkerUpdateConfig` (production verifier fails closed).
    #[must_use]
    pub fn from_worker_config(config: &WorkerUpdateConfig) -> Self {
        Self::production(config.trusted_keys.clone())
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
        verify_signed_update(&request, &self.trusted_keys, self.verifier.as_ref())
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

    /// Returns a typed infrastructure command error when a `design.render` command must be blocked.
    #[must_use]
    pub fn design_render_gate_error(
        &self,
        expected: &PlatformExpectation,
        command: &CommandEnvelope,
    ) -> Option<CommandError> {
        if !matches!(
            command.payload,
            CommandPayload::DesignRender(_) | CommandPayload::DesignGenerate(_)
        ) {
            return None;
        }
        let evaluation = self.evaluate(expected);
        if evaluation.design_render_allowed {
            return None;
        }
        Some(renderer_stale_command_error(&evaluation))
    }
}

/// Builds the typed infrastructure `renderer_stale_build` error for stale renderer/build gates.
#[must_use]
pub fn renderer_stale_command_error(evaluation: &StaleBuildEvaluation) -> CommandError {
    let mut error = CommandError::new(
        "renderer_stale_build",
        ProtocolFailureClass::Infrastructure,
        false,
        "Worker build or renderer adapters are stale; design.render is blocked until updated.",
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
    let report = WorkerBuildReport {
        version: manifest.target_version.clone(),
        build_commit: manifest.expected_commit.clone(),
        renderers: manifest
            .renderers
            .iter()
            .map(|renderer| RendererRegistration {
                name: renderer.name,
                adapter_version: renderer.adapter_version.clone(),
                protocol_versions: renderer.protocol_versions.clone(),
            })
            .collect(),
    };
    !evaluate_stale_build(&report, expected).degraded
}
