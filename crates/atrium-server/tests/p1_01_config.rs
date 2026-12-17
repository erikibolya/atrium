//! P1-01 config smoke tests: environment loading, defaults and secret redaction.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use atrium_contracts::worker::{DEFAULT_AGENT_TIMEOUT_MS, MAX_AGENT_TIMEOUT_MS};
use atrium_server::config::{
    AGENT_TIMEOUT_MS_ENV, BIND_ENV, ConfigError, DATABASE_URL_ENV, DEFAULT_BIND,
    DEFAULT_LOG_FILTER, DEV_INSECURE_COOKIES_ENV, LOG_FILTER_ENV, PUBLIC_URL_ENV, ServerConfig,
    redact_database_url,
};

type EnvMap = HashMap<String, String>;

fn env_config(pairs: &[(&str, &str)]) -> Result<ServerConfig, ConfigError> {
    let map: EnvMap = pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    ServerConfig::from_lookup(|name| map.get(name).cloned())
}

#[test]
fn config_loads_database_url_and_applies_safe_defaults() {
    let config = env_config(&[(
        DATABASE_URL_ENV,
        "postgres://atrium:atrium@localhost:5432/atrium_dev",
    )])
    .expect("valid minimal config");

    assert_eq!(
        config.bind_addr(),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080)
    );
    assert_eq!(config.bind_addr().to_string(), DEFAULT_BIND);
    assert_eq!(config.log_filter(), DEFAULT_LOG_FILTER);
    assert!(config.public_url().is_none());
    assert!(!config.dev_insecure_cookies());
    assert!(config.cookie_secure());
}

#[test]
fn config_parses_agent_timeout_override_and_rejects_zero_or_excessive_values() {
    const DB_URL: &str = "postgres://atrium:atrium@localhost:5432/atrium_dev";

    let defaults = env_config(&[(DATABASE_URL_ENV, DB_URL)]).expect("defaults");
    assert_eq!(defaults.agent_timeout_ms(), DEFAULT_AGENT_TIMEOUT_MS);
    assert_eq!(defaults.agent_timeout_ms(), 1_800_000);
    let default_limits = defaults.run_task_limits(None);
    assert_eq!(default_limits.agent_timeout_ms, DEFAULT_AGENT_TIMEOUT_MS);
    assert_eq!(default_limits.verify_timeout_ms, 900_000);
    assert_eq!(default_limits.reviewer_timeout_ms, 900_000);
    assert_eq!(
        defaults.run_task_limits(Some(900_000)).agent_timeout_ms,
        900_000
    );
    assert_eq!(
        defaults
            .run_task_limits(Some(MAX_AGENT_TIMEOUT_MS + 1))
            .agent_timeout_ms,
        DEFAULT_AGENT_TIMEOUT_MS
    );

    let overridden = env_config(&[
        (DATABASE_URL_ENV, DB_URL),
        (AGENT_TIMEOUT_MS_ENV, "2400000"),
    ])
    .expect("custom timeout");
    assert_eq!(overridden.agent_timeout_ms(), 2_400_000);
    assert_eq!(overridden.run_task_limits(None).agent_timeout_ms, 2_400_000);
    assert_eq!(
        overridden.run_task_limits(Some(1_200_000)).agent_timeout_ms,
        1_200_000
    );

    for bad in ["0", "not-a-number"] {
        let error = env_config(&[(DATABASE_URL_ENV, DB_URL), (AGENT_TIMEOUT_MS_ENV, bad)])
            .expect_err("invalid timeout must fail");
        assert_eq!(
            error,
            ConfigError::InvalidPositiveInteger(AGENT_TIMEOUT_MS_ENV)
        );
    }
    let over = (MAX_AGENT_TIMEOUT_MS + 1).to_string();
    let error = env_config(&[(DATABASE_URL_ENV, DB_URL), (AGENT_TIMEOUT_MS_ENV, &over)])
        .expect_err("excessive timeout must fail");
    assert_eq!(error, ConfigError::OutOfRange(AGENT_TIMEOUT_MS_ENV));
}

#[test]
fn config_loads_all_supported_settings() {
    let config = env_config(&[
        (
            DATABASE_URL_ENV,
            "postgres://atrium:atrium@localhost:5432/atrium_dev",
        ),
        (BIND_ENV, "0.0.0.0:9090"),
        (LOG_FILTER_ENV, "atrium_server=debug,tower_http=info"),
        (PUBLIC_URL_ENV, "https://atrium.example.test"),
        (DEV_INSECURE_COOKIES_ENV, "1"),
    ])
    .expect("valid full config");

    assert_eq!(
        config.bind_addr(),
        SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 9090)
    );
    assert_eq!(config.log_filter(), "atrium_server=debug,tower_http=info");
    assert_eq!(
        config.public_url().map(url::Url::as_str),
        Some("https://atrium.example.test/")
    );
    assert!(config.dev_insecure_cookies());
    assert!(!config.cookie_secure());
}

#[test]
fn config_boolean_cookie_flag_requires_explicit_recognized_value() {
    for (value, expected_insecure) in [
        ("0", false),
        ("false", false),
        ("1", true),
        ("true", true),
        ("TRUE", true),
    ] {
        let config = env_config(&[
            (
                DATABASE_URL_ENV,
                "postgres://atrium:atrium@localhost:5432/atrium_dev",
            ),
            (DEV_INSECURE_COOKIES_ENV, value),
        ])
        .expect("valid boolean value");
        assert_eq!(config.dev_insecure_cookies(), expected_insecure);
        assert_eq!(config.cookie_secure(), !expected_insecure);
    }

    let error = env_config(&[
        (
            DATABASE_URL_ENV,
            "postgres://atrium:atrium@localhost:5432/atrium_dev",
        ),
        (DEV_INSECURE_COOKIES_ENV, "maybe"),
    ])
    .expect_err("invalid boolean must fail closed");
    assert_eq!(error, ConfigError::InvalidBoolean(DEV_INSECURE_COOKIES_ENV));
    assert!(!error.to_string().contains("maybe"));
}

#[test]
fn config_loads_from_process_environment_without_logging_password() {
    let Ok(database_url) = std::env::var(DATABASE_URL_ENV) else {
        eprintln!(
            "SKIP config_loads_from_process_environment_without_logging_password: DATABASE_URL is not set"
        );
        return;
    };
    let config = ServerConfig::from_env().expect("process env config loads");
    assert_eq!(config.database_url(), database_url.trim());
    let debug = format!("{config:?}");
    let redacted = config.redacted_database_url();
    if let Ok(parsed) = url::Url::parse(database_url.trim())
        && let Some(password) = parsed.password()
    {
        // Passwords such as "atrium" may legitimately appear inside the database name or
        // username, so assert that the credential syntax itself is redacted rather than
        // searching for the password as an arbitrary substring.
        let credential_pair = format!(":{password}@");
        assert!(
            !debug.contains(&credential_pair),
            "debug output leaked credentials: {debug}"
        );
        assert!(!redacted.contains(&credential_pair));
        assert!(redacted.contains("***"));
    }
}

#[test]
fn config_debug_and_redacted_url_never_contain_database_password() {
    const SECRET: &str = "TEST_DbSecret_7f3a9c";
    let database_url =
        format!("postgres://atrium:{SECRET}@localhost:5432/atrium_test?sslmode=disable");
    let config = env_config(&[(DATABASE_URL_ENV, &database_url)]).expect("valid config");

    // The raw accessor is intentionally available for pool creation.
    assert_eq!(config.database_url(), database_url);

    let debug = format!("{config:?}");
    assert!(
        !debug.contains(SECRET),
        "debug output leaked password: {debug}"
    );
    assert!(debug.contains("***"));
    assert!(debug.contains("postgres://atrium:***@localhost:5432/atrium_test?sslmode=disable"));

    let redacted = config.redacted_database_url();
    assert!(!redacted.contains(SECRET));
    assert_eq!(
        redacted,
        "postgres://atrium:***@localhost:5432/atrium_test?sslmode=disable"
    );

    assert_eq!(
        redact_database_url("postgres://atrium@localhost:5432/atrium_test"),
        "postgres://atrium@localhost:5432/atrium_test"
    );
    assert_eq!(redact_database_url("TEST_not_a_url_secret"), "[REDACTED]");
}

#[test]
fn config_errors_do_not_echo_invalid_values_or_credentials() {
    const SECRET: &str = "TEST_InvalidSecret_1b2c";

    let missing = env_config(&[]).expect_err("missing DATABASE_URL fails");
    assert_eq!(missing, ConfigError::MissingDatabaseUrl);

    let bad_database = env_config(&[(DATABASE_URL_ENV, &format!("not-postgres-{SECRET}"))])
        .expect_err("invalid database URL fails");
    assert_eq!(bad_database, ConfigError::InvalidDatabaseUrl);
    assert!(!bad_database.to_string().contains(SECRET));

    let bad_bind = env_config(&[
        (
            DATABASE_URL_ENV,
            "postgres://atrium:atrium@localhost:5432/atrium_dev",
        ),
        (BIND_ENV, &format!("not-a-socket-{SECRET}")),
    ])
    .expect_err("invalid bind address fails");
    assert_eq!(bad_bind, ConfigError::InvalidBindAddress);
    assert!(!bad_bind.to_string().contains(SECRET));

    let bad_public_url = env_config(&[
        (
            DATABASE_URL_ENV,
            "postgres://atrium:atrium@localhost:5432/atrium_dev",
        ),
        (
            PUBLIC_URL_ENV,
            &format!("ftp://user:{SECRET}@example.test/"),
        ),
    ])
    .expect_err("invalid public URL fails");
    assert_eq!(bad_public_url, ConfigError::InvalidPublicUrl);
    assert!(!bad_public_url.to_string().contains(SECRET));
}
