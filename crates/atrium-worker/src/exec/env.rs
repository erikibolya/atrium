//! Minimal explicit child environment, PATH allowlist and global-tool guards.
//!
//! The runner never inherits the host environment. Children receive only:
//!
//! - isolated `HOME`, `TMPDIR`/`TMP`/`TEMP`, `XDG_*`, `DOTNET_CLI_HOME` and `NuGet` cache paths
//!   under the configured run root (created and checked for symlink escapes);
//! - a `PATH` built exclusively from configured allowlisted tool directories;
//! - required non-mutating guards (`DOTNET_ADD_GLOBAL_TOOLS_TO_PATH=false`,
//!   `GIT_CONFIG_NOSYSTEM=1`, isolated `GIT_CONFIG_GLOBAL`, disabled git prompts and .NET
//!   telemetry/first-run writes);
//! - explicit safe additions validated by key/value policy;
//! - explicit secret additions supplied through the separate secret-env channel, whose values are
//!   registered with the output redactor.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use atrium_core::redaction::is_sensitive_field_name;

use crate::exec::error::EnvPolicyError;

/// Required guard: never modify host tool PATH for .NET global tools.
pub const DOTNET_ADD_GLOBAL_TOOLS_TO_PATH: &str = "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH";
/// Isolated `DOTNET_CLI_HOME` variable name.
pub const DOTNET_CLI_HOME: &str = "DOTNET_CLI_HOME";
/// Git guard disabling system git config.
pub const GIT_CONFIG_NOSYSTEM: &str = "GIT_CONFIG_NOSYSTEM";
/// Git guard isolating global config (points at the null device).
pub const GIT_CONFIG_GLOBAL: &str = "GIT_CONFIG_GLOBAL";

const MAX_KEY_BYTES: usize = 128;
const MAX_VALUE_BYTES: usize = 8192;
const MAX_SECRET_BYTES: usize = 65536;

const RESERVED_KEYS: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "TMPDIR",
    "TMP",
    "TEMP",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
    "DOTNET_CLI_HOME",
    "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH",
    "DOTNET_CLI_TELEMETRY_OPTOUT",
    "DOTNET_SKIP_FIRST_TIME_EXPERIENCE",
    "DOTNET_NOLOGO",
    "NUGET_PACKAGES",
    "GIT_CONFIG_NOSYSTEM",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_TERMINAL_PROMPT",
    "GIT_ASKPASS",
    "GIT_SSH_COMMAND",
    "GIT_SSH",
    "SSH_AUTH_SOCK",
    "SSH_AGENT_PID",
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "LD_AUDIT",
    "BASH_ENV",
    "ENV",
    "SHELLOPTS",
    "PROMPT_COMMAND",
    "NODE_OPTIONS",
    "PYTHONSTARTUP",
    "PYTHONPATH",
    "CARGO_INCREMENTAL",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
];

const RESERVED_PREFIXES: &[&str] = &[
    "SCCACHE_",
    "GIT_CONFIG_KEY_",
    "GIT_CONFIG_VALUE_",
    "DYLD_",
    "ATRIUM_",
    "DATABASE_",
];

const DISALLOWED_ENV_PREFIXES: &[&str] = &[
    "ATRIUM_",
    "DATABASE_",
    "AWS_",
    "AZURE_",
    "GCP_",
    "GOOGLE_",
    "OPENAI_",
    "ANTHROPIC_",
    "CLAUDE_",
    "GEMINI_",
    "VERTEX_",
    "GROQ_",
    "MISTRAL_",
    "COHERE_",
    "HUGGING",
    "HF_",
    "GITHUB_",
    "GH_",
    "GITLAB_",
    "SLACK_",
    "STRIPE_",
    "TWILIO_",
    "SENTRY_",
    "NPM_",
    "NODE_AUTH_",
    "DOCKER_",
    "KUBE",
    "VAULT_",
    "CLOUDFLARE_",
    "DIGITALOCEAN_",
    "LINODE_",
    "FIREBASE_",
    "SUPABASE_",
    "SENDGRID_",
    "MAILGUN_",
    "POSTMARK_",
    "RESEND_",
    "DATADOG_",
    "NEWRELIC_",
    "GRAFANA_",
    "OAUTH_",
    "JWT_",
    "SSH_",
    "GPG_",
    "PGP_",
    "PG",
    "REDIS_",
    "MONGO_",
    "MYSQL_",
    "SMTP_",
    "CONNECTION_",
    "CONN_",
    "NUGET_",
    "CARGO_",
    "RUSTFLAGS",
];

/// Isolated paths prepared under the configured run root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolatedPaths {
    /// Isolated home directory.
    pub home: PathBuf,
    /// Isolated temporary directory (`TMPDIR`/`TMP`/`TEMP`).
    pub tmp: PathBuf,
    /// Isolated XDG config directory.
    pub xdg_config: PathBuf,
    /// Isolated XDG cache directory.
    pub xdg_cache: PathBuf,
    /// Isolated XDG data directory.
    pub xdg_data: PathBuf,
    /// Isolated XDG state directory.
    pub xdg_state: PathBuf,
    /// Isolated XDG runtime directory.
    pub xdg_runtime: PathBuf,
    /// Isolated `DOTNET_CLI_HOME`.
    pub dotnet_home: PathBuf,
    /// Isolated `NuGet` package cache.
    pub nuget_packages: PathBuf,
}

/// Environment builder enforcing the allowlist and isolated directory layout.
#[derive(Debug, Clone)]
pub struct EnvironmentPolicy {
    path_dirs: Vec<PathBuf>,
    run_root: PathBuf,
    path_value: String,
}

impl EnvironmentPolicy {
    /// Creates an environment policy for canonical `path_dirs` and an existing `run_root`.
    ///
    /// # Errors
    ///
    /// Returns an [`EnvPolicyError`] when a path is relative, missing, not a directory, contains a
    /// PATH separator, or when the isolated layout under `run_root` escapes through a symlink.
    pub fn new(
        path_dirs: impl IntoIterator<Item = PathBuf>,
        run_root: impl AsRef<Path>,
    ) -> Result<Self, EnvPolicyError> {
        let mut canonical_dirs = Vec::new();
        for dir in path_dirs {
            if !dir.is_absolute() {
                return Err(EnvPolicyError::InvalidPath(format!(
                    "tool directory must be absolute: {}",
                    dir.display()
                )));
            }
            let canonical = fs::canonicalize(&dir).map_err(|error| {
                EnvPolicyError::InvalidPath(format!(
                    "tool directory is unavailable: {} ({error})",
                    dir.display()
                ))
            })?;
            if !canonical.is_dir() {
                return Err(EnvPolicyError::InvalidPath(format!(
                    "tool directory is not a directory: {}",
                    dir.display()
                )));
            }
            if !canonical_dirs.contains(&canonical) {
                canonical_dirs.push(canonical);
            }
        }
        let path_os = std::env::join_paths(canonical_dirs.iter()).map_err(|_| {
            EnvPolicyError::InvalidPath("tool directory cannot be joined into PATH".to_owned())
        })?;
        let path_value = path_os.into_string().map_err(|_| {
            EnvPolicyError::InvalidPath("tool directory path is not valid UTF-8".to_owned())
        })?;

        let run_root_input = run_root.as_ref();
        if !run_root_input.is_absolute() {
            return Err(EnvPolicyError::InvalidPath(
                "run root must be an absolute path".to_owned(),
            ));
        }
        let run_root = fs::canonicalize(run_root_input).map_err(|error| {
            EnvPolicyError::InvalidPath(format!(
                "run root is unavailable: {} ({error})",
                run_root_input.display()
            ))
        })?;
        if !run_root.is_dir() {
            return Err(EnvPolicyError::InvalidPath(format!(
                "run root is not a directory: {}",
                run_root_input.display()
            )));
        }
        let policy = Self {
            path_dirs: canonical_dirs,
            run_root,
            path_value,
        };
        policy.prepare_layout()?;
        Ok(policy)
    }

    /// Returns the canonicalized allowlisted tool directories in PATH order.
    #[must_use]
    pub fn path_dirs(&self) -> &[PathBuf] {
        &self.path_dirs
    }

    /// Returns the canonical preferred `PATH` value.
    #[must_use]
    pub fn path_value(&self) -> &str {
        &self.path_value
    }

    /// Returns the canonical run root.
    #[must_use]
    pub fn run_root(&self) -> &Path {
        &self.run_root
    }

    fn prepare_layout(&self) -> Result<IsolatedPaths, EnvPolicyError> {
        Ok(IsolatedPaths {
            home: self.prepare_dir("home")?,
            tmp: self.prepare_dir("tmp")?,
            xdg_config: self.prepare_dir("xdg/config")?,
            xdg_cache: self.prepare_dir("xdg/cache")?,
            xdg_data: self.prepare_dir("xdg/data")?,
            xdg_state: self.prepare_dir("xdg/state")?,
            xdg_runtime: self.prepare_dir("xdg/runtime")?,
            dotnet_home: self.prepare_dir("dotnet/home")?,
            nuget_packages: self.prepare_dir("cache/nuget")?,
        })
    }

    fn prepare_dir(&self, relative: &str) -> Result<PathBuf, EnvPolicyError> {
        let candidate = self.run_root.join(relative);
        fs::create_dir_all(&candidate)
            .map_err(|error| EnvPolicyError::Io(format!("{relative}: {error}")))?;
        let canonical = fs::canonicalize(&candidate)
            .map_err(|error| EnvPolicyError::Io(format!("{relative}: {error}")))?;
        if !canonical.starts_with(&self.run_root) {
            return Err(EnvPolicyError::PathEscape(canonical));
        }
        if !canonical.is_dir() {
            return Err(EnvPolicyError::InvalidPath(format!(
                "isolated path is not a directory: {relative}"
            )));
        }
        Ok(canonical)
    }

    /// Builds the complete child environment from base guards, isolated paths and explicit
    /// additions.
    ///
    /// `additions` contain secret-free values validated by [`validate_explicit_env`].
    /// `secret_additions` are explicit runtime credentials validated by [`validate_secret_env`];
    /// callers are responsible for registering their values with the output redactor (the command
    /// runner does this automatically).
    ///
    /// # Errors
    ///
    /// Returns an [`EnvPolicyError`] when an explicit key/value is rejected or an isolated
    /// directory escapes the run root through a symlink.
    pub fn build_env(
        &self,
        additions: &[(String, String)],
        secret_additions: &[(String, String)],
    ) -> Result<BTreeMap<String, String>, EnvPolicyError> {
        let paths = self.prepare_layout()?;
        let mut env = BTreeMap::new();
        let null_device = if cfg!(windows) { "NUL" } else { "/dev/null" };

        env.insert(
            DOTNET_ADD_GLOBAL_TOOLS_TO_PATH.to_owned(),
            "false".to_owned(),
        );
        env.insert(
            DOTNET_CLI_HOME.to_owned(),
            path_to_string(&paths.dotnet_home)?,
        );
        env.insert("DOTNET_CLI_TELEMETRY_OPTOUT".to_owned(), "1".to_owned());
        env.insert("DOTNET_NOLOGO".to_owned(), "1".to_owned());
        env.insert(
            "DOTNET_SKIP_FIRST_TIME_EXPERIENCE".to_owned(),
            "1".to_owned(),
        );
        env.insert(GIT_CONFIG_NOSYSTEM.to_owned(), "1".to_owned());
        env.insert(GIT_CONFIG_GLOBAL.to_owned(), null_device.to_owned());
        env.insert("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned());
        env.insert("HOME".to_owned(), path_to_string(&paths.home)?);
        env.insert(
            "NUGET_PACKAGES".to_owned(),
            path_to_string(&paths.nuget_packages)?,
        );
        env.insert("PATH".to_owned(), self.path_value.clone());
        let tmp = path_to_string(&paths.tmp)?;
        env.insert("TMPDIR".to_owned(), tmp.clone());
        env.insert("TMP".to_owned(), tmp.clone());
        env.insert("TEMP".to_owned(), tmp);
        env.insert(
            "XDG_CACHE_HOME".to_owned(),
            path_to_string(&paths.xdg_cache)?,
        );
        env.insert(
            "XDG_CONFIG_HOME".to_owned(),
            path_to_string(&paths.xdg_config)?,
        );
        env.insert("XDG_DATA_HOME".to_owned(), path_to_string(&paths.xdg_data)?);
        env.insert(
            "XDG_STATE_HOME".to_owned(),
            path_to_string(&paths.xdg_state)?,
        );
        env.insert(
            "XDG_RUNTIME_DIR".to_owned(),
            path_to_string(&paths.xdg_runtime)?,
        );
        if cfg!(windows) {
            env.insert("USERPROFILE".to_owned(), path_to_string(&paths.home)?);
            // A project/task/run prefix alone can consume most of MAX_PATH.
            // Cover Git subprocesses (worktree add) and verify commands without
            // modifying the checkout, the user's Git settings or the registry.
            env.insert("GIT_CONFIG_COUNT".to_owned(), "1".to_owned());
            env.insert("GIT_CONFIG_KEY_0".to_owned(), "core.longpaths".to_owned());
            env.insert("GIT_CONFIG_VALUE_0".to_owned(), "true".to_owned());
        }

        for (key, value) in additions {
            if matches!(
                key.as_str(),
                "XDG_CONFIG_HOME" | "XDG_CACHE_HOME" | "XDG_DATA_HOME" | "XDG_STATE_HOME"
            ) {
                // Per-run isolated directory overrides are accepted only for existing canonical
                // directories inside the configured run root.
                validate_value(key, value, MAX_VALUE_BYTES)?;
                let path = PathBuf::from(value);
                let canonical = fs::canonicalize(&path)
                    .map_err(|_| EnvPolicyError::InvalidValue { key: key.clone() })?;
                if !path.is_absolute()
                    || !canonical.starts_with(&self.run_root)
                    || !canonical.is_dir()
                {
                    return Err(EnvPolicyError::InvalidValue { key: key.clone() });
                }
                env.insert(key.clone(), path_to_string(&canonical)?);
                continue;
            }
            validate_explicit_env(key, value)?;
            env.insert(key.clone(), value.clone());
        }
        for (key, value) in secret_additions {
            validate_secret_env(key, value)?;
            env.insert(key.clone(), value.clone());
        }
        Ok(env)
    }
}

fn path_to_string(path: &Path) -> Result<String, EnvPolicyError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| EnvPolicyError::InvalidPath("isolated path is not valid UTF-8".to_owned()))
}

/// Validates the syntactic shape of an environment variable name.
///
/// Names must be non-empty ASCII uppercase identifiers (`A-Z`, `0-9`, `_`) and start with an
/// uppercase letter or underscore.
///
/// # Errors
///
/// Returns [`EnvPolicyError::InvalidKey`] when the name is empty, overlong or contains invalid
/// characters.
pub fn validate_env_key(key: &str) -> Result<(), EnvPolicyError> {
    if key.is_empty() || key.len() > MAX_KEY_BYTES {
        return Err(EnvPolicyError::InvalidKey(key.to_owned()));
    }
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return Err(EnvPolicyError::InvalidKey(key.to_owned()));
    };
    if !(first.is_ascii_uppercase() || first == '_') {
        return Err(EnvPolicyError::InvalidKey(key.to_owned()));
    }
    if !chars.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_') {
        return Err(EnvPolicyError::InvalidKey(key.to_owned()));
    }
    Ok(())
}

fn is_reserved_key(key: &str) -> bool {
    RESERVED_KEYS.contains(&key)
        || RESERVED_PREFIXES
            .iter()
            .any(|prefix| key.starts_with(prefix))
}

fn validate_value(key: &str, value: &str, max_bytes: usize) -> Result<(), EnvPolicyError> {
    if value.len() > max_bytes
        || value.contains('\0')
        || value.contains('\n')
        || value.contains('\r')
    {
        return Err(EnvPolicyError::InvalidValue {
            key: key.to_owned(),
        });
    }
    Ok(())
}

/// Validates an explicit secret-free environment addition.
///
/// # Errors
///
/// Rejects invalid/reserved keys, secret-like key names (`ATRIUM_*`, `DATABASE_*`, cloud/provider
/// credentials, tokens, passwords, API keys, auth headers), execution-injection variables and
/// values containing NUL/newline characters.
pub fn validate_explicit_env(key: &str, value: &str) -> Result<(), EnvPolicyError> {
    validate_env_key(key)?;
    if is_reserved_key(key) {
        return Err(EnvPolicyError::ReservedKey(key.to_owned()));
    }
    if is_disallowed_sensitive_key(key) {
        return Err(EnvPolicyError::DisallowedKey(key.to_owned()));
    }
    validate_value(key, value, MAX_VALUE_BYTES)
}

/// Validates an explicit secret-bearing runtime environment addition.
///
/// This dedicated channel is intended for provider/runtime credentials that the caller explicitly
/// passes and registers for output redaction. Platform secrets (`ATRIUM_*`, `DATABASE_*`) and
/// runner guard/path variables remain forbidden.
///
/// # Errors
///
/// Rejects invalid/reserved keys, platform secret names, empty/overlong values and values
/// containing NUL/newline characters.
pub fn validate_secret_env(key: &str, value: &str) -> Result<(), EnvPolicyError> {
    validate_env_key(key)?;
    if is_reserved_key(key) {
        return Err(EnvPolicyError::ReservedKey(key.to_owned()));
    }
    if key.starts_with("ATRIUM_") || key.starts_with("DATABASE_") {
        return Err(EnvPolicyError::DisallowedKey(key.to_owned()));
    }
    if value.is_empty() || value.len() > MAX_SECRET_BYTES {
        return Err(EnvPolicyError::InvalidValue {
            key: key.to_owned(),
        });
    }
    validate_value(key, value, MAX_SECRET_BYTES)
}

fn is_disallowed_sensitive_key(key: &str) -> bool {
    if is_sensitive_field_name(key) {
        return true;
    }
    DISALLOWED_ENV_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let unique = format!(
            "atrium-p2-04-env-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        );
        dir.push(unique);
        fs::create_dir_all(&dir).expect("create test root");
        dir
    }

    fn remove_dir(path: &Path) {
        let _ = fs::remove_dir_all(path);
    }

    #[test]
    fn env_key_validation_rejects_malformed_names() {
        for bad in ["", "lower", "1ABC", "A-B", "A B", "PATH\0", "ěŠČ"] {
            assert!(
                matches!(validate_env_key(bad), Err(EnvPolicyError::InvalidKey(_))),
                "expected invalid key for {bad:?}"
            );
        }
        for good in ["SAFE_FLAG", "_PRIVATE_TEST", "A1_B2", "LC_ALL"] {
            assert!(validate_env_key(good).is_ok(), "expected valid key {good}");
        }
    }

    #[test]
    fn explicit_env_rejects_platform_secrets_and_dangerous_keys() {
        for key in [
            "ATRIUM_SENTINEL",
            "ATRIUM_WORKER_TOKEN",
            "DATABASE_URL",
            "DATABASE_PASSWORD",
            "CARGO_INCREMENTAL",
            "RUSTC_WRAPPER",
            "SCCACHE_DIR",
            "SCCACHE_CACHE_SIZE",
            "SCCACHE_SERVER_UDS",
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_ACCESS_KEY_ID",
            "GITHUB_TOKEN",
            "GH_TOKEN",
            "GIT_CONFIG_NOSYSTEM",
            "PATH",
            "HOME",
            "TMPDIR",
            "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH",
            "DOTNET_CLI_HOME",
            "LD_PRELOAD",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG_KEY_0",
            "GIT_CONFIG_VALUE_0",
            "GIT_ASKPASS",
            "BASH_ENV",
            "SSH_AUTH_SOCK",
        ] {
            let error = validate_explicit_env(key, "value").expect_err(key);
            assert!(
                matches!(
                    error,
                    EnvPolicyError::ReservedKey(_) | EnvPolicyError::DisallowedKey(_)
                ),
                "unexpected error for {key}: {error:?}"
            );
        }
        assert!(validate_explicit_env("EXPLICIT_FLAG", "safe-value").is_ok());
        assert!(validate_explicit_env("LC_ALL", "C.UTF-8").is_ok());
        assert!(validate_explicit_env("GIT_AUTHOR_NAME", "Atrium Worker").is_ok());
        assert!(validate_explicit_env("GIT_AUTHOR_EMAIL", "worker@example.test").is_ok());
        assert!(matches!(
            validate_explicit_env("EXPLICIT_FLAG", "bad\nvalue"),
            Err(EnvPolicyError::InvalidValue { .. })
        ));
        assert!(matches!(
            validate_explicit_env("EXPLICIT_FLAG", "bad\0value"),
            Err(EnvPolicyError::InvalidValue { .. })
        ));
    }

    #[test]
    fn secret_env_allows_provider_credentials_but_not_platform_secrets() {
        assert!(validate_secret_env("OPENAI_API_KEY", "TEST_ProviderKey_123").is_ok());
        assert!(validate_secret_env("CUSTOM_RUNTIME_CREDENTIAL", "TEST_Custom_123").is_ok());
        for key in [
            "ATRIUM_SENTINEL",
            "DATABASE_URL",
            "PATH",
            "HOME",
            "GIT_CONFIG_NOSYSTEM",
            "GIT_CONFIG_COUNT",
            "RUSTC_WRAPPER",
            "SCCACHE_SERVER_PORT",
            "GIT_CONFIG_PARAMETERS",
        ] {
            assert!(
                validate_secret_env(key, "TEST_Value").is_err(),
                "expected rejected secret key {key}"
            );
        }
        assert!(validate_secret_env("OPENAI_API_KEY", "").is_err());
        assert!(validate_secret_env("OPENAI_API_KEY", "line\nbreak").is_err());
    }

    #[test]
    fn environment_builder_sets_guards_and_isolated_paths_under_run_root() {
        let root = unique_temp_dir("root");
        let run_root = root.join("run");
        fs::create_dir_all(&run_root).expect("create run root");
        let canonical_run_root = fs::canonicalize(&run_root).expect("canonical run root");
        let tool_dir = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32")
        } else {
            PathBuf::from("/bin")
        };
        let policy =
            EnvironmentPolicy::new([tool_dir.clone()], &run_root).expect("environment policy");
        assert_eq!(policy.run_root(), canonical_run_root.as_path());
        assert_eq!(policy.path_dirs().len(), 1);

        let env = policy
            .build_env(
                &[("EXPLICIT_FLAG".to_owned(), "explicit-value".to_owned())],
                &[(
                    "OPENAI_API_KEY".to_owned(),
                    "TEST_ProviderKey_123".to_owned(),
                )],
            )
            .expect("build env");
        assert_eq!(
            env.get(DOTNET_ADD_GLOBAL_TOOLS_TO_PATH).map(String::as_str),
            Some("false")
        );
        assert_eq!(env.get(GIT_CONFIG_NOSYSTEM).map(String::as_str), Some("1"));
        assert_eq!(
            env.get(GIT_CONFIG_GLOBAL).map(String::as_str),
            Some(if cfg!(windows) { "NUL" } else { "/dev/null" })
        );
        assert_eq!(
            env.get("GIT_TERMINAL_PROMPT").map(String::as_str),
            Some("0")
        );
        if cfg!(windows) {
            assert_eq!(env["GIT_CONFIG_COUNT"], "1");
            assert_eq!(env["GIT_CONFIG_KEY_0"], "core.longpaths");
            assert_eq!(env["GIT_CONFIG_VALUE_0"], "true");
        } else {
            assert!(!env.contains_key("GIT_CONFIG_COUNT"));
        }
        assert_eq!(
            env.get("EXPLICIT_FLAG").map(String::as_str),
            Some("explicit-value")
        );
        assert_eq!(
            env.get("OPENAI_API_KEY").map(String::as_str),
            Some("TEST_ProviderKey_123")
        );
        assert_eq!(
            env.get("PATH").map(String::as_str),
            Some(policy.path_value())
        );
        for (label, key) in [
            ("HOME", "HOME"),
            ("TMPDIR", "TMPDIR"),
            ("TMP", "TMP"),
            ("TEMP", "TEMP"),
            ("XDG_CONFIG_HOME", "XDG_CONFIG_HOME"),
            ("XDG_CACHE_HOME", "XDG_CACHE_HOME"),
            ("XDG_DATA_HOME", "XDG_DATA_HOME"),
            ("DOTNET_CLI_HOME", "DOTNET_CLI_HOME"),
            ("NUGET_PACKAGES", "NUGET_PACKAGES"),
        ] {
            let value = PathBuf::from(env.get(key).unwrap_or_else(|| panic!("missing {label}")));
            assert!(
                value.starts_with(&canonical_run_root),
                "{key} not under run root: {}",
                value.display()
            );
            assert!(
                value.is_dir(),
                "{key} directory missing: {}",
                value.display()
            );
        }
        assert_ne!(env.get("HOME"), env.get("TMPDIR"));
        assert!(!env.keys().any(|key| key.starts_with("ATRIUM_")));
        assert!(!env.contains_key("DATABASE_URL"));
        remove_dir(&root);
    }

    #[test]
    fn xdg_overrides_require_existing_directories_inside_run_root() {
        let root = unique_temp_dir("xdg-override");
        let run_root = root.join("run");
        let inside = run_root.join("opencode").join("data");
        let outside = root.join("outside");
        fs::create_dir_all(&inside).expect("inside dir");
        fs::create_dir_all(&outside).expect("outside dir");
        let tool_dir = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32")
        } else {
            PathBuf::from("/bin")
        };
        let policy = EnvironmentPolicy::new([tool_dir], &run_root).expect("environment policy");
        let env = policy
            .build_env(
                &[(
                    "XDG_DATA_HOME".to_owned(),
                    inside.to_string_lossy().into_owned(),
                )],
                &[],
            )
            .expect("valid XDG override");
        assert_eq!(
            PathBuf::from(env.get("XDG_DATA_HOME").expect("XDG_DATA_HOME")),
            fs::canonicalize(&inside).expect("canonical inside")
        );
        assert!(matches!(
            policy.build_env(
                &[(
                    "XDG_DATA_HOME".to_owned(),
                    outside.to_string_lossy().into_owned(),
                )],
                &[],
            ),
            Err(EnvPolicyError::InvalidValue { .. })
        ));
        assert!(matches!(
            policy.build_env(&[("XDG_STATE_HOME".to_owned(), "relative".to_owned())], &[],),
            Err(EnvPolicyError::InvalidValue { .. })
        ));
        remove_dir(&root);
    }

    #[test]
    fn environment_builder_rejects_relative_and_invalid_tool_paths() {
        let root = unique_temp_dir("paths");
        let run_root = root.join("run");
        fs::create_dir_all(&run_root).expect("create run root");
        assert!(matches!(
            EnvironmentPolicy::new([PathBuf::from("relative/bin")], &run_root),
            Err(EnvPolicyError::InvalidPath(_))
        ));
        assert!(matches!(
            EnvironmentPolicy::new([root.join("missing")], &run_root),
            Err(EnvPolicyError::InvalidPath(_))
        ));
        let file = root.join("not-a-dir");
        fs::write(&file, b"x").expect("write file");
        assert!(matches!(
            EnvironmentPolicy::new([file], &run_root),
            Err(EnvPolicyError::InvalidPath(_))
        ));
        assert!(matches!(
            EnvironmentPolicy::new(Vec::<PathBuf>::new(), run_root.join("missing-run")),
            Err(EnvPolicyError::InvalidPath(_))
        ));
        remove_dir(&root);
    }

    #[cfg(unix)]
    #[test]
    fn environment_builder_rejects_isolated_dir_symlink_escape() {
        let root = unique_temp_dir("symlink");
        let run_root = root.join("run");
        let outside = root.join("outside");
        fs::create_dir_all(&run_root).expect("create run root");
        fs::create_dir_all(&outside).expect("create outside");
        std::os::unix::fs::symlink(&outside, run_root.join("home")).expect("create symlink");
        let error = EnvironmentPolicy::new(Vec::<PathBuf>::new(), &run_root)
            .expect_err("symlink escape must fail");
        assert!(matches!(error, EnvPolicyError::PathEscape(_)));
        remove_dir(&root);
    }
}
