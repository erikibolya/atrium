//! Worker configuration loading, token-file security checks and stable local worker key state.
//!
//! Capacity is hardware-derived at startup via [`crate::capacity`] (optional
//! `ATRIUM_WORKER_CAPACITY` may only lower it), with a separate
//! `ATRIUM_WORKER_BUILD_CAPACITY` cap for heavy build/verify/render stages.
//!
//! Environment keys align with `deploy/wsl/worker.env.example`. The scoped agent token is read
//! from `ATRIUM_WORKER_TOKEN_FILE`; on Unix the file must be a regular, non-symlink file with no
//! group/other permission bits (`0600`/`0400`). Secrets are held in [`SecretToken`] whose
//! `Debug`/`Display` output is always redacted and are never included in error messages.
//!
//! The stable local `worker_key` is persisted under `ATRIUM_WORKER_DATA_DIR`; loading or creating
//! it is the only state written by configuration/runtime startup (under the configured data dir),
//! never to host configuration files.

use std::fmt;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use url::Url;

use crate::exec::validate_secret_env;
use crate::opencode::SecretValue;

/// Environment variable holding the server base URL.
pub const SERVER_URL_ENV: &str = "ATRIUM_SERVER_URL";
/// Environment variable holding the worker display name.
pub const WORKER_NAME_ENV: &str = "ATRIUM_WORKER_NAME";
/// Environment variable holding the agent token file path.
pub const TOKEN_FILE_ENV: &str = "ATRIUM_WORKER_TOKEN_FILE";
/// Environment variable holding the worker data directory.
pub const DATA_DIR_ENV: &str = "ATRIUM_WORKER_DATA_DIR";
/// Environment variable holding the base repository root.
pub const REPO_ROOT_ENV: &str = "ATRIUM_WORKER_REPO_ROOT";
/// Environment variable holding the worktree root.
pub const WORKTREE_ROOT_ENV: &str = "ATRIUM_WORKER_WORKTREE_ROOT";
/// Environment variable holding the temporary/run root.
pub const TMP_ROOT_ENV: &str = "ATRIUM_WORKER_TMP_ROOT";
/// Environment variable holding the allowlisted toolchain PATH.
pub const TOOLCHAIN_PATH_ENV: &str = "ATRIUM_WORKER_TOOLCHAIN_PATH";
/// Environment variable holding the `OpenCode` binary path.
pub const OPENCODE_BIN_ENV: &str = "ATRIUM_WORKER_OPENCODE_BIN";
/// Environment variable holding the owner-managed `OpenCode` config/auth directory.
pub const OPENCODE_CONFIG_DIR_ENV: &str = "ATRIUM_WORKER_OPENCODE_CONFIG_DIR";
/// Environment variable holding accepted `OpenCode` version prefixes (comma-separated).
pub const OPENCODE_ACCEPTED_VERSIONS_ENV: &str = "ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS";
/// Environment variable holding the worker default `OpenCode` model reference (`provider/id#variant`).
pub const OPENCODE_MODEL_ENV: &str = "ATRIUM_WORKER_OPENCODE_MODEL";
/// Alias for the worker default `OpenCode` model reference.
pub const DEFAULT_MODEL_ENV: &str = "ATRIUM_WORKER_DEFAULT_MODEL";
/// Secondary alias for the worker default `OpenCode` model reference.
pub const WORKER_MODEL_ENV: &str = "ATRIUM_WORKER_MODEL";
/// Environment variable listing the model references this worker offers (comma or whitespace separated).
///
/// When unset the worker does not report a model catalog and server-side availability checks are
/// skipped for backward compatibility; when set only listed models (`provider/id` or
/// `provider/id#variant`) are advertised and tasks requiring other models pause instead of
/// silently switching models.
pub const OPENCODE_MODELS_ENV: &str = "ATRIUM_WORKER_OPENCODE_MODELS";
/// Environment variable naming worker env variables passed as `OpenCode` process secrets.
pub const OPENCODE_SECRET_ENV_ENV: &str = "ATRIUM_WORKER_OPENCODE_SECRET_ENV";
/// Enable a persistent, worker-local `ChatGPT` subscription login.
pub const OPENAI_OAUTH_ENV: &str = "ATRIUM_WORKER_OPENAI_OAUTH";
/// Environment variable selecting the runtime (`opencode` or CI-only `fake`).
pub const RUNTIME_ENV: &str = "ATRIUM_WORKER_RUNTIME";
/// Environment variable optionally lowering the hardware-derived worker capacity.
pub const CAPACITY_ENV: &str = "ATRIUM_WORKER_CAPACITY";
/// Environment variable holding the separate concurrent build/verify/render capacity.
pub const BUILD_CAPACITY_ENV: &str = "ATRIUM_WORKER_BUILD_CAPACITY";
/// Environment variable toggling startup/idle cleanup of stale build directories (`1`/`0`).
pub const BUILD_CLEANUP_ENV: &str = "ATRIUM_WORKER_BUILD_CLEANUP";
/// Environment variable holding comma-separated explicit capability/team labels.
pub const CAPABILITY_TAGS_ENV: &str = "ATRIUM_WORKER_CAPABILITY_TAGS";
/// Environment variable holding the claim poll interval in milliseconds.
pub const POLL_INTERVAL_ENV: &str = "ATRIUM_WORKER_POLL_INTERVAL_MS";
/// Environment variable holding the heartbeat interval in milliseconds.
pub const HEARTBEAT_INTERVAL_ENV: &str = "ATRIUM_WORKER_HEARTBEAT_INTERVAL_MS";
/// Environment variable holding the initial lease TTL in milliseconds.
pub const LEASE_TTL_ENV: &str = "ATRIUM_WORKER_LEASE_TTL_MS";
/// Environment variable holding the `tracing` log filter.
pub const LOG_FILTER_ENV: &str = "RUST_LOG";

/// Default server URL for local development.
pub const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8080";
/// Default worker display name.
pub const DEFAULT_WORKER_NAME: &str = "atrium-worker";
/// Default capacity used only when no hardware profile can be measured.
pub const DEFAULT_CAPACITY: u32 = crate::capacity::DEFAULT_WITHOUT_PROFILE_SESSIONS;
/// Default claim poll interval (2 seconds).
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 2_000;
/// Default heartbeat interval (10 seconds).
pub const DEFAULT_HEARTBEAT_INTERVAL_MS: u64 = 10_000;
/// Default lease TTL hint (120 seconds).
pub const DEFAULT_LEASE_TTL_MS: u64 = 120_000;
/// Maximum accepted operator capacity override before clamping to the hardware recommendation.
pub const MAX_CAPACITY: u32 = crate::capacity::MAX_OVERRIDE_SESSIONS;
/// Default log filter.
pub const DEFAULT_LOG_FILTER: &str = "atrium_worker=info";
/// Default accepted `OpenCode` version prefixes (current v2.x and the legacy 0.15 adapter surface).
pub const DEFAULT_OPENCODE_ACCEPTED_VERSIONS: &[&str] = &["2", "0.15"];
/// File name of the stable local worker key under the data dir.
pub const WORKER_KEY_FILE_NAME: &str = "worker_key";

/// Agent token wrapper whose `Debug`/`Display` output never reveals the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretToken(String);

impl SecretToken {
    /// Wraps a raw token value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the raw token for an explicit Authorization header.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    /// True when no token was loaded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("\"[REDACTED]\"")
    }
}

impl fmt::Display for SecretToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// Worker runtime selection configured by `ATRIUM_WORKER_RUNTIME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerRuntimeKind {
    /// Real owner-provided `OpenCode` runtime.
    Opencode,
    /// Deterministic fake runtime for CI/tests only.
    Fake,
}

impl WorkerRuntimeKind {
    /// Returns the stable configuration name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opencode => "opencode",
            Self::Fake => "fake",
        }
    }
}

/// Validated worker configuration.
#[derive(Clone)]
pub struct WorkerConfig {
    server_url: String,
    worker_name: String,
    token_file: PathBuf,
    token: SecretToken,
    data_dir: PathBuf,
    repo_root: PathBuf,
    worktree_root: PathBuf,
    tmp_root: PathBuf,
    toolchain_path: Vec<PathBuf>,
    pub(crate) modulator: Option<&'static str>,
    pub(crate) openai_oauth: bool,
    opencode_bin: PathBuf,
    opencode_config_dir: Option<PathBuf>,
    opencode_accepted_versions: Vec<String>,
    opencode_default_model: Option<String>,
    opencode_models: Option<Vec<String>>,
    opencode_secret_env: Vec<(String, SecretValue)>,
    runtime: WorkerRuntimeKind,
    hardware_profile: crate::capacity::HardwareProfile,
    recommended_capacity: u32,
    capacity: u32,
    build_capacity: u32,
    build_cleanup_enabled: bool,
    pub(crate) disk: crate::disk::Policy,
    capability_tags: Vec<String>,
    poll_interval: Duration,
    heartbeat_interval: Duration,
    lease_ttl: Duration,
    log_filter: String,
}

impl fmt::Debug for WorkerConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WorkerConfig")
            .field("server_url", &self.server_url)
            .field("worker_name", &self.worker_name)
            .field("token_file", &self.token_file)
            .field("token", &"[REDACTED]")
            .field("data_dir", &self.data_dir)
            .field("repo_root", &self.repo_root)
            .field("worktree_root", &self.worktree_root)
            .field("tmp_root", &self.tmp_root)
            .field("toolchain_path", &self.toolchain_path)
            .field("modulator", &self.modulator)
            .field("openai_oauth", &self.openai_oauth)
            .field("opencode_bin", &self.opencode_bin)
            .field("opencode_config_dir", &self.opencode_config_dir)
            .field(
                "opencode_accepted_versions",
                &self.opencode_accepted_versions,
            )
            .field("opencode_default_model", &self.opencode_default_model)
            .field("opencode_models", &self.opencode_models)
            .field(
                "opencode_secret_env_keys",
                &self
                    .opencode_secret_env
                    .iter()
                    .map(|(key, _)| key.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("runtime", &self.runtime)
            .field("hardware_profile", &self.hardware_profile)
            .field("recommended_capacity", &self.recommended_capacity)
            .field("capacity", &self.capacity)
            .field("build_capacity", &self.build_capacity)
            .field("build_cleanup_enabled", &self.build_cleanup_enabled)
            .field("disk", &self.disk)
            .field("capability_tags", &self.capability_tags)
            .field("poll_interval", &self.poll_interval)
            .field("heartbeat_interval", &self.heartbeat_interval)
            .field("lease_ttl", &self.lease_ttl)
            .field("log_filter", &self.log_filter)
            .finish()
    }
}

/// Configuration loading/validation errors with fixed, secret-free messages.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    /// A required environment variable is missing.
    #[error("{0} is required")]
    Missing(&'static str),
    /// The server URL is not a valid `http://`/`https://` URL without credentials/query/fragment.
    #[error("ATRIUM_SERVER_URL must be a valid http:// or https:// URL without credentials")]
    InvalidServerUrl,
    /// Only `http://` (loopback/local) and `https://` server URLs are supported.
    #[error("ATRIUM_SERVER_URL must use http:// or https://")]
    UnsupportedServerScheme,
    /// A path setting is relative or malformed.
    #[error("{0} must be an absolute path")]
    InvalidPath(&'static str),
    /// Token file does not exist or is not readable.
    #[error("worker token file is missing or unreadable")]
    TokenFileUnreadable,
    /// Token file is not a regular file.
    #[error("worker token file must be a regular file")]
    TokenFileNotRegular,
    /// Token file is a symlink.
    #[error("worker token file must not be a symlink")]
    TokenFileSymlink,
    /// Token file is group/world accessible on Unix.
    #[error("worker token file is group/world readable; require mode 0600 or 0400")]
    InsecureTokenPermissions,
    /// Token file is empty.
    #[error("worker token file is empty")]
    TokenFileEmpty,
    /// Token value is malformed/multiline/not an agent token.
    #[error("worker token file does not contain a single atr_agt_ agent token")]
    InvalidTokenFormat,
    /// Runtime setting is not recognized.
    #[error("ATRIUM_WORKER_RUNTIME must be opencode or fake")]
    InvalidRuntime,
    /// Accepted `OpenCode` versions setting is malformed.
    #[error("ATRIUM_WORKER_OPENCODE_ACCEPTED_VERSIONS is malformed")]
    InvalidOpencodeAcceptedVersions,
    /// Worker default `OpenCode` model reference is malformed or credential-bearing.
    #[error("ATRIUM_WORKER_OPENCODE_MODEL must be provider/id with optional #variant")]
    InvalidOpencodeModel,
    /// Advertised `OpenCode` model list setting is malformed.
    #[error("ATRIUM_WORKER_OPENCODE_MODELS is malformed")]
    InvalidOpencodeModels,
    /// `OpenCode` secret env allowlist contains an invalid/disallowed name or value.
    #[error("ATRIUM_WORKER_OPENCODE_SECRET_ENV is malformed or names a disallowed variable")]
    InvalidOpencodeSecretEnv,
    /// An integer setting is out of range.
    #[error("{0} has an invalid value")]
    InvalidNumber(&'static str),
    /// A boolean setting is not a recognized true/false value.
    #[error("{0} must be 1/0, true/false, yes/no or on/off")]
    InvalidBoolean(&'static str),
    /// Capability tags setting is malformed.
    #[error("ATRIUM_WORKER_CAPABILITY_TAGS contains an invalid tag")]
    InvalidCapabilityTags,
    /// Local worker key state could not be loaded or created.
    #[error("worker_key state under ATRIUM_WORKER_DATA_DIR is unavailable or malformed")]
    WorkerKeyState,
    /// Secure random generation for a new worker key failed.
    #[error("failed to generate worker key")]
    WorkerKeyGeneration,
}

/// Returns true when Unix permission bits contain no group/other access.
#[must_use]
pub const fn token_mode_is_secure(mode: u32) -> bool {
    mode.trailing_zeros() >= 6
}

/// Returns the compile-time worker package version.
#[must_use]
pub fn worker_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Returns the compile-time worker build commit (`ATRIUM_BUILD_COMMIT`) or `unknown`.
///
/// No fake hash is ever invented; a build without commit metadata reports `unknown` and the
/// server treats unknown builds as stale whenever an expected commit is configured.
#[must_use]
pub fn build_commit() -> String {
    option_env!("ATRIUM_BUILD_COMMIT")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(|| "unknown".to_owned(), str::to_owned)
}

fn lookup_trimmed<F>(lookup: &F, name: &str) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    lookup(name)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn parse_absolute_path(value: &str, name: &'static str) -> Result<PathBuf, ConfigError> {
    if value.contains('\0') || value.chars().any(char::is_control) {
        return Err(ConfigError::InvalidPath(name));
    }
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err(ConfigError::InvalidPath(name));
    }
    Ok(path)
}

fn parse_millis(
    lookup: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    default_ms: u64,
    max_ms: u64,
) -> Result<Duration, ConfigError> {
    let Some(raw) = lookup_trimmed(lookup, name) else {
        return Ok(Duration::from_millis(default_ms));
    };
    let value = raw
        .parse::<u64>()
        .map_err(|_| ConfigError::InvalidNumber(name))?;
    if value == 0 || value > max_ms {
        return Err(ConfigError::InvalidNumber(name));
    }
    Ok(Duration::from_millis(value))
}

fn parse_server_url(raw: &str) -> Result<String, ConfigError> {
    let parsed = Url::parse(raw).map_err(|_| ConfigError::InvalidServerUrl)?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ConfigError::UnsupportedServerScheme);
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(ConfigError::InvalidServerUrl);
    }
    Ok(raw.trim_end_matches('/').to_owned())
}

fn parse_toolchain_path(raw: &str) -> Result<Vec<PathBuf>, ConfigError> {
    let mut paths = Vec::new();
    for path in std::env::split_paths(raw) {
        if path.as_os_str().is_empty() {
            continue;
        }
        let text = path.to_string_lossy();
        if text.contains('\0') || text.chars().any(char::is_control) {
            return Err(ConfigError::InvalidPath(TOOLCHAIN_PATH_ENV));
        }
        paths.push(path);
    }
    if paths.is_empty() {
        return Err(ConfigError::InvalidPath(TOOLCHAIN_PATH_ENV));
    }
    Ok(paths)
}

fn parse_opencode_accepted_versions(raw: Option<String>) -> Result<Vec<String>, ConfigError> {
    let Some(raw) = raw else {
        return Ok(DEFAULT_OPENCODE_ACCEPTED_VERSIONS
            .iter()
            .map(|version| (*version).to_owned())
            .collect());
    };
    let mut versions = Vec::new();
    for item in raw.split(',') {
        let version = item.trim();
        if version.is_empty() {
            continue;
        }
        if version.len() > 32
            || !version
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
        {
            return Err(ConfigError::InvalidOpencodeAcceptedVersions);
        }
        if !versions.iter().any(|existing| existing == version) {
            versions.push(version.to_owned());
        }
    }
    if versions.is_empty() {
        return Err(ConfigError::InvalidOpencodeAcceptedVersions);
    }
    Ok(versions)
}

fn parse_opencode_models(raw: Option<String>) -> Result<Option<Vec<String>>, ConfigError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let mut models: Vec<String> = Vec::new();
    for item in raw
        .split(|character: char| character == ',' || character.is_whitespace())
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let canonical = crate::opencode::validate_and_normalize_model_ref(item)
            .map_err(|_| ConfigError::InvalidOpencodeModels)?;
        if canonical.chars().count() > 256
            || atrium_contracts::model_defaults::parse_model_reference(&canonical).is_err()
        {
            return Err(ConfigError::InvalidOpencodeModels);
        }
        if !models.iter().any(|existing| existing == &canonical) {
            models.push(canonical);
        }
    }
    if models.is_empty() || models.len() > 256 {
        return Err(ConfigError::InvalidOpencodeModels);
    }
    Ok(Some(models))
}

fn parse_opencode_secret_env<F>(
    lookup: &F,
    raw: Option<String>,
) -> Result<Vec<(String, SecretValue)>, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let mut secrets = Vec::new();
    let mut seen = Vec::new();
    for name in raw
        .split(|character: char| character == ',' || character.is_whitespace())
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        if seen.iter().any(|existing| existing == name) {
            continue;
        }
        validate_secret_env(name, "placeholder")
            .map_err(|_| ConfigError::InvalidOpencodeSecretEnv)?;
        seen.push(name.to_owned());
        if let Some(value) = lookup(name)
            && !value.is_empty()
        {
            validate_secret_env(name, &value).map_err(|_| ConfigError::InvalidOpencodeSecretEnv)?;
            secrets.push((name.to_owned(), SecretValue::new(value)));
        }
    }
    if seen.is_empty() {
        return Err(ConfigError::InvalidOpencodeSecretEnv);
    }
    Ok(secrets)
}

/// Loads and validates the token file, rejecting group/world-readable files on Unix.
///
/// # Errors
///
/// Returns a fixed, secret-free [`ConfigError`] when the file is missing, not a regular file, a
/// symlink, insecure on Unix, empty or not a single `atr_agt_...` token.
pub fn read_token_file(path: &Path) -> Result<SecretToken, ConfigError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| ConfigError::TokenFileUnreadable)?;
    if metadata.file_type().is_symlink() {
        return Err(ConfigError::TokenFileSymlink);
    }
    if !metadata.is_file() {
        return Err(ConfigError::TokenFileNotRegular);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = metadata.permissions().mode() & 0o777;
        if !token_mode_is_secure(mode) {
            return Err(ConfigError::InsecureTokenPermissions);
        }
    }
    let content = fs::read_to_string(path).map_err(|_| ConfigError::TokenFileUnreadable)?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(ConfigError::TokenFileEmpty);
    }
    if trimmed.chars().any(char::is_whitespace)
        || trimmed.contains('\0')
        || !trimmed.starts_with("atr_agt_")
        || trimmed.len() > 512
    {
        return Err(ConfigError::InvalidTokenFormat);
    }
    Ok(SecretToken::new(trimmed))
}

/// Validates a token file mode with an injectable Unix mode value (cross-platform test seam).
///
/// Returns [`ConfigError::InsecureTokenPermissions`] when `unix_mode` has group/other bits.
///
/// # Errors
///
/// Returns [`ConfigError::InsecureTokenPermissions`] for insecure mode bits.
pub fn validate_token_mode(unix_mode: u32) -> Result<(), ConfigError> {
    if token_mode_is_secure(unix_mode) {
        Ok(())
    } else {
        Err(ConfigError::InsecureTokenPermissions)
    }
}

impl WorkerConfig {
    /// Loads and validates configuration from the process environment.
    ///
    /// # Errors
    ///
    /// Returns a fixed, secret-free [`ConfigError`] when required settings are missing/invalid or
    /// the token file fails permission/format checks.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup_with_hardware_profile(
            |name| std::env::var(name).ok(),
            crate::capacity::HardwareProfile::detect(),
        )
    }

    /// Loads and validates configuration from a caller-provided lookup function and token file.
    ///
    /// Capacity is derived from the detected hardware profile; provide an explicit profile with
    /// [`Self::from_lookup_with_hardware_profile`] for deterministic tests/embedding.
    ///
    /// # Errors
    ///
    /// Returns a fixed, secret-free [`ConfigError`] when settings are missing/invalid or the token
    /// file fails permission/format checks.
    #[allow(clippy::too_many_lines)]
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        Self::from_lookup_with_hardware_profile(lookup, crate::capacity::HardwareProfile::detect())
    }

    /// Loads and validates configuration with an explicit hardware profile.
    ///
    /// # Errors
    ///
    /// Returns a fixed, secret-free [`ConfigError`] when settings are missing/invalid or the token
    /// file fails permission/format checks.
    #[allow(clippy::too_many_lines)]
    pub fn from_lookup_with_hardware_profile<F>(
        lookup: F,
        hardware_profile: crate::capacity::HardwareProfile,
    ) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let server_raw = lookup_trimmed(&lookup, SERVER_URL_ENV)
            .unwrap_or_else(|| DEFAULT_SERVER_URL.to_owned());
        let server_url = parse_server_url(&server_raw)?;
        let worker_name = lookup_trimmed(&lookup, WORKER_NAME_ENV)
            .unwrap_or_else(|| DEFAULT_WORKER_NAME.to_owned());
        if worker_name.chars().count() > 120 || worker_name.chars().any(char::is_control) {
            return Err(ConfigError::InvalidPath(WORKER_NAME_ENV));
        }
        let token_file_raw =
            lookup_trimmed(&lookup, TOKEN_FILE_ENV).ok_or(ConfigError::Missing(TOKEN_FILE_ENV))?;
        let token_file = parse_absolute_path(&token_file_raw, TOKEN_FILE_ENV)?;
        let token = read_token_file(&token_file)?;
        let data_dir_raw =
            lookup_trimmed(&lookup, DATA_DIR_ENV).ok_or(ConfigError::Missing(DATA_DIR_ENV))?;
        let data_dir = parse_absolute_path(&data_dir_raw, DATA_DIR_ENV)?;
        let repo_root = lookup_trimmed(&lookup, REPO_ROOT_ENV).map_or_else(
            || Ok(data_dir.join("repos")),
            |value| parse_absolute_path(&value, REPO_ROOT_ENV),
        )?;
        let worktree_root = lookup_trimmed(&lookup, WORKTREE_ROOT_ENV).map_or_else(
            || Ok(data_dir.join("worktrees")),
            |value| parse_absolute_path(&value, WORKTREE_ROOT_ENV),
        )?;
        let tmp_root = lookup_trimmed(&lookup, TMP_ROOT_ENV).map_or_else(
            || Ok(data_dir.join("tmp")),
            |value| parse_absolute_path(&value, TMP_ROOT_ENV),
        )?;
        let toolchain_raw = lookup_trimmed(&lookup, TOOLCHAIN_PATH_ENV)
            .unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".to_owned());
        let toolchain_path = parse_toolchain_path(&toolchain_raw)?;
        let opencode_bin_raw =
            lookup_trimmed(&lookup, OPENCODE_BIN_ENV).unwrap_or_else(|| "opencode".to_owned());
        if opencode_bin_raw.contains('\0')
            || opencode_bin_raw.chars().any(char::is_control)
            || opencode_bin_raw.len() > 1024
        {
            return Err(ConfigError::InvalidPath(OPENCODE_BIN_ENV));
        }
        let opencode_bin = PathBuf::from(opencode_bin_raw);
        let opencode_config_dir = lookup_trimmed(&lookup, OPENCODE_CONFIG_DIR_ENV)
            .map(|value| parse_absolute_path(&value, OPENCODE_CONFIG_DIR_ENV))
            .transpose()?;
        let opencode_accepted_versions = parse_opencode_accepted_versions(lookup_trimmed(
            &lookup,
            OPENCODE_ACCEPTED_VERSIONS_ENV,
        ))?;
        let opencode_default_model = lookup_trimmed(&lookup, OPENCODE_MODEL_ENV)
            .or_else(|| lookup_trimmed(&lookup, DEFAULT_MODEL_ENV))
            .or_else(|| lookup_trimmed(&lookup, WORKER_MODEL_ENV));
        let opencode_default_model = opencode_default_model
            .map(|model| {
                crate::opencode::validate_and_normalize_model_ref(&model)
                    .map_err(|_| ConfigError::InvalidOpencodeModel)
            })
            .transpose()?;
        let opencode_models = parse_opencode_models(lookup_trimmed(&lookup, OPENCODE_MODELS_ENV))?;
        let opencode_secret_env =
            parse_opencode_secret_env(&lookup, lookup_trimmed(&lookup, OPENCODE_SECRET_ENV_ENV))?;
        let runtime = match lookup_trimmed(&lookup, RUNTIME_ENV).as_deref() {
            None | Some("opencode") => WorkerRuntimeKind::Opencode,
            Some("fake") => WorkerRuntimeKind::Fake,
            Some(_) => return Err(ConfigError::InvalidRuntime),
        };
        let openai_oauth = match lookup_trimmed(&lookup, OPENAI_OAUTH_ENV).as_deref() {
            None | Some("0" | "false") => false,
            Some("1" | "true") if runtime == WorkerRuntimeKind::Opencode => true,
            _ => return Err(ConfigError::InvalidBoolean(OPENAI_OAUTH_ENV)),
        };
        // Managed profiles import one provider key at a time. Never allow a second
        // OpenAI billing source or let a forwarded variable override profile isolation.
        if openai_oauth
            && opencode_secret_env.iter().any(|(name, _)| {
                !name.ends_with("_API_KEY") || name.to_ascii_uppercase().starts_with("OPENAI_")
            })
        {
            return Err(ConfigError::InvalidOpencodeSecretEnv);
        }
        let capacity_override = match lookup_trimmed(&lookup, CAPACITY_ENV) {
            None => None,
            Some(value) => {
                let parsed = value
                    .parse::<u32>()
                    .map_err(|_| ConfigError::InvalidNumber(CAPACITY_ENV))?;
                if parsed == 0 || parsed > MAX_CAPACITY {
                    return Err(ConfigError::InvalidNumber(CAPACITY_ENV));
                }
                Some(parsed)
            }
        };
        let recommendation = crate::capacity::recommend(&hardware_profile, capacity_override);
        let recommended_capacity = recommendation.recommended_sessions;
        let capacity = recommendation.effective_sessions;
        let build_capacity = match lookup_trimmed(&lookup, BUILD_CAPACITY_ENV) {
            None => crate::capacity::DEFAULT_BUILD_CAPACITY,
            Some(value) => {
                let parsed = value
                    .parse::<u32>()
                    .map_err(|_| ConfigError::InvalidNumber(BUILD_CAPACITY_ENV))?;
                if !(crate::capacity::MIN_BUILD_CAPACITY..=crate::capacity::MAX_BUILD_CAPACITY)
                    .contains(&parsed)
                {
                    return Err(ConfigError::InvalidNumber(BUILD_CAPACITY_ENV));
                }
                parsed
            }
        };
        let build_cleanup_enabled = match lookup_trimmed(&lookup, BUILD_CLEANUP_ENV)
            .map(|value| value.to_ascii_lowercase())
            .as_deref()
        {
            None | Some("1" | "true" | "yes" | "on") => true,
            Some("0" | "false" | "no" | "off") => false,
            Some(_) => return Err(ConfigError::InvalidBoolean(BUILD_CLEANUP_ENV)),
        };
        let mut capability_tags = Vec::new();
        if let Some(raw) = lookup_trimmed(&lookup, CAPABILITY_TAGS_ENV) {
            for raw_tag in raw
                .split(|character: char| character == ',' || character.is_whitespace())
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
            {
                let Some(tag) = atrium_contracts::capabilities::normalize_capability_tag(raw_tag)
                else {
                    return Err(ConfigError::InvalidCapabilityTags);
                };
                if !capability_tags.iter().any(|existing| existing == &tag) {
                    capability_tags.push(tag);
                }
            }
        }
        let poll_interval = parse_millis(
            &lookup,
            POLL_INTERVAL_ENV,
            DEFAULT_POLL_INTERVAL_MS,
            3_600_000,
        )?;
        let heartbeat_interval = parse_millis(
            &lookup,
            HEARTBEAT_INTERVAL_ENV,
            DEFAULT_HEARTBEAT_INTERVAL_MS,
            3_600_000,
        )?;
        let lease_ttl = parse_millis(&lookup, LEASE_TTL_ENV, DEFAULT_LEASE_TTL_MS, 3_600_000)?;
        let log_filter = lookup_trimmed(&lookup, LOG_FILTER_ENV)
            .unwrap_or_else(|| DEFAULT_LOG_FILTER.to_owned());
        Ok(Self {
            server_url,
            worker_name,
            token_file,
            token,
            data_dir,
            repo_root,
            worktree_root,
            tmp_root,
            toolchain_path,
            openai_oauth,
            modulator: crate::opencode::modulator::parse(
                lookup("ATRIUM_WORKER_MODULATOR").as_deref(),
                lookup("ATRIUM_WORKER_MODULATOR_KILL").as_deref(),
            ),
            opencode_bin,
            opencode_config_dir,
            opencode_accepted_versions,
            opencode_default_model,
            opencode_models,
            opencode_secret_env,
            runtime,
            hardware_profile,
            recommended_capacity,
            capacity,
            build_capacity,
            build_cleanup_enabled,
            disk: crate::disk::Policy::parse(&lookup)?,
            capability_tags,
            poll_interval,
            heartbeat_interval,
            lease_ttl,
            log_filter,
        })
    }

    /// Server base URL (`http://` or `https://`, no trailing slash).
    #[must_use]
    pub fn server_url(&self) -> &str {
        &self.server_url
    }

    /// Worker display name.
    #[must_use]
    pub fn worker_name(&self) -> &str {
        &self.worker_name
    }

    /// Token file path (contents are never exposed through Debug).
    #[must_use]
    pub fn token_file(&self) -> &Path {
        &self.token_file
    }

    /// Scoped agent token secret.
    #[must_use]
    pub const fn token(&self) -> &SecretToken {
        &self.token
    }

    /// Worker data directory.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Base repository root.
    #[must_use]
    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Task worktree root.
    #[must_use]
    pub fn worktree_root(&self) -> &Path {
        &self.worktree_root
    }

    /// Temp/run root.
    #[must_use]
    pub fn tmp_root(&self) -> &Path {
        &self.tmp_root
    }

    /// Explicit capability/team labels advertised at register/heartbeat.
    #[must_use]
    pub fn capability_tags(&self) -> &[String] {
        &self.capability_tags
    }

    /// Allowlisted toolchain directories.
    #[must_use]
    pub fn toolchain_path(&self) -> &[PathBuf] {
        &self.toolchain_path
    }

    /// Toolchain PATH string joined with the platform separator.
    #[must_use]
    pub fn toolchain_path_string(&self) -> String {
        std::env::join_paths(&self.toolchain_path).map_or_else(
            |_| String::new(),
            |value| value.to_string_lossy().into_owned(),
        )
    }

    /// Configured `OpenCode` binary path/name.
    #[must_use]
    pub fn opencode_bin(&self) -> &Path {
        &self.opencode_bin
    }

    /// Optional owner-managed `OpenCode` config/auth directory.
    #[must_use]
    pub fn opencode_config_dir(&self) -> Option<&Path> {
        self.opencode_config_dir.as_deref()
    }

    /// Accepted `OpenCode` version prefixes/exact versions.
    #[must_use]
    pub fn opencode_accepted_versions(&self) -> &[String] {
        &self.opencode_accepted_versions
    }

    /// Optional worker default `OpenCode` model reference (`provider/id#variant`).
    #[must_use]
    pub fn opencode_default_model(&self) -> Option<&str> {
        self.opencode_default_model.as_deref()
    }

    /// Advertised model references this worker offers, or `None` when not configured.
    #[must_use]
    pub fn opencode_models(&self) -> Option<&[String]> {
        self.opencode_models.as_deref()
    }

    /// Explicitly allowlisted provider/runtime secret env variables for `OpenCode` processes.
    ///
    /// Values are held in redacted [`SecretValue`] wrappers; only names appear in `Debug`.
    #[must_use]
    pub fn opencode_secret_env(&self) -> &[(String, SecretValue)] {
        &self.opencode_secret_env
    }

    /// Selected runtime (`opencode` or fake).
    #[must_use]
    pub const fn runtime(&self) -> WorkerRuntimeKind {
        self.runtime
    }

    /// Hardware-derived worker capacity recommendation before an operator override.
    #[must_use]
    pub const fn recommended_capacity(&self) -> u32 {
        self.recommended_capacity
    }

    /// Effective concurrency capacity advertised to the server and enforced by the claim loop.
    #[must_use]
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Separate concurrency cap for heavy build/verify/render stages.
    #[must_use]
    pub const fn build_capacity(&self) -> u32 {
        self.build_capacity
    }

    /// Whether startup/idle cleanup of stale run `target/` and `tmp/executor/*` dirs is enabled.
    #[must_use]
    pub const fn build_cleanup_enabled(&self) -> bool {
        self.build_cleanup_enabled
    }

    /// Bounded cleanup configuration for this worker's configured roots.
    #[must_use]
    pub fn build_cleanup_config(&self) -> crate::cleanup::BuildCleanupConfig {
        crate::cleanup::BuildCleanupConfig::new(&self.worktree_root, &self.tmp_root)
            .with_enabled(self.build_cleanup_enabled)
    }

    /// Hardware profile measured/used for capacity derivation.
    #[must_use]
    pub const fn hardware_profile(&self) -> &crate::capacity::HardwareProfile {
        &self.hardware_profile
    }

    /// Configured claim poll interval.
    #[must_use]
    pub const fn poll_interval(&self) -> Duration {
        self.poll_interval
    }

    /// Configured heartbeat interval hint.
    #[must_use]
    pub const fn heartbeat_interval(&self) -> Duration {
        self.heartbeat_interval
    }

    /// Configured lease TTL hint.
    #[must_use]
    pub const fn lease_ttl(&self) -> Duration {
        self.lease_ttl
    }

    /// Configured tracing filter directive.
    #[must_use]
    pub fn log_filter(&self) -> &str {
        &self.log_filter
    }

    /// Detects the `OpenCode` version string or returns `unknown` (never fabricates a version).
    #[must_use]
    pub fn detected_opencode_version(&self) -> String {
        self.probe_opencode_version()
            .unwrap_or_else(|| "unknown".to_owned())
    }

    fn probe_opencode_version(&self) -> Option<String> {
        // Even `opencode --version` initializes its log directory. A container UID
        // without a passwd entry otherwise attempts to write under /.local.
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).ok()?;
        let home = self.tmp_root.join(format!(
            "opencode-probe-{:032x}",
            u128::from_ne_bytes(bytes)
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.recursive(false).create(&home).ok()?;
        let probe = || {
            let mut command = std::process::Command::new(&self.opencode_bin);
            command
                .env_clear()
                .env("PATH", self.toolchain_path_string())
                .current_dir(&home)
                .env("HOME", &home)
                .env("OPENCODE_DISABLE_AUTOUPDATE", "1");
            for (name, dir) in [
                ("XDG_CONFIG_HOME", "config"),
                ("XDG_DATA_HOME", "data"),
                ("XDG_CACHE_HOME", "cache"),
                ("XDG_STATE_HOME", "state"),
            ] {
                let path = home.join(dir);
                fs::create_dir(&path).ok()?;
                command.env(name, path);
            }
            #[cfg(windows)]
            if let Some(root) = std::env::var_os("SystemRoot")
                && Path::new(&root).is_absolute()
                && Path::new(&root).join("System32").is_dir()
            {
                command.env("SYSTEMROOT", root);
            }
            probe_version(&mut command)
        };
        let result = probe();
        let _ = fs::remove_dir_all(&home);
        result
    }

    /// Detects the git version when available in the allowlisted toolchain PATH.
    #[must_use]
    pub fn detected_git_version(&self) -> Option<String> {
        probe_version(
            std::process::Command::new("git")
                .env_clear()
                .env("PATH", self.toolchain_path_string()),
        )
    }

    /// Creates the configured writable roots (data/repo/worktree/tmp) if missing.
    ///
    /// Only writes inside the configured roots. On Unix newly-created data/tmp roots are `0700`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::WorkerKeyState`] when directory creation fails.
    pub fn ensure_directories(&self) -> Result<(), ConfigError> {
        for (path, private) in [
            (&self.data_dir, true),
            (&self.repo_root, false),
            (&self.worktree_root, false),
            (&self.tmp_root, true),
        ] {
            if !path.exists() {
                fs::create_dir_all(path).map_err(|_| ConfigError::WorkerKeyState)?;
                #[cfg(unix)]
                if private {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
                }
                #[cfg(not(unix))]
                let _ = private;
            }
        }
        Ok(())
    }

    /// Loads the stable local `worker_key` from the data dir or creates it atomically.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::WorkerKeyState`] / [`ConfigError::WorkerKeyGeneration`] when the
    /// key file or data directory cannot be read/created or contains invalid data.
    pub fn load_or_create_worker_key(&self) -> Result<String, ConfigError> {
        self.ensure_directories()?;
        let path = self.data_dir.join(WORKER_KEY_FILE_NAME);
        if path.exists() {
            return read_worker_key(&path);
        }
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| ConfigError::WorkerKeyGeneration)?;
        let mut key = String::with_capacity(3 + 32);
        key.push_str("wk_");
        for byte in bytes {
            let _ = write!(key, "{byte:02x}");
        }
        let temp_path = self
            .data_dir
            .join(format!("{WORKER_KEY_FILE_NAME}.tmp-{}", std::process::id()));
        let write_result = (|| -> std::io::Result<()> {
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                options.mode(0o600);
            }
            let mut file = options.open(&temp_path)?;
            writeln!(file, "{key}")?;
            file.sync_all()?;
            fs::rename(&temp_path, &path)
        })();
        if let Err(error) = write_result {
            let _ = fs::remove_file(&temp_path);
            if path.exists() {
                return read_worker_key(&path);
            }
            let _ = error;
            return Err(ConfigError::WorkerKeyState);
        }
        Ok(key)
    }
}

fn read_worker_key(path: &Path) -> Result<String, ConfigError> {
    let content = fs::read_to_string(path).map_err(|_| ConfigError::WorkerKeyState)?;
    let key = content.trim();
    if key.is_empty()
        || key.len() > 128
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':'))
    {
        return Err(ConfigError::WorkerKeyState);
    }
    Ok(key.to_owned())
}

fn probe_version(command: &mut std::process::Command) -> Option<String> {
    let output = command
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let combined = if output.stdout.is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    let text = String::from_utf8_lossy(&combined);
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let token = line.split_whitespace().last().unwrap_or(line);
    let version: String = token
        .chars()
        .filter(|character| !character.is_control())
        .take(64)
        .collect();
    (!version.is_empty()).then_some(version)
}

/// Formats the configured data-dir worker key path for diagnostics without reading the file.
#[must_use]
pub fn worker_key_path(config: &WorkerConfig) -> PathBuf {
    config.data_dir().join(WORKER_KEY_FILE_NAME)
}
