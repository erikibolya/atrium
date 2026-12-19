//! `OpenCode` adapter configuration: endpoint, auth secret, pinned version, timeouts and caps.
//!
//! Secrets are wrapped in [`SecretValue`], whose `Debug`/`Display` output is always redacted.
//! The adapter never logs configuration; errors include only operation names, status codes and
//! redacted, bounded diagnostics.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;

use url::Url;

use super::error::OpenCodeError;

/// Default loopback `OpenCode` HTTP base URL.
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:4096";
/// Default basic-auth username used by password-protected `OpenCode` servers.
pub const DEFAULT_BASIC_AUTH_USERNAME: &str = "opencode";
/// `OpenCode` major.minor version pinned by this adapter.
pub const PINNED_OPENCODE_VERSION: &str = "0.15";
/// Default health/info endpoint path (v2).
pub const DEFAULT_HEALTH_PATH: &str = "/api/info";
/// Legacy health endpoint path used when the v2 path is unavailable.
pub const LEGACY_HEALTH_PATH: &str = "/global/health";
/// Default SSE event stream endpoint path (`OpenCode` v2.x).
pub const DEFAULT_EVENT_PATH: &str = "/api/event";
/// Legacy SSE event stream endpoint path used as fallback when v2 is unavailable.
pub const LEGACY_EVENT_PATH: &str = "/event";
/// Default per-request timeout for control API calls.
///
/// Control calls (create session, prompt enqueue, transcript/stats reads) can take longer than a
/// few seconds when several `OpenCode` servers start concurrently on one worker; a short 5 s timeout
/// surfaced as transient `opencode_timeout`/`reviewer_config_failed` blocks. The prompt wall-clock
/// timeout and SSE idle timeout still bound actual agent/reviewer work.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
/// Default health/version probe timeout.
pub const DEFAULT_HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
/// Default TCP connect timeout.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// Default wall-clock timeout for one prompt/run.
pub const DEFAULT_PROMPT_TIMEOUT: Duration = Duration::from_secs(600);
/// Default SSE idle timeout while waiting for session events.
pub const DEFAULT_STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(120);
/// Default delay between SSE reconnect attempts.
pub const DEFAULT_STREAM_RECONNECT_DELAY: Duration = Duration::from_millis(250);
/// Default reconnect attempts after an SSE stream closes before completion.
pub const DEFAULT_STREAM_MAX_RECONNECTS: usize = 2;
/// Default poll interval when [`EventMode::Poll`] is configured.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(250);
/// Default HTTP response header byte cap.
pub const DEFAULT_MAX_HEADER_BYTES: usize = 64 * 1024;
/// Default JSON response body byte cap.
pub const DEFAULT_MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
/// Default maximum bytes buffered for one SSE event.
pub const DEFAULT_MAX_EVENT_BYTES: usize = 64 * 1024;
/// Default maximum bytes of text extracted from one `OpenCode` event.
pub const DEFAULT_MAX_EVENT_TEXT_BYTES: usize = 2048;
/// Default maximum mapped events emitted per stream.
pub const DEFAULT_MAX_EVENTS: usize = 512;
/// Default maximum bytes of diagnostic text carried by an error.
pub const DEFAULT_MAX_DIAGNOSTIC_BYTES: usize = 4096;

/// A secret string whose `Debug`/`Display` output never reveals its value.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    /// Wraps a secret value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the raw value for an explicit protocol use (for example an auth header).
    ///
    /// Callers must never log, format or store the returned value in events/errors.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    /// True when the secret is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("\"[REDACTED]\"")
    }
}

impl fmt::Display for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// How the adapter waits for prompt completion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventMode {
    /// Consume the `OpenCode` SSE event stream (default).
    #[default]
    Sse,
    /// Poll `GET /api/session/{id}` every `poll_interval` until idle/outcome is observed.
    Poll,
}

/// Process launch settings for worker-managed `OpenCode` runtime (`opencode serve`).
///
/// Launching goes through the P2-04 bounded [`crate::exec::CommandRunner`] using a direct
/// executable + argument vector, isolated environment and process-group cleanup on cancellation.
#[derive(Debug, Clone)]
pub struct OpenCodeProcessConfig {
    /// Executable name or absolute path resolved by the P2-04 runner policy.
    pub program: String,
    /// Argument vector; `{hostname}` and `{port}` placeholders are replaced at launch.
    pub args: Vec<String>,
    /// Host/port advertised to the client; defaults must match the configured `base_url`.
    pub hostname: String,
    /// Port passed through the `{port}` placeholder.
    pub port: u16,
    /// Maximum runtime process lifetime before the P2-04 runner terminates the process group.
    pub process_timeout: Duration,
    /// Startup readiness timeout (health polling).
    pub startup_timeout: Duration,
    /// Startup readiness poll interval.
    pub startup_poll_interval: Duration,
}

impl Default for OpenCodeProcessConfig {
    fn default() -> Self {
        Self {
            program: "opencode".to_owned(),
            args: vec![
                "serve".to_owned(),
                "--hostname".to_owned(),
                "{hostname}".to_owned(),
                "--port".to_owned(),
                "{port}".to_owned(),
            ],
            hostname: "127.0.0.1".to_owned(),
            port: 4096,
            process_timeout: Duration::from_secs(3600),
            startup_timeout: Duration::from_secs(15),
            startup_poll_interval: Duration::from_millis(100),
        }
    }
}

/// Configuration for [`super::OpenCodeClient`].
///
/// `Debug` is safe to log because passwords, process secret values and known secrets are stored in
/// [`SecretValue`], which redacts itself.
#[derive(Debug, Clone)]
pub struct OpenCodeConfig {
    /// Base URL of the local `OpenCode` HTTP server (plain `http://`; loopback by default).
    pub base_url: String,
    /// Basic-auth username (default `opencode`).
    pub basic_auth_username: String,
    /// Optional inline basic-auth password. Empty means no auth.
    pub basic_auth_password: Option<SecretValue>,
    /// Optional environment variable name holding the basic-auth password.
    ///
    /// Resolved once when the client is built; a missing/empty value is a typed configuration
    /// error (fail closed). Inline `basic_auth_password` takes precedence when non-empty.
    pub basic_auth_password_env: Option<String>,
    /// Optional `OpenCode` model reference (`provider/id` with optional `#variant`).
    pub model: Option<String>,
    /// Optional `OpenCode` agent name used when a request does not override it.
    pub agent: Option<String>,
    /// Health/info endpoint path.
    pub health_path: String,
    /// Legacy health endpoint fallback path.
    pub legacy_health_path: String,
    /// SSE event stream endpoint path.
    pub event_path: String,
    /// Legacy SSE event stream fallback path.
    pub legacy_event_path: String,
    /// Optional owner-managed config/auth directory copied into the isolated per-run config/data
    /// directories before launching a managed process.
    pub owner_config_dir: Option<PathBuf>,
    /// Event delivery mode.
    pub event_mode: EventMode,
    /// Per-request timeout for JSON control calls.
    pub request_timeout: Duration,
    /// Health/version probe timeout.
    pub health_timeout: Duration,
    /// TCP connect timeout.
    pub connect_timeout: Duration,
    /// Default wall-clock timeout for one prompt/run.
    pub prompt_timeout: Duration,
    /// SSE idle timeout between chunks/events.
    pub stream_idle_timeout: Duration,
    /// Maximum SSE reconnect attempts before reporting the stream offline.
    pub stream_max_reconnects: usize,
    /// Delay between SSE reconnect attempts.
    pub stream_reconnect_delay: Duration,
    /// Poll interval for [`EventMode::Poll`].
    pub poll_interval: Duration,
    /// Accepted `OpenCode` version prefixes (major.minor or exact). Empty disables the pin check
    /// while still requiring a non-empty reported version.
    pub accepted_versions: Vec<String>,
    /// Maximum HTTP response header bytes.
    pub max_header_bytes: usize,
    /// Maximum JSON response body bytes.
    pub max_response_bytes: usize,
    /// Maximum bytes buffered for one SSE event.
    pub max_event_bytes: usize,
    /// Maximum bytes of text extracted from one mapped event.
    pub max_event_text_bytes: usize,
    /// Maximum mapped events emitted per stream.
    pub max_events: usize,
    /// Maximum diagnostic bytes included in an error message.
    pub max_diagnostic_bytes: usize,
    /// Extra known secret values redacted from events and diagnostics.
    pub known_secrets: Vec<SecretValue>,
    /// Runtime credentials passed to a launched `OpenCode` process through the P2-04 secret-env
    /// channel (for example `OPENAI_API_KEY`); never logged or placed in prompts/events.
    pub process_secret_env: Vec<(String, SecretValue)>,
    /// Optional worker-managed runtime process launch settings.
    pub process: Option<OpenCodeProcessConfig>,
}

impl Default for OpenCodeConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            basic_auth_username: DEFAULT_BASIC_AUTH_USERNAME.to_owned(),
            basic_auth_password: None,
            basic_auth_password_env: None,
            model: None,
            agent: None,
            health_path: DEFAULT_HEALTH_PATH.to_owned(),
            legacy_health_path: LEGACY_HEALTH_PATH.to_owned(),
            event_path: DEFAULT_EVENT_PATH.to_owned(),
            legacy_event_path: LEGACY_EVENT_PATH.to_owned(),
            owner_config_dir: None,
            event_mode: EventMode::Sse,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            health_timeout: DEFAULT_HEALTH_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            prompt_timeout: DEFAULT_PROMPT_TIMEOUT,
            stream_idle_timeout: DEFAULT_STREAM_IDLE_TIMEOUT,
            stream_max_reconnects: DEFAULT_STREAM_MAX_RECONNECTS,
            stream_reconnect_delay: DEFAULT_STREAM_RECONNECT_DELAY,
            poll_interval: DEFAULT_POLL_INTERVAL,
            accepted_versions: vec![PINNED_OPENCODE_VERSION.to_owned()],
            max_header_bytes: DEFAULT_MAX_HEADER_BYTES,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            max_event_bytes: DEFAULT_MAX_EVENT_BYTES,
            max_event_text_bytes: DEFAULT_MAX_EVENT_TEXT_BYTES,
            max_events: DEFAULT_MAX_EVENTS,
            max_diagnostic_bytes: DEFAULT_MAX_DIAGNOSTIC_BYTES,
            known_secrets: Vec::new(),
            process_secret_env: Vec::new(),
            process: None,
        }
    }
}

impl OpenCodeConfig {
    /// Creates a configuration with the default loopback base URL and pinned version.
    #[must_use]
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            ..Self::default()
        }
    }

    /// Sets the base URL.
    #[must_use]
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets basic-auth credentials. An empty password disables auth.
    #[must_use]
    pub fn with_basic_auth(
        mut self,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        self.basic_auth_username = username.into();
        let value = password.into();
        self.basic_auth_password = if value.is_empty() {
            None
        } else {
            Some(SecretValue::new(value))
        };
        self
    }

    /// Resolves the basic-auth password from the named environment variable at client build time.
    #[must_use]
    pub fn with_basic_auth_password_env(mut self, env_name: impl Into<String>) -> Self {
        self.basic_auth_password_env = Some(env_name.into());
        self
    }

    /// Sets the default `OpenCode` model reference (`provider/id#variant`).
    #[must_use]
    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sets the default `OpenCode` agent name.
    #[must_use]
    pub fn with_agent(mut self, agent: impl Into<String>) -> Self {
        self.agent = Some(agent.into());
        self
    }

    /// Sets the pinned/accepted `OpenCode` versions (major.minor prefixes or exact strings).
    #[must_use]
    pub fn with_accepted_versions<I, S>(mut self, versions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.accepted_versions = versions.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the prompt wall-clock timeout.
    #[must_use]
    pub const fn with_prompt_timeout(mut self, timeout: Duration) -> Self {
        self.prompt_timeout = timeout;
        self
    }

    /// Sets the SSE idle timeout.
    #[must_use]
    pub const fn with_stream_idle_timeout(mut self, timeout: Duration) -> Self {
        self.stream_idle_timeout = timeout;
        self
    }

    /// Sets the event delivery mode.
    #[must_use]
    pub const fn with_event_mode(mut self, mode: EventMode) -> Self {
        self.event_mode = mode;
        self
    }

    /// Sets the poll interval used by [`EventMode::Poll`].
    #[must_use]
    pub const fn with_poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
        self
    }

    /// Sets the control-request timeout.
    #[must_use]
    pub const fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Sets the health/version probe timeout.
    #[must_use]
    pub const fn with_health_timeout(mut self, timeout: Duration) -> Self {
        self.health_timeout = timeout;
        self
    }

    /// Sets the TCP connect timeout.
    #[must_use]
    pub const fn with_connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    /// Sets the maximum mapped events emitted per stream.
    #[must_use]
    pub const fn with_max_events(mut self, max_events: usize) -> Self {
        self.max_events = max_events;
        self
    }

    /// Adds one extra known secret to redact from events and diagnostics.
    #[must_use]
    pub fn with_known_secret(mut self, secret: impl Into<String>) -> Self {
        self.known_secrets.push(SecretValue::new(secret));
        self
    }

    /// Adds one runtime credential passed to a launched `OpenCode` process via P2-04 secret env.
    #[must_use]
    pub fn with_process_secret_env(
        mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.process_secret_env
            .push((key.into(), SecretValue::new(value)));
        self
    }

    /// Enables worker-managed `OpenCode` process launch with `process`.
    #[must_use]
    pub fn with_process(mut self, process: OpenCodeProcessConfig) -> Self {
        self.process = Some(process);
        self
    }

    /// Sets the owner-managed config/auth directory copied into the isolated run layout.
    #[must_use]
    pub fn with_owner_config_dir(mut self, directory: impl Into<PathBuf>) -> Self {
        self.owner_config_dir = Some(directory.into());
        self
    }
}

/// Parsed, validated base URL used by the HTTP/1.1 loopback transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BaseUrl {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) base_path: String,
}

impl BaseUrl {
    /// Parses and validates an `OpenCode` base URL (plain HTTP, no embedded credentials/query).
    pub(crate) fn parse(raw: &str) -> Result<Self, OpenCodeError> {
        let url = Url::parse(raw.trim())
            .map_err(|_| OpenCodeError::config("base_url is not a valid URL"))?;
        if url.scheme() != "http" {
            return Err(OpenCodeError::config(
                "base_url must use plain http for the local OpenCode server",
            ));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(OpenCodeError::config(
                "base_url must not contain embedded credentials; use basic_auth parameters",
            ));
        }
        if url.query().is_some() || url.fragment().is_some() {
            return Err(OpenCodeError::config(
                "base_url must not contain a query string or fragment",
            ));
        }
        let host = url
            .host_str()
            .filter(|host| !host.is_empty())
            .ok_or_else(|| OpenCodeError::config("base_url has no host"))?
            .to_owned();
        let port = url.port_or_known_default().unwrap_or(80);
        let mut base_path = url.path().trim_end_matches('/').to_owned();
        if !base_path.starts_with('/') {
            base_path.insert(0, '/');
        }
        if base_path == "/" {
            base_path.clear();
        }
        Ok(Self {
            host,
            port,
            base_path,
        })
    }

    /// Resolves an endpoint path (optionally with query string) under the base path.
    pub(crate) fn target(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            return path.to_owned();
        }
        let trimmed = path.trim_start_matches('/');
        if self.base_path.is_empty() {
            format!("/{trimmed}")
        } else {
            format!("{}/{trimmed}", self.base_path)
        }
    }

    /// Value for the HTTP `Host` header.
    pub(crate) fn host_header(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == 80 {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }
}

/// Fully resolved adapter settings after environment resolution and version parsing.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedConfig {
    pub(crate) base: BaseUrl,
    pub(crate) config: OpenCodeConfig,
    pub(crate) auth_header: Option<String>,
    pub(crate) known_secrets: Vec<String>,
}

impl ResolvedConfig {
    /// Validates raw config, resolves auth password and builds the redaction secret set.
    pub(crate) fn resolve(config: OpenCodeConfig) -> Result<Self, OpenCodeError> {
        let base = BaseUrl::parse(&config.base_url)?;
        validate_path(&config.health_path, "health_path")?;
        validate_path(&config.legacy_health_path, "legacy_health_path")?;
        validate_path(&config.event_path, "event_path")?;
        validate_path(&config.legacy_event_path, "legacy_event_path")?;
        for (name, value) in [
            ("request_timeout", config.request_timeout),
            ("health_timeout", config.health_timeout),
            ("connect_timeout", config.connect_timeout),
            ("prompt_timeout", config.prompt_timeout),
            ("stream_idle_timeout", config.stream_idle_timeout),
            ("poll_interval", config.poll_interval),
        ] {
            if value.is_zero() {
                return Err(OpenCodeError::config(format!(
                    "{name} must be greater than zero"
                )));
            }
        }
        if config.max_header_bytes == 0
            || config.max_response_bytes == 0
            || config.max_event_bytes == 0
            || config.max_events == 0
            || config.max_diagnostic_bytes == 0
        {
            return Err(OpenCodeError::config(
                "response/event/diagnostic byte caps must be greater than zero",
            ));
        }
        if let Some(model) = config.model.as_deref() {
            parse_model_ref(model)?;
        }
        if let Some(agent) = config.agent.as_deref()
            && agent.trim().is_empty()
        {
            return Err(OpenCodeError::config("agent name must not be empty"));
        }

        let password = resolve_auth_password(&config)?;
        let auth_header = password
            .as_ref()
            .filter(|password| !password.is_empty())
            .map(|password| {
                let username = if config.basic_auth_username.is_empty() {
                    DEFAULT_BASIC_AUTH_USERNAME
                } else {
                    config.basic_auth_username.as_str()
                };
                let encoded = base64::engine::general_purpose::STANDARD
                    .encode(format!("{username}:{}", password.expose_secret()).as_bytes());
                format!("Basic {encoded}")
            });
        let mut known_secrets: Vec<String> = Vec::new();
        if let Some(password) = password {
            known_secrets.push(password.expose_secret().to_owned());
        }
        if let Some(header) = auth_header.as_deref()
            && let Some(token) = header.strip_prefix("Basic ")
        {
            known_secrets.push(token.to_owned());
        }
        for secret in &config.known_secrets {
            known_secrets.push(secret.expose_secret().to_owned());
        }
        for (_, secret) in &config.process_secret_env {
            known_secrets.push(secret.expose_secret().to_owned());
        }
        known_secrets.retain(|secret| !secret.is_empty());
        Ok(Self {
            base,
            config,
            auth_header,
            known_secrets,
        })
    }
}

fn resolve_auth_password(config: &OpenCodeConfig) -> Result<Option<SecretValue>, OpenCodeError> {
    if let Some(password) = &config.basic_auth_password
        && !password.is_empty()
    {
        return Ok(Some(password.clone()));
    }
    if let Some(env_name) = &config.basic_auth_password_env {
        if env_name.trim().is_empty() {
            return Err(OpenCodeError::config(
                "basic_auth_password_env must not be empty",
            ));
        }
        let value = std::env::var(env_name).map_err(|_| {
            OpenCodeError::config(format!(
                "basic auth password environment variable {env_name} is not set"
            ))
        })?;
        if value.is_empty() {
            return Err(OpenCodeError::config(format!(
                "basic auth password environment variable {env_name} is empty"
            )));
        }
        return Ok(Some(SecretValue::new(value)));
    }
    Ok(None)
}

fn validate_path(path: &str, name: &str) -> Result<(), OpenCodeError> {
    if path.trim().is_empty() || path.contains('\0') || path.chars().any(char::is_control) {
        return Err(OpenCodeError::config(format!(
            "{name} must be a non-empty relative/absolute API path"
        )));
    }
    if path.starts_with("http://") || path.starts_with("https://") {
        return Err(OpenCodeError::config(format!(
            "{name} must be a path on the configured base_url"
        )));
    }
    Ok(())
}

/// Parsed `OpenCode` model reference: `provider/id` with an optional `#variant` suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModelRef {
    pub(crate) provider_id: String,
    pub(crate) id: String,
    pub(crate) variant: Option<String>,
}

impl ModelRef {
    pub(crate) fn parse(value: &str) -> Result<Self, OpenCodeError> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(OpenCodeError::config("model reference must not be empty"));
        }
        let (reference, variant) = match trimmed.split_once('#') {
            Some((reference, variant)) => {
                let variant = variant.trim();
                if variant.is_empty() {
                    return Err(OpenCodeError::config(
                        "model variant after '#' must not be empty",
                    ));
                }
                (reference.trim(), Some(variant.to_owned()))
            }
            None => (trimmed, None),
        };
        let Some((provider, id)) = reference.split_once('/') else {
            return Err(OpenCodeError::config(
                "model reference must be 'provider/id' with optional '#variant'",
            ));
        };
        let provider = provider.trim();
        let id = id.trim();
        if provider.is_empty() || id.is_empty() {
            return Err(OpenCodeError::config(
                "model reference must have a non-empty provider and id",
            ));
        }
        Ok(Self {
            provider_id: provider.to_owned(),
            id: id.to_owned(),
            variant,
        })
    }
}

pub(crate) fn parse_model_ref(value: &str) -> Result<ModelRef, OpenCodeError> {
    ModelRef::parse(value)
}
