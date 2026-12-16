//! Server configuration loaded from environment variables.
//!
//! `DATABASE_URL` is the only required variable; the remaining settings have safe defaults.
//! Secret values are never included in error messages or `Debug` output.

use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;

use thiserror::Error;
use url::Url;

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

/// Default bind address: loopback only unless configured otherwise.
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";
/// Default tracing filter when `RUST_LOG` is not set.
pub const DEFAULT_LOG_FILTER: &str = "atrium_server=info";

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
    expected_commit: Option<String>,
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
        let expected_commit =
            lookup_value(&lookup, EXPECTED_COMMIT_ENV).filter(|value| !value.is_empty());

        Ok(Self {
            database_url,
            bind_addr,
            log_filter,
            public_url,
            dev_insecure_cookies,
            expected_commit,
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
        self.expected_commit.as_deref()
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
            .field("expected_commit", &self.expected_commit)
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
    /// A boolean environment variable has an unsupported value.
    #[error("{0} must be one of 0, 1, true or false")]
    InvalidBoolean(&'static str),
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
