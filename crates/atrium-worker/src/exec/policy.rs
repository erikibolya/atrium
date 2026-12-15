//! Execution policy: allowed roots, PATH allowlist, isolated run root and defaults.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::exec::env::EnvironmentPolicy;
use crate::exec::error::{EnvPolicyError, ExecError};
use crate::exec::output::OutputCaps;
use crate::exec::path::{canonical_existing_dir, is_under_any};

/// Default command timeout when a command spec does not set one (2 minutes).
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// Default grace period between graceful process-group termination and SIGKILL (2 seconds).
pub const DEFAULT_TERMINATION_GRACE: Duration = Duration::from_secs(2);

/// Validated execution policy shared by runs.
#[derive(Debug, Clone)]
pub struct ExecPolicy {
    pub(crate) allowed_roots: Vec<PathBuf>,
    pub(crate) path_dirs: Vec<PathBuf>,
    pub(crate) run_root: PathBuf,
    pub(crate) environment: EnvironmentPolicy,
    pub(crate) default_timeout: Duration,
    pub(crate) termination_grace: Duration,
    pub(crate) default_output_caps: OutputCaps,
    pub(crate) known_secrets: Vec<String>,
}

/// Builder for [`ExecPolicy`].
#[derive(Debug, Clone)]
pub struct ExecPolicyBuilder {
    allowed_roots: Vec<PathBuf>,
    path_dirs: Vec<PathBuf>,
    run_root: Option<PathBuf>,
    default_timeout: Duration,
    termination_grace: Duration,
    default_output_caps: OutputCaps,
    known_secrets: Vec<String>,
}

impl Default for ExecPolicyBuilder {
    fn default() -> Self {
        Self {
            allowed_roots: Vec::new(),
            path_dirs: Vec::new(),
            run_root: None,
            default_timeout: DEFAULT_COMMAND_TIMEOUT,
            termination_grace: DEFAULT_TERMINATION_GRACE,
            default_output_caps: OutputCaps::default(),
            known_secrets: Vec::new(),
        }
    }
}

impl ExecPolicy {
    /// Creates a policy from existing allowed roots, allowlisted tool dirs and a run root.
    ///
    /// # Errors
    ///
    /// Returns [`ExecError::InvalidPolicy`], [`ExecError::WorkingDirectoryEscape`] or an
    /// environment policy error when a root is missing, relative, invalid, or the run root (or an
    /// isolated temp directory) escapes the allowed roots through a symlink.
    pub fn new(
        allowed_roots: impl IntoIterator<Item = PathBuf>,
        path_dirs: impl IntoIterator<Item = PathBuf>,
        run_root: impl Into<PathBuf>,
    ) -> Result<Self, ExecError> {
        Self::builder()
            .allowed_roots(allowed_roots)
            .path_dirs(path_dirs)
            .run_root(run_root)
            .build()
    }

    /// Creates an empty policy builder.
    #[must_use]
    pub fn builder() -> ExecPolicyBuilder {
        ExecPolicyBuilder::default()
    }

    /// Returns the canonicalized allowed roots for working directories and temp paths.
    #[must_use]
    pub fn allowed_roots(&self) -> &[PathBuf] {
        &self.allowed_roots
    }

    /// Returns the canonicalized PATH allowlist directories.
    #[must_use]
    pub fn path_dirs(&self) -> &[PathBuf] {
        &self.path_dirs
    }

    /// Returns the canonical run root (base for isolated HOME/TMP/XDG/DOTNET dirs).
    #[must_use]
    pub fn run_root(&self) -> &Path {
        &self.run_root
    }

    /// Returns the default command timeout.
    #[must_use]
    pub const fn default_timeout(&self) -> Duration {
        self.default_timeout
    }

    /// Returns the grace period between SIGTERM and SIGKILL during timeout/cancellation cleanup.
    #[must_use]
    pub const fn termination_grace(&self) -> Duration {
        self.termination_grace
    }

    /// Returns the default output caps.
    #[must_use]
    pub fn default_output_caps(&self) -> &OutputCaps {
        &self.default_output_caps
    }

    /// Returns configured known secrets used for output redaction.
    #[must_use]
    pub fn known_secrets(&self) -> &[String] {
        &self.known_secrets
    }

    /// Returns the child environment policy.
    #[must_use]
    pub fn environment_policy(&self) -> &EnvironmentPolicy {
        &self.environment
    }
}

impl ExecPolicyBuilder {
    /// Adds one allowed root (worktree/temp containment base).
    #[must_use]
    pub fn allowed_root(mut self, path: impl Into<PathBuf>) -> Self {
        self.allowed_roots.push(path.into());
        self
    }

    /// Adds several allowed roots.
    #[must_use]
    pub fn allowed_roots<I, P>(mut self, paths: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        self.allowed_roots.extend(paths.into_iter().map(Into::into));
        self
    }

    /// Adds one allowlisted tool directory to PATH and executable resolution.
    #[must_use]
    pub fn path_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.path_dirs.push(path.into());
        self
    }

    /// Adds several allowlisted tool directories.
    #[must_use]
    pub fn path_dirs<I, P>(mut self, paths: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        self.path_dirs.extend(paths.into_iter().map(Into::into));
        self
    }

    /// Sets the run root under which isolated child HOME/TMP/XDG/DOTNET directories live.
    #[must_use]
    pub fn run_root(mut self, path: impl Into<PathBuf>) -> Self {
        self.run_root = Some(path.into());
        self
    }

    /// Overrides the default command timeout.
    #[must_use]
    pub const fn default_timeout(mut self, timeout: Duration) -> Self {
        self.default_timeout = timeout;
        self
    }

    /// Overrides the termination grace between SIGTERM and SIGKILL.
    #[must_use]
    pub const fn termination_grace(mut self, grace: Duration) -> Self {
        self.termination_grace = grace;
        self
    }

    /// Overrides default output caps.
    #[must_use]
    pub fn default_output_caps(mut self, caps: OutputCaps) -> Self {
        self.default_output_caps = caps;
        self
    }

    /// Adds a known secret value redacted from captured and streamed output.
    #[must_use]
    pub fn known_secret(mut self, secret: impl Into<String>) -> Self {
        self.known_secrets.push(secret.into());
        self
    }

    /// Validates and builds the policy.
    ///
    /// # Errors
    ///
    /// Returns a typed error when no allowed root is configured, a path is relative/missing, the
    /// run root is missing or escapes the allowed roots, output caps are invalid, or the isolated
    /// child environment layout cannot be prepared safely.
    pub fn build(self) -> Result<ExecPolicy, ExecError> {
        let mut allowed_roots = Vec::new();
        for root in &self.allowed_roots {
            let canonical = canonical_existing_dir(root, "allowed root")?;
            if !allowed_roots.contains(&canonical) {
                allowed_roots.push(canonical);
            }
        }
        if allowed_roots.is_empty() {
            return Err(ExecError::InvalidPolicy(
                "at least one allowed root is required".to_owned(),
            ));
        }
        let run_root_input = self.run_root.ok_or_else(|| {
            ExecError::InvalidPolicy("run root is required for isolated temp paths".to_owned())
        })?;
        let run_root = canonical_existing_dir(&run_root_input, "run root")?;
        if !is_under_any(&run_root, &allowed_roots) {
            return Err(ExecError::Environment(EnvPolicyError::PathEscape(run_root)));
        }
        self.default_output_caps
            .validate()
            .map_err(|reason| ExecError::InvalidPolicy(reason.to_owned()))?;
        if self.default_timeout.is_zero() {
            return Err(ExecError::InvalidPolicy(
                "default timeout must be greater than zero".to_owned(),
            ));
        }
        let environment = EnvironmentPolicy::new(self.path_dirs, &run_root)?;
        let path_dirs = environment.path_dirs().to_vec();
        Ok(ExecPolicy {
            allowed_roots,
            path_dirs,
            run_root,
            environment,
            default_timeout: self.default_timeout,
            termination_grace: self.termination_grace,
            default_output_caps: self.default_output_caps,
            known_secrets: self.known_secrets,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        let unique = format!(
            "atrium-p2-04-policy-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        );
        dir.push(unique);
        fs::create_dir_all(&dir).expect("create test root");
        dir
    }

    #[test]
    fn policy_canonicalizes_roots_and_rejects_escape_and_invalid_caps() {
        let root = unique_temp_dir("root");
        let allowed = root.join("allowed");
        let run_root = allowed.join("run");
        let outside = root.join("outside");
        fs::create_dir_all(&run_root).expect("create run root");
        fs::create_dir_all(&outside).expect("create outside");
        let tool_dir = if cfg!(windows) {
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32")
        } else {
            PathBuf::from("/bin")
        };

        let policy = ExecPolicy::builder()
            .allowed_root(&allowed)
            .path_dir(&tool_dir)
            .run_root(&run_root)
            .known_secret("TEST_KnownSecret")
            .build()
            .expect("policy");
        assert_eq!(policy.allowed_roots().len(), 1);
        assert!(policy.run_root().starts_with(&policy.allowed_roots()[0]));
        assert_eq!(policy.path_dirs().len(), 1);
        assert_eq!(policy.known_secrets(), ["TEST_KnownSecret"]);
        assert_eq!(policy.default_timeout(), DEFAULT_COMMAND_TIMEOUT);
        assert_eq!(policy.termination_grace(), DEFAULT_TERMINATION_GRACE);

        assert!(matches!(
            ExecPolicy::builder()
                .allowed_root(&allowed)
                .run_root(&outside)
                .build(),
            Err(ExecError::Environment(EnvPolicyError::PathEscape(_)))
        ));
        assert!(matches!(
            ExecPolicy::builder().build(),
            Err(ExecError::InvalidPolicy(_))
        ));
        assert!(matches!(
            ExecPolicy::builder()
                .allowed_root(&allowed)
                .run_root(&run_root)
                .default_output_caps(OutputCaps::per_stream(10).with_stream_chunk_bytes(0))
                .build(),
            Err(ExecError::InvalidPolicy(_))
        ));
        assert!(matches!(
            ExecPolicy::builder()
                .allowed_root(&allowed)
                .run_root(&run_root)
                .default_timeout(Duration::ZERO)
                .build(),
            Err(ExecError::InvalidPolicy(_))
        ));
        assert!(matches!(
            ExecPolicy::builder()
                .allowed_root(&allowed)
                .run_root(&run_root)
                .path_dir(relative_tool_dir())
                .build(),
            Err(ExecError::Environment(EnvPolicyError::InvalidPath(_)))
        ));
        let _ = fs::remove_dir_all(&root);
    }

    fn relative_tool_dir() -> PathBuf {
        PathBuf::from("relative-tools")
    }
}
