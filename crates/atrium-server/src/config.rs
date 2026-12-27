//! Server configuration loaded from environment variables.
//!
//! `DATABASE_URL` is the only required variable; the remaining settings have safe defaults.
//! Secret values are never included in error messages or `Debug` output.

use std::fmt;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use atrium_contracts::updates::PlatformExpectation;
use atrium_contracts::worker::{DEFAULT_AGENT_TIMEOUT_MS, MAX_AGENT_TIMEOUT_MS, RunTaskLimits};
use thiserror::Error;
use url::Url;

use crate::ai::{
    AI_API_KEY_ENV, AI_BASE_URL_ENV, AI_MODEL_ENV, AI_PROVIDER_ENV, AI_TIMEOUT_MS_ENV,
    DEFAULT_AI_TIMEOUT_MS, MAX_AI_TIMEOUT_MS, MIN_AI_TIMEOUT_MS, ProviderConfig, ProviderMode,
};
use crate::preview::PreviewConfig;
use atrium_contracts::preview::LIVE_PREVIEW_PROXY_SECRET_ENV;

/// One project override policy for task agents and the Designer, including recovery.
pub(crate) fn effective_agent_timeout_ms(server_ms: u64, project_ms: Option<u64>) -> u64 {
    project_ms
        .filter(|ms| (1..=MAX_AGENT_TIMEOUT_MS).contains(ms))
        .unwrap_or(server_ms)
}

/// Environment variable holding the PostgreSQL connection URL.
pub const DATABASE_URL_ENV: &str = "DATABASE_URL";
/// Environment variable holding the server listen address (`IP:port`).
pub const BIND_ENV: &str = "ATRIUM_BIND";
/// Environment variable holding the `tracing` filter directive.
pub const LOG_FILTER_ENV: &str = "RUST_LOG";
/// Environment variable holding the public base URL used for links and origin checks.
pub const PUBLIC_URL_ENV: &str = "ATRIUM_PUBLIC_URL";
/// Environment variable that explicitly permits insecure cookies for local development.
pub const DEV_INSECURE_COOKIES_ENV: &str = "ATRIUM_DEV_INSECURE_COOKIES";
/// Environment variable holding the expected worker build commit for stale-build reporting.
pub const EXPECTED_COMMIT_ENV: &str = "ATRIUM_EXPECTED_COMMIT";
/// Environment variable switching the deterministic supervisor path on/off (default on).
pub const SUPERVISOR_ENABLED_ENV: &str = "ATRIUM_SUPERVISOR_ENABLED";
/// Environment variable configuring the supervisor tick interval in milliseconds.
pub const SUPERVISOR_TICK_INTERVAL_MS_ENV: &str = "ATRIUM_SUPERVISOR_TICK_INTERVAL_MS";
/// Environment variable configuring the supervisor wake fallback poll interval in milliseconds.
pub const SUPERVISOR_WAKE_FALLBACK_MS_ENV: &str = "ATRIUM_SUPERVISOR_WAKE_FALLBACK_MS";
/// Environment variable configuring the bounded deploy-wide drain timeout in milliseconds.
pub const DEPLOY_DRAIN_TIMEOUT_MS_ENV: &str = "ATRIUM_DEPLOY_DRAIN_TIMEOUT_MS";
/// Environment variable configuring the base per-project supervisor capacity before boosts.
pub const SUPERVISOR_BASE_PROJECT_SLOTS_ENV: &str = "ATRIUM_SUPERVISOR_BASE_PROJECT_SLOTS";
/// Environment variable configuring the worker heartbeat staleness threshold in milliseconds.
pub const WORKER_OFFLINE_AFTER_MS_ENV: &str = "ATRIUM_WORKER_OFFLINE_AFTER_MS";
/// Environment variable configuring the default agent/OpenCode wall timeout in milliseconds.
pub const AGENT_TIMEOUT_MS_ENV: &str = "ATRIUM_AGENT_TIMEOUT_MS";
/// Environment variable configuring the Ready long-wait incident threshold in milliseconds.
pub const SUPERVISOR_READY_WAIT_MS_ENV: &str = "ATRIUM_SUPERVISOR_READY_WAIT_MS";
/// Environment variable overriding the built Atrium Ops static UI directory (`ATRIUM_OPS_UI_DIR`).
pub const OPS_UI_DIR_ENV: &str = "ATRIUM_OPS_UI_DIR";

/// Default bind address: loopback only unless configured otherwise.
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";
/// Default tracing filter when `RUST_LOG` is not set.
pub const DEFAULT_LOG_FILTER: &str = "atrium_server=info";

/// Returns the default built Atrium Ops UI directory (`apps/ops/dist` in the repository).
///
/// The static directory is resolved at serve time; tests and deployments override it with
/// [`OPS_UI_DIR_ENV`]. No directory path is ever exposed in Ops API responses or error bodies.
#[must_use]
pub fn default_ops_ui_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("apps")
        .join("ops")
        .join("dist")
}
/// Default supervisor tick interval in milliseconds (1 second).
pub const DEFAULT_SUPERVISOR_TICK_INTERVAL_MS: u64 = 1_000;
/// Default supervisor wake fallback poll interval in milliseconds (5 seconds).
pub const DEFAULT_SUPERVISOR_WAKE_FALLBACK_MS: u64 = 5_000;
/// Default bounded deploy drain timeout in milliseconds (60 seconds).
pub const DEFAULT_DEPLOY_DRAIN_TIMEOUT_MS: u32 = 60_000;
/// Default worker heartbeat staleness threshold in milliseconds (5 minutes).
pub const DEFAULT_WORKER_OFFLINE_AFTER_MS: u64 = 300_000;
/// Default Ready long-wait incident threshold in milliseconds (5 minutes).
pub const DEFAULT_SUPERVISOR_READY_WAIT_MS: u64 = 300_000;

/// Validated server configuration.
///
/// `DATABASE_URL` is kept private and the manual [`fmt::Debug`] implementation redacts its
/// password so accidental debug logging cannot leak credentials.
#[derive(Clone)]
pub struct ServerConfig {
    database_url: String,
    bind_addr: SocketAddr,
    log_filter: String,
    public_url: Option<Url>,
    dev_insecure_cookies: bool,
    expected_platform: PlatformExpectation,
    supervisor_enabled: bool,
    supervisor_tick_interval_ms: u64,
    supervisor_wake_fallback_ms: u64,
    deploy_drain_timeout_ms: u32,
    supervisor_base_project_slots: Option<u32>,
    worker_offline_after_ms: u64,
    agent_timeout_ms: u64,
    supervisor_ready_wait_ms: u64,
    ops_ui_dir: PathBuf,
    ai_provider: ProviderConfig,
    preview: PreviewConfig,
    preview_proxy_secret: Option<String>,
}

impl ServerConfig {
    /// Loads and validates configuration from the process environment.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a required variable is missing or a value is invalid. Error
    /// messages name the variable but never echo its value.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Loads and validates configuration from a caller-provided lookup function.
    ///
    /// This is the testable core of [`ServerConfig::from_env`]; it does not read or mutate the
    /// process environment.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a required variable is missing or a value is invalid. Error
    /// messages name the variable but never echo its value.
    #[allow(clippy::too_many_lines)]
    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let database_url =
            lookup_value(&lookup, DATABASE_URL_ENV).ok_or(ConfigError::MissingDatabaseUrl)?;
        validate_database_url(&database_url)?;

        let bind_raw = lookup_value(&lookup, BIND_ENV).unwrap_or_else(|| DEFAULT_BIND.to_owned());
        let bind_addr =
            SocketAddr::from_str(&bind_raw).map_err(|_| ConfigError::InvalidBindAddress)?;

        let log_filter =
            lookup_value(&lookup, LOG_FILTER_ENV).unwrap_or_else(|| DEFAULT_LOG_FILTER.to_owned());

        let public_url = match lookup_value(&lookup, PUBLIC_URL_ENV) {
            Some(value) => Some(parse_public_url(&value)?),
            None => None,
        };

        let dev_insecure_cookies = match lookup_value(&lookup, DEV_INSECURE_COOKIES_ENV) {
            Some(value) => parse_bool(DEV_INSECURE_COOKIES_ENV, &value)?,
            None => false,
        };
        let expected_platform = crate::updates::validate_expected_platform(None, &lookup)?;
        let supervisor_enabled = match lookup_value(&lookup, SUPERVISOR_ENABLED_ENV) {
            Some(value) => parse_bool(SUPERVISOR_ENABLED_ENV, &value)?,
            None => true,
        };
        let supervisor_tick_interval_ms = parse_positive_u64(
            SUPERVISOR_TICK_INTERVAL_MS_ENV,
            lookup_value(&lookup, SUPERVISOR_TICK_INTERVAL_MS_ENV).as_deref(),
            DEFAULT_SUPERVISOR_TICK_INTERVAL_MS,
        )?;
        let supervisor_wake_fallback_ms = parse_positive_u64(
            SUPERVISOR_WAKE_FALLBACK_MS_ENV,
            lookup_value(&lookup, SUPERVISOR_WAKE_FALLBACK_MS_ENV).as_deref(),
            DEFAULT_SUPERVISOR_WAKE_FALLBACK_MS,
        )?;
        let deploy_drain_timeout_ms = parse_bounded_u32(
            DEPLOY_DRAIN_TIMEOUT_MS_ENV,
            lookup_value(&lookup, DEPLOY_DRAIN_TIMEOUT_MS_ENV).as_deref(),
            DEFAULT_DEPLOY_DRAIN_TIMEOUT_MS,
            86_400_000,
        )?;
        let supervisor_base_project_slots =
            match lookup_value(&lookup, SUPERVISOR_BASE_PROJECT_SLOTS_ENV) {
                Some(value) => {
                    let parsed = value
                        .parse::<u32>()
                        .ok()
                        .filter(|parsed| *parsed > 0)
                        .ok_or(ConfigError::InvalidPositiveInteger(
                            SUPERVISOR_BASE_PROJECT_SLOTS_ENV,
                        ))?;
                    Some(parsed)
                }
                None => None,
            };
        let worker_offline_after_ms = parse_positive_u64(
            WORKER_OFFLINE_AFTER_MS_ENV,
            lookup_value(&lookup, WORKER_OFFLINE_AFTER_MS_ENV).as_deref(),
            DEFAULT_WORKER_OFFLINE_AFTER_MS,
        )?;
        let agent_timeout_ms = parse_bounded_u64(
            AGENT_TIMEOUT_MS_ENV,
            lookup_value(&lookup, AGENT_TIMEOUT_MS_ENV).as_deref(),
            DEFAULT_AGENT_TIMEOUT_MS,
            MAX_AGENT_TIMEOUT_MS,
        )?;
        let supervisor_ready_wait_ms = parse_positive_u64(
            SUPERVISOR_READY_WAIT_MS_ENV,
            lookup_value(&lookup, SUPERVISOR_READY_WAIT_MS_ENV).as_deref(),
            DEFAULT_SUPERVISOR_READY_WAIT_MS,
        )?;
        let ops_ui_dir =
            lookup_value(&lookup, OPS_UI_DIR_ENV).map_or_else(default_ops_ui_dir, PathBuf::from);
        let ai_provider = parse_ai_provider(&lookup)?;
        let preview = PreviewConfig::from_lookup(&lookup);
        let preview_proxy_secret =
            lookup_value(&lookup, LIVE_PREVIEW_PROXY_SECRET_ENV).filter(|value| {
                value.len() >= 32
                    && value.len() <= 512
                    && !value.chars().any(char::is_control)
                    && !value.chars().any(char::is_whitespace)
            });

        Ok(Self {
            database_url,
            bind_addr,
            log_filter,
            public_url,
            dev_insecure_cookies,
            expected_platform,
            supervisor_enabled,
            supervisor_tick_interval_ms,
            supervisor_wake_fallback_ms,
            deploy_drain_timeout_ms,
            supervisor_base_project_slots,
            worker_offline_after_ms,
            agent_timeout_ms,
            supervisor_ready_wait_ms,
            ops_ui_dir,
            ai_provider,
            preview,
            preview_proxy_secret,
        })
    }

    /// Returns the raw PostgreSQL connection URL for pool creation.
    ///
    /// Callers must not log this value; use [`ServerConfig::redacted_database_url`] or `Debug`.
    #[must_use]
    pub fn database_url(&self) -> &str {
        &self.database_url
    }

    /// Returns the validated listen address.
    #[must_use]
    pub const fn bind_addr(&self) -> SocketAddr {
        self.bind_addr
    }

    /// Returns the configured `tracing` filter directive.
    #[must_use]
    pub fn log_filter(&self) -> &str {
        &self.log_filter
    }

    /// Returns the configured public base URL, if any.
    #[must_use]
    pub fn public_url(&self) -> Option<&Url> {
        self.public_url.as_ref()
    }

    /// True when the explicit local-development insecure-cookie override is enabled.
    #[must_use]
    pub const fn dev_insecure_cookies(&self) -> bool {
        self.dev_insecure_cookies
    }

    /// True unless the explicit local-development insecure-cookie override is enabled.
    #[must_use]
    pub const fn cookie_secure(&self) -> bool {
        !self.dev_insecure_cookies
    }

    /// Expected worker build commit used for stale-build reporting, when configured.
    #[must_use]
    pub fn expected_commit(&self) -> Option<&str> {
        self.expected_platform.expected_commit.as_deref()
    }

    /// Validated once for update scheduling, Ops, registration and worker admission.
    #[must_use]
    pub const fn expected_platform(&self) -> &PlatformExpectation {
        &self.expected_platform
    }

    /// True when the deterministic supervisor path is enabled (default on).
    #[must_use]
    pub const fn supervisor_enabled(&self) -> bool {
        self.supervisor_enabled
    }

    /// Supervisor tick interval in milliseconds while active work exists.
    #[must_use]
    pub const fn supervisor_tick_interval_ms(&self) -> u64 {
        self.supervisor_tick_interval_ms
    }

    /// Durable periodic wake fallback interval in milliseconds.
    #[must_use]
    pub const fn supervisor_wake_fallback_ms(&self) -> u64 {
        self.supervisor_wake_fallback_ms
    }

    /// Bounded deploy-wide drain timeout in milliseconds.
    #[must_use]
    pub const fn deploy_drain_timeout_ms(&self) -> u32 {
        self.deploy_drain_timeout_ms
    }

    /// Optional base per-project supervisor capacity before temporary boosts.
    #[must_use]
    pub const fn supervisor_base_project_slots(&self) -> Option<u32> {
        self.supervisor_base_project_slots
    }

    /// Worker heartbeat staleness threshold in milliseconds.
    #[must_use]
    pub const fn worker_offline_after_ms(&self) -> u64 {
        self.worker_offline_after_ms
    }

    pub(crate) fn worker_offline_after(&self) -> time::Duration {
        time::Duration::milliseconds(
            i64::try_from(self.worker_offline_after_ms).unwrap_or(i64::MAX),
        )
    }

    /// Default agent/OpenCode wall timeout in milliseconds.
    #[must_use]
    pub const fn agent_timeout_ms(&self) -> u64 {
        self.agent_timeout_ms
    }

    /// Builds run-task limits with the configured default agent timeout and an optional validated
    /// per-project override.
    #[must_use]
    pub fn run_task_limits(&self, project_agent_timeout_ms: Option<u64>) -> RunTaskLimits {
        RunTaskLimits {
            agent_timeout_ms: effective_agent_timeout_ms(
                self.agent_timeout_ms,
                project_agent_timeout_ms,
            ),
            ..RunTaskLimits::default()
        }
    }

    /// Ready long-wait incident threshold in milliseconds.
    #[must_use]
    pub const fn supervisor_ready_wait_ms(&self) -> u64 {
        self.supervisor_ready_wait_ms
    }

    /// Configured directory holding the built Atrium Ops static UI (`apps/ops/dist` by default).
    #[must_use]
    pub fn ops_ui_dir(&self) -> &Path {
        &self.ops_ui_dir
    }

    /// Native text-provider configuration (disabled by default).
    #[must_use]
    pub const fn ai_provider(&self) -> &ProviderConfig {
        &self.ai_provider
    }

    /// Preview feature/origin configuration (live preview disabled by default).
    #[must_use]
    pub fn preview_config(&self) -> PreviewConfig {
        self.preview.clone()
    }

    /// Per-deployment live-preview proxy signing secret (never logged).
    #[must_use]
    pub fn preview_proxy_secret(&self) -> Option<&str> {
        self.preview_proxy_secret.as_deref()
    }

    /// True only when live preview is explicitly enabled with a dedicated origin and a bounded
    /// proxy signing secret is configured.
    #[must_use]
    pub fn live_preview_proxy_available(&self) -> bool {
        if !self.preview.live_preview_available() || self.preview_proxy_secret.is_none() {
            return false;
        }
        let Some(origin) = self.preview.preview_origin.as_deref() else {
            return false;
        };
        let Ok(preview_url) = url::Url::parse(origin) else {
            return false;
        };
        !self
            .public_url
            .as_ref()
            .is_some_and(|public| public.origin() == preview_url.origin())
    }

    /// Returns the database URL with any password redacted.
    #[must_use]
    pub fn redacted_database_url(&self) -> String {
        redact_database_url(&self.database_url)
    }
}

impl fmt::Debug for ServerConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ServerConfig")
            .field("database_url", &redact_database_url(&self.database_url))
            .field("bind_addr", &self.bind_addr)
            .field("log_filter", &self.log_filter)
            .field("public_url", &self.public_url)
            .field("dev_insecure_cookies", &self.dev_insecure_cookies)
            .field("expected_commit", &self.expected_platform.expected_commit)
            .field("supervisor_enabled", &self.supervisor_enabled)
            .field(
                "supervisor_tick_interval_ms",
                &self.supervisor_tick_interval_ms,
            )
            .field(
                "supervisor_wake_fallback_ms",
                &self.supervisor_wake_fallback_ms,
            )
            .field("deploy_drain_timeout_ms", &self.deploy_drain_timeout_ms)
            .field(
                "supervisor_base_project_slots",
                &self.supervisor_base_project_slots,
            )
            .field("worker_offline_after_ms", &self.worker_offline_after_ms)
            .field("agent_timeout_ms", &self.agent_timeout_ms)
            .field("supervisor_ready_wait_ms", &self.supervisor_ready_wait_ms)
            .field("ops_ui_dir", &self.ops_ui_dir)
            .field("ai_provider", &self.ai_provider)
            .field("preview", &self.preview)
            .field(
                "preview_proxy_secret",
                &self.preview_proxy_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .finish()
    }
}

/// Configuration validation / loading errors.
///
/// Messages never include environment variable values because they may contain credentials.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// `DATABASE_URL` was not provided.
    #[error("DATABASE_URL is required")]
    MissingDatabaseUrl,
    /// `DATABASE_URL` is not a valid PostgreSQL URL.
    #[error("DATABASE_URL is not a valid PostgreSQL URL")]
    InvalidDatabaseUrl,
    /// `ATRIUM_BIND` is not a valid socket address.
    #[error("ATRIUM_BIND is not a valid socket address")]
    InvalidBindAddress,
    /// `ATRIUM_PUBLIC_URL` is not a valid HTTP(S) URL without credentials.
    #[error("ATRIUM_PUBLIC_URL is not a valid http(s) URL")]
    InvalidPublicUrl,
    /// A worker build or renderer expectation is malformed.
    #[error(transparent)]
    InvalidPlatform(#[from] crate::updates::ExpectedConfigError),
    /// A boolean environment variable has an unsupported value.
    #[error("{0} must be one of 0, 1, true or false")]
    InvalidBoolean(&'static str),
    /// A numeric environment variable is not a positive integer.
    #[error("{0} must be a positive integer")]
    InvalidPositiveInteger(&'static str),
    /// A numeric environment variable is outside its accepted range.
    #[error("{0} is out of range")]
    OutOfRange(&'static str),
    /// `ATRIUM_AI_PROVIDER` is not a supported provider mode.
    #[error("ATRIUM_AI_PROVIDER must be disabled or openai_compatible")]
    InvalidAiProviderMode,
    /// `ATRIUM_AI_BASE_URL` is missing or not a valid HTTP(S) URL without credentials.
    #[error(
        "ATRIUM_AI_BASE_URL must be a valid http(s) URL without credentials when the AI provider is enabled"
    )]
    InvalidAiProviderBaseUrl,
    /// `ATRIUM_AI_MODEL` is missing or invalid.
    #[error("ATRIUM_AI_MODEL must be a non-empty model id when the AI provider is enabled")]
    InvalidAiProviderModel,
    /// `ATRIUM_AI_API_KEY` contains control characters or is too long.
    #[error("ATRIUM_AI_API_KEY contains invalid characters or is too long")]
    InvalidAiProviderApiKey,
}

fn parse_ai_provider<F>(lookup: &F) -> Result<ProviderConfig, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let mode = match lookup_value(lookup, AI_PROVIDER_ENV) {
        Some(value) => ProviderMode::parse(&value).ok_or(ConfigError::InvalidAiProviderMode)?,
        None => ProviderMode::Disabled,
    };
    if mode == ProviderMode::Disabled {
        return Ok(ProviderConfig::disabled());
    }
    let base_raw =
        lookup_value(lookup, AI_BASE_URL_ENV).ok_or(ConfigError::InvalidAiProviderBaseUrl)?;
    let parsed = Url::parse(&base_raw).map_err(|_| ConfigError::InvalidAiProviderBaseUrl)?;
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(ConfigError::InvalidAiProviderBaseUrl);
    }
    let base_url = base_raw.trim_end_matches('/').to_owned();
    let model = lookup_value(lookup, AI_MODEL_ENV)
        .filter(|value| !value.is_empty() && value.chars().count() <= 200)
        .ok_or(ConfigError::InvalidAiProviderModel)?;
    let api_key = match lookup_value(lookup, AI_API_KEY_ENV) {
        Some(value) if !value.is_empty() => {
            if value.chars().count() > 4096 || value.chars().any(char::is_control) {
                return Err(ConfigError::InvalidAiProviderApiKey);
            }
            Some(value)
        }
        _ => None,
    };
    let timeout_ms = parse_bounded_u64(
        AI_TIMEOUT_MS_ENV,
        lookup_value(lookup, AI_TIMEOUT_MS_ENV).as_deref(),
        DEFAULT_AI_TIMEOUT_MS,
        MAX_AI_TIMEOUT_MS,
    )?
    .clamp(MIN_AI_TIMEOUT_MS, MAX_AI_TIMEOUT_MS);
    Ok(ProviderConfig::new(
        mode,
        Some(base_url),
        Some(model),
        api_key,
        timeout_ms,
    ))
}

/// Redacts the password component of a PostgreSQL URL for safe logging.
///
/// URLs without a password are returned unchanged. Unparseable values return `[REDACTED]` rather
/// than risking leaking a credential-shaped value.
#[must_use]
pub fn redact_database_url(database_url: &str) -> String {
    let Some(scheme_end) = database_url.find("://") else {
        return "[REDACTED]".to_owned();
    };
    let authority_start = scheme_end + 3;
    let rest = &database_url[authority_start..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let Some(at_index) = authority.rfind('@') else {
        return database_url.to_owned();
    };
    let userinfo = &authority[..at_index];
    let Some(colon_index) = userinfo.find(':') else {
        return database_url.to_owned();
    };
    format!(
        "{}{}:***{}",
        &database_url[..authority_start],
        &userinfo[..colon_index],
        &rest[at_index..]
    )
}

fn lookup_value<F>(lookup: &F, name: &str) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    lookup(name)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn validate_database_url(database_url: &str) -> Result<(), ConfigError> {
    let parsed = Url::parse(database_url).map_err(|_| ConfigError::InvalidDatabaseUrl)?;
    if !matches!(parsed.scheme(), "postgres" | "postgresql") || parsed.host_str().is_none() {
        return Err(ConfigError::InvalidDatabaseUrl);
    }
    Ok(())
}

fn parse_public_url(value: &str) -> Result<Url, ConfigError> {
    let parsed = Url::parse(value).map_err(|_| ConfigError::InvalidPublicUrl)?;
    let has_credentials = !parsed.username().is_empty() || parsed.password().is_some();
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || has_credentials
    {
        return Err(ConfigError::InvalidPublicUrl);
    }
    Ok(parsed)
}

fn parse_bool(name: &'static str, value: &str) -> Result<bool, ConfigError> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" => Ok(true),
        "0" | "false" => Ok(false),
        _ => Err(ConfigError::InvalidBoolean(name)),
    }
}

fn parse_positive_u64(
    name: &'static str,
    raw: Option<&str>,
    default: u64,
) -> Result<u64, ConfigError> {
    match raw {
        None => Ok(default),
        Some(value) => value
            .parse::<u64>()
            .ok()
            .filter(|parsed| *parsed > 0)
            .ok_or(ConfigError::InvalidPositiveInteger(name)),
    }
}

fn parse_bounded_u32(
    name: &'static str,
    raw: Option<&str>,
    default: u32,
    max: u32,
) -> Result<u32, ConfigError> {
    match raw {
        None => Ok(default),
        Some(value) => {
            let parsed = value
                .parse::<u32>()
                .map_err(|_| ConfigError::InvalidPositiveInteger(name))?;
            if parsed == 0 {
                return Err(ConfigError::InvalidPositiveInteger(name));
            }
            if parsed > max {
                return Err(ConfigError::OutOfRange(name));
            }
            Ok(parsed)
        }
    }
}

fn parse_bounded_u64(
    name: &'static str,
    raw: Option<&str>,
    default: u64,
    max: u64,
) -> Result<u64, ConfigError> {
    match raw {
        None => Ok(default),
        Some(value) => {
            let parsed = value
                .parse::<u64>()
                .map_err(|_| ConfigError::InvalidPositiveInteger(name))?;
            if parsed == 0 {
                return Err(ConfigError::InvalidPositiveInteger(name));
            }
            if parsed > max {
                return Err(ConfigError::OutOfRange(name));
            }
            Ok(parsed)
        }
    }
}
