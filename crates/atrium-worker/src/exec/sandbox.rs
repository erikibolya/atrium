//! Sandbox plan and launcher abstraction with the P2 direct-process implementation.
//!
//! ## Extension point for P4-02
//!
//! P2 implements [`DirectProcessSandbox`]: minimal allowlisted environment, confined canonical
//! cwd, bounded output, wall timeout and (on Unix) process-group containment. It is explicitly
//! **not** a filesystem or network security boundary.
//!
//! P4-02 bubblewrap/Docker adapters implement [`SandboxLauncher`] without changing callers:
//! `prepare(&SandboxPlan)` receives the fully resolved program, args, canonical cwd, sanitized
//! environment, timeout and output caps, and returns a [`LaunchSpec`] (for example a `bwrap` or
//! `docker run` invocation with read-only mounts and namespace/network flags). Callers keep using
//! [`crate::exec::CommandRunner`] and read [`SandboxLauncher::capabilities`] for registration.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;

use crate::exec::error::ExecError;
use crate::exec::output::OutputCaps;

/// Sandbox mode requested for a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxProfile {
    /// Direct process containment (P2; not a security boundary).
    #[default]
    Process,
    /// Bubblewrap sandbox (reserved for P4-02; rejected by the P2 direct launcher).
    Bubblewrap,
    /// Docker container sandbox (reserved for P4-02; rejected by the P2 direct launcher).
    Docker,
}

impl SandboxProfile {
    /// Stable wire/profile name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Process => "process",
            Self::Bubblewrap => "bubblewrap",
            Self::Docker => "docker",
        }
    }
}

impl fmt::Display for SandboxProfile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Immutable description of one command launch passed to a [`SandboxLauncher`].
///
/// `env` contains the complete sanitized child environment (including explicit secret-env values
/// needed by the launched runtime). `Debug` output never prints environment values.
#[derive(Clone, PartialEq, Eq)]
pub struct SandboxPlan {
    /// Requested sandbox profile.
    pub profile: SandboxProfile,
    /// Resolved executable path.
    pub program: String,
    /// Explicit argument vector (no shell interpretation unless the program is a shell).
    pub args: Vec<String>,
    /// Canonical, contained working directory.
    pub cwd: PathBuf,
    /// Complete sanitized child environment.
    pub env: BTreeMap<String, String>,
    /// Effective wall timeout.
    pub timeout: Duration,
    /// Effective output and streaming caps.
    pub output_caps: OutputCaps,
    /// Whether the runner should create a new process group for the child.
    pub process_group: bool,
    /// Environment keys whose values came from the explicit secret-env channel.
    pub secret_env_keys: Vec<String>,
}

impl fmt::Debug for SandboxPlan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let env_keys: Vec<&str> = self.env.keys().map(String::as_str).collect();
        formatter
            .debug_struct("SandboxPlan")
            .field("profile", &self.profile)
            .field("program", &self.program)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env_keys", &env_keys)
            .field("secret_env_keys", &self.secret_env_keys)
            .field("timeout", &self.timeout)
            .field("output_caps", &self.output_caps)
            .field("process_group", &self.process_group)
            .finish()
    }
}

/// Process invocation produced by a launcher and spawned by the runner.
///
/// `Debug` output never prints environment values.
#[derive(Clone, PartialEq, Eq)]
pub struct LaunchSpec {
    /// Executable to spawn (possibly a sandbox wrapper such as `bwrap` or `docker`).
    pub program: String,
    /// Argument vector for the executable.
    pub args: Vec<String>,
    /// Working directory for the spawned process.
    pub cwd: PathBuf,
    /// Complete child environment to pass after clearing the host environment.
    pub env: BTreeMap<String, String>,
    /// Whether to place the child in its own process group on Unix.
    pub process_group: bool,
}

impl fmt::Debug for LaunchSpec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let env_keys: Vec<&str> = self.env.keys().map(String::as_str).collect();
        formatter
            .debug_struct("LaunchSpec")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env_keys", &env_keys)
            .field("process_group", &self.process_group)
            .finish()
    }
}

/// Capability report for worker registration and diagnostics.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SandboxCapabilityReport {
    /// Launcher identifier (for example `direct_process`).
    pub launcher: String,
    /// Supported sandbox profiles in preference order.
    pub sandbox_modes: Vec<String>,
    /// True only when the launcher enforces filesystem isolation.
    pub filesystem_isolation: bool,
    /// True only when the launcher enforces network isolation.
    pub network_isolation: bool,
    /// True when child processes are placed in their own process group/session and killed as a
    /// group on timeout/cancellation/completion.
    pub process_group_containment: bool,
    /// True when the child starts from an allowlisted, non-inherited environment.
    pub environment_allowlist: bool,
    /// True when canonical path/cwd containment is enforced.
    pub path_containment: bool,
    /// True when stdout/stderr capture and streaming are byte-bounded.
    pub output_caps: bool,
    /// True when wall-clock timeouts terminate the process tree.
    pub timeout_enforcement: bool,
    /// True only when the mode is a real security boundary for untrusted code.
    pub security_boundary: bool,
}

/// Abstraction injected into the runner that turns a [`SandboxPlan`] into a spawned process spec.
pub trait SandboxLauncher: Send + Sync {
    /// Validates the plan and returns the concrete process invocation to spawn.
    ///
    /// # Errors
    ///
    /// Returns [`ExecError::UnsupportedSandbox`] when the requested profile is unsupported, or
    /// [`ExecError::SandboxUnavailable`] when the sandbox cannot be prepared.
    fn prepare(&self, plan: &SandboxPlan) -> Result<LaunchSpec, ExecError>;

    /// Reports launcher capabilities honestly for registration/diagnostics.
    fn capabilities(&self) -> SandboxCapabilityReport;
}

/// P2 direct-process launcher: process/env/path/output/time containment only.
///
/// On Unix the child is placed in its own process group by the runner and the whole group is
/// signalled/killed on timeout, cancellation and leader exit. On Windows the runner falls back to
/// direct-child termination (no process-group containment; Windows is not a worker target).
#[derive(Debug, Clone, Copy, Default)]
pub struct DirectProcessSandbox;

impl DirectProcessSandbox {
    /// Creates the direct-process launcher.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl SandboxLauncher for DirectProcessSandbox {
    fn prepare(&self, plan: &SandboxPlan) -> Result<LaunchSpec, ExecError> {
        match plan.profile {
            SandboxProfile::Process => Ok(LaunchSpec {
                program: plan.program.clone(),
                args: plan.args.clone(),
                cwd: plan.cwd.clone(),
                env: plan.env.clone(),
                process_group: cfg!(unix) && plan.process_group,
            }),
            other => Err(ExecError::UnsupportedSandbox(other.as_str().to_owned())),
        }
    }

    fn capabilities(&self) -> SandboxCapabilityReport {
        SandboxCapabilityReport {
            launcher: "direct_process".to_owned(),
            sandbox_modes: vec![SandboxProfile::Process.as_str().to_owned()],
            filesystem_isolation: false,
            network_isolation: false,
            process_group_containment: cfg!(unix),
            environment_allowlist: true,
            path_containment: true,
            output_caps: true,
            timeout_enforcement: true,
            security_boundary: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_plan(profile: SandboxProfile) -> SandboxPlan {
        let mut env = BTreeMap::new();
        env.insert("PATH".to_owned(), "/usr/bin".to_owned());
        env.insert("OPENAI_API_KEY".to_owned(), "TEST_SecretValue".to_owned());
        SandboxPlan {
            profile,
            program: "/bin/true".to_owned(),
            args: vec!["arg".to_owned()],
            cwd: PathBuf::from("/tmp"),
            env,
            timeout: Duration::from_secs(1),
            output_caps: OutputCaps::default(),
            process_group: true,
            secret_env_keys: vec!["OPENAI_API_KEY".to_owned()],
        }
    }

    #[test]
    fn direct_sandbox_prepares_process_profile_and_reports_capabilities() {
        let launcher = DirectProcessSandbox::new();
        let plan = sample_plan(SandboxProfile::Process);
        let launch = launcher.prepare(&plan).expect("prepare process");
        assert_eq!(launch.program, "/bin/true");
        assert_eq!(launch.args, ["arg"]);
        assert_eq!(launch.cwd, PathBuf::from("/tmp"));
        assert_eq!(launch.env, plan.env);
        assert_eq!(launch.process_group, cfg!(unix));

        let caps = launcher.capabilities();
        assert_eq!(caps.launcher, "direct_process");
        assert_eq!(caps.sandbox_modes, ["process"]);
        assert!(caps.environment_allowlist);
        assert!(caps.path_containment);
        assert!(caps.output_caps);
        assert!(caps.timeout_enforcement);
        assert!(!caps.security_boundary);
        assert!(!caps.filesystem_isolation);
        assert!(!caps.network_isolation);
        assert_eq!(caps.process_group_containment, cfg!(unix));
    }

    #[test]
    fn direct_sandbox_rejects_future_profiles_typed() {
        let launcher = DirectProcessSandbox::new();
        for profile in [SandboxProfile::Bubblewrap, SandboxProfile::Docker] {
            let error = launcher
                .prepare(&sample_plan(profile))
                .expect_err("future profile must be rejected");
            assert!(matches!(error, ExecError::UnsupportedSandbox(_)));
            assert!(error.is_infrastructure());
        }
    }

    #[test]
    fn plan_and_launch_debug_never_print_environment_secret_values() {
        let plan = sample_plan(SandboxProfile::Process);
        let debug = format!("{plan:?}");
        assert!(!debug.contains("TEST_SecretValue"));
        assert!(debug.contains("OPENAI_API_KEY"));
        assert!(debug.contains("env_keys"));
        let launch = DirectProcessSandbox::new()
            .prepare(&plan)
            .expect("prepare process");
        let debug = format!("{launch:?}");
        assert!(!debug.contains("TEST_SecretValue"));
    }
}
