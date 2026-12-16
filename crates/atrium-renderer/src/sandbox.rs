//! Renderer sandbox plan and launcher for bubblewrap, Docker and process fallback modes.
//!
//! # Security model
//!
//! - **bubblewrap** (default Linux/WSL): unshares user/pid/net/mount/ipc/uts namespaces,
//!   `--die-with-parent --new-session`, clears the environment, mounts the sanitized source
//!   snapshot read-only, provides a fresh writable output directory and isolated HOME/TMP/cache,
//!   applies RLIMIT-style shell limits (CPU, address space, file size, open files) and kills the
//!   whole process group on timeout/cancel.
//! - **Docker** (alternative): non-root user, `--network none`, `--read-only`, tmpfs `/tmp`,
//!   `--cap-drop ALL`, `no-new-privileges`, cgroup memory/CPU/pids limits, read-only source and
//!   writable output mounts only, no Docker socket inside the container.
//! - **process** (dev/Windows fallback): isolated working directory, allowlisted minimal
//!   environment, read-only snapshot permissions, bounded output, wall timeout and process-tree
//!   kill. It is explicitly **not** a security boundary and must only be used for trusted local
//!   development; multi-tenant/untrusted projects require bubblewrap or Docker.
//!
//! Capability detection is honest: unavailable bubblewrap user namespaces or a stopped Docker
//! daemon produce typed `sandbox_unavailable` errors instead of silently falling back to process
//! mode. The orchestrator never silently downgrades a configured security boundary.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use atrium_contracts::renderer::{
    RenderLimits, RenderMountAccess, RenderMountKind, RenderNetworkPolicy, RenderRequest,
    RendererSandboxLimits, RendererSandboxMode, RendererSandboxMount, RendererSandboxPlan,
};
use atrium_contracts::validation::Validate as _;
use atrium_core::renderer::RendererErrorKind;

use crate::workspace::RenderWorkspace;

/// Environment variable selecting the sandbox mode (`bubblewrap`, `docker`, `process`).
pub const SANDBOX_MODE_ENV: &str = "ATRIUM_RENDERER_SANDBOX_MODE";
/// Environment variable overriding the bubblewrap executable path.
pub const BWRAP_BIN_ENV: &str = "ATRIUM_RENDERER_BWRAP_BIN";
/// Environment variable overriding the Docker CLI executable path.
pub const DOCKER_BIN_ENV: &str = "ATRIUM_RENDERER_DOCKER_BIN";
/// Environment variable selecting the Docker sandbox image (required for Docker mode).
pub const DOCKER_IMAGE_ENV: &str = "ATRIUM_RENDERER_DOCKER_IMAGE";
/// Environment variable selecting network policy (`disabled` | `isolated_loopback`).
pub const NETWORK_POLICY_ENV: &str = "ATRIUM_RENDERER_NETWORK_POLICY";

/// Default bubblewrap executable name.
pub const DEFAULT_BWRAP_BIN: &str = "bwrap";
/// Default Docker CLI executable name.
pub const DEFAULT_DOCKER_BIN: &str = "docker";
/// Default Docker sandbox image placeholder (must be provisioned explicitly).
pub const DEFAULT_DOCKER_IMAGE: &str = "atrium-renderer-sandbox:latest";
/// Default capability probe timeout.
pub const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Sandbox configuration for renderer launches.
#[derive(Debug, Clone)]
pub struct SandboxConfig {
    /// Selected sandbox mode.
    pub mode: RendererSandboxMode,
    /// Bubblewrap executable path/name.
    pub bwrap_bin: PathBuf,
    /// Docker CLI executable path/name.
    pub docker_bin: PathBuf,
    /// Docker sandbox image reference.
    pub docker_image: String,
    /// Project-local/read-only toolchain roots bound into the sandbox.
    pub toolchain_paths: Vec<PathBuf>,
    /// Project-local cache directories (read-only mounts when present).
    pub cache_paths: Vec<PathBuf>,
    /// Network policy inside the sandbox.
    pub network: RenderNetworkPolicy,
    /// Capability probe timeout.
    pub probe_timeout: Duration,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            mode: if cfg!(unix) {
                RendererSandboxMode::Bubblewrap
            } else {
                RendererSandboxMode::Process
            },
            bwrap_bin: PathBuf::from(DEFAULT_BWRAP_BIN),
            docker_bin: PathBuf::from(DEFAULT_DOCKER_BIN),
            docker_image: DEFAULT_DOCKER_IMAGE.to_owned(),
            toolchain_paths: Vec::new(),
            cache_paths: Vec::new(),
            network: RenderNetworkPolicy::Disabled,
            probe_timeout: DEFAULT_PROBE_TIMEOUT,
        }
    }
}

/// Loads sandbox configuration from an explicit environment lookup (no hidden host env).
///
/// # Errors
///
/// Returns a fixed configuration error message for malformed values or unknown modes.
pub fn sandbox_config_from_lookup<F>(
    lookup: F,
    toolchain_paths: Vec<PathBuf>,
) -> Result<SandboxConfig, String>
where
    F: Fn(&str) -> Option<String>,
{
    let mut config = SandboxConfig {
        toolchain_paths,
        ..SandboxConfig::default()
    };
    if let Some(raw) = lookup(SANDBOX_MODE_ENV)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
    {
        config.mode = match raw.as_str() {
            "bubblewrap" => RendererSandboxMode::Bubblewrap,
            "docker" => RendererSandboxMode::Docker,
            "process" => RendererSandboxMode::Process,
            _ => {
                return Err(format!(
                    "{SANDBOX_MODE_ENV} must be bubblewrap, docker or process"
                ));
            }
        };
    }
    if let Some(value) = lookup(BWRAP_BIN_ENV)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        config.bwrap_bin = PathBuf::from(value);
    }
    if let Some(value) = lookup(DOCKER_BIN_ENV)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        config.docker_bin = PathBuf::from(value);
    }
    if let Some(value) = lookup(DOCKER_IMAGE_ENV)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        config.docker_image = value;
    }
    if let Some(raw) = lookup(NETWORK_POLICY_ENV)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
    {
        config.network = match raw.as_str() {
            "disabled" => RenderNetworkPolicy::Disabled,
            "isolated_loopback" => RenderNetworkPolicy::IsolatedLoopback,
            _ => {
                return Err(format!(
                    "{NETWORK_POLICY_ENV} must be disabled or isolated_loopback"
                ));
            }
        };
    }
    Ok(config)
}

/// Launch failure with a renderer error code and fixed message (no host paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxError {
    /// Renderer error kind.
    pub kind: RendererErrorKind,
    /// Fixed safe message.
    pub message: String,
}

impl SandboxError {
    fn new(kind: RendererErrorKind, message: &str) -> Self {
        Self {
            kind,
            message: message.to_owned(),
        }
    }
}

/// Concrete process invocation prepared by the sandbox launcher.
#[derive(Debug, Clone)]
pub struct SandboxLaunch {
    /// Executable to spawn (adapter itself, `bwrap`, or `docker`).
    pub program: String,
    /// Argument vector.
    pub args: Vec<String>,
    /// Working directory for the spawned launcher process.
    pub cwd: PathBuf,
    /// Complete environment for the spawned launcher process (never contains secrets).
    pub env: BTreeMap<String, String>,
    /// Declarative DTO plan (validated).
    pub plan: RendererSandboxPlan,
    /// True only for bubblewrap/Docker.
    pub security_boundary: bool,
    /// True for process mode.
    pub dev_only: bool,
}

/// Capability probe result for one sandbox mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxModeProbe {
    /// True when the mode can actually launch on this host.
    pub available: bool,
    /// Detected tool version when available.
    pub version: Option<String>,
    /// Short reason when unavailable.
    pub reason: Option<String>,
}

/// Honest sandbox capability report for registration/diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxCapabilities {
    /// Bubblewrap availability.
    pub bubblewrap: SandboxModeProbe,
    /// Docker availability.
    pub docker: SandboxModeProbe,
    /// Process fallback is always compilable/runnable but never a security boundary.
    pub process: SandboxModeProbe,
}

impl SandboxCapabilities {
    /// Returns supported worker-protocol sandbox mode names for registration.
    #[must_use]
    pub fn available_mode_names(&self) -> Vec<&'static str> {
        let mut modes = Vec::new();
        if self.bubblewrap.available {
            modes.push("bubblewrap");
        }
        if self.docker.available {
            modes.push("docker");
        }
        // Process is always available as the dev-only fallback.
        modes.push("process");
        modes
    }
}

/// Probes bubblewrap/Docker/process capabilities honestly (bounded commands, no host secrets).
#[must_use]
pub fn probe_sandbox_capabilities(config: &SandboxConfig) -> SandboxCapabilities {
    let process = SandboxModeProbe {
        available: true,
        version: None,
        reason: if cfg!(windows) {
            Some("process mode is a dev/Windows fallback and not a security boundary".to_owned())
        } else {
            Some("process mode is dev-only and not a security boundary".to_owned())
        },
    };
    let bubblewrap = if cfg!(unix) {
        probe_bubblewrap(config)
    } else {
        SandboxModeProbe {
            available: false,
            version: None,
            reason: Some("bubblewrap is only supported on Linux/WSL".to_owned()),
        }
    };
    let docker = probe_docker(config);
    SandboxCapabilities {
        bubblewrap,
        docker,
        process,
    }
}

fn probe_bubblewrap(config: &SandboxConfig) -> SandboxModeProbe {
    let env = probe_env();
    let Some((success, stdout, _stderr)) = run_probe(
        &config.bwrap_bin,
        &["--version"],
        &env,
        config.probe_timeout,
    ) else {
        return SandboxModeProbe {
            available: false,
            version: None,
            reason: Some("bubblewrap executable is unavailable".to_owned()),
        };
    };
    if !success {
        return SandboxModeProbe {
            available: false,
            version: None,
            reason: Some("bubblewrap --version failed".to_owned()),
        };
    }
    let version = String::from_utf8_lossy(&stdout)
        .split_whitespace()
        .next_back()
        .map(str::to_owned);
    // Probe unprivileged user namespace creation with a minimal read-only rootfs mapping.
    let probe_args = [
        "--unshare-user",
        "--unshare-net",
        "--die-with-parent",
        "--ro-bind",
        "/",
        "/",
        "--",
        "/bin/true",
    ];
    let probe = run_probe(&config.bwrap_bin, &probe_args, &env, config.probe_timeout);
    match probe {
        Some((true, _, _)) => SandboxModeProbe {
            available: true,
            version,
            reason: None,
        },
        Some((false, _, _)) => SandboxModeProbe {
            available: false,
            version,
            reason: Some(
                "bubblewrap user namespaces are not permitted in this environment".to_owned(),
            ),
        },
        None => SandboxModeProbe {
            available: false,
            version,
            reason: Some("bubblewrap probe could not start".to_owned()),
        },
    }
}

fn probe_docker(config: &SandboxConfig) -> SandboxModeProbe {
    let env = probe_env();
    let Some((success, stdout, _stderr)) = run_probe(
        &config.docker_bin,
        &["version", "--format", "{{.Server.Version}}"],
        &env,
        config.probe_timeout,
    ) else {
        return SandboxModeProbe {
            available: false,
            version: None,
            reason: Some("docker CLI is unavailable".to_owned()),
        };
    };
    if !success {
        return SandboxModeProbe {
            available: false,
            version: None,
            reason: Some("docker daemon is unavailable".to_owned()),
        };
    }
    let version = String::from_utf8_lossy(&stdout).trim().to_owned();
    SandboxModeProbe {
        available: true,
        version: if version.is_empty() {
            None
        } else {
            Some(version)
        },
        reason: None,
    }
}

fn probe_env() -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert(
        "PATH".to_owned(),
        if cfg!(windows) {
            "C:\\Windows\\System32".to_owned()
        } else {
            "/usr/bin:/bin".to_owned()
        },
    );
    env.insert("HOME".to_owned(), "/nonexistent-atrium-probe".to_owned());
    env.insert(
        "TMPDIR".to_owned(),
        "/nonexistent-atrium-probe-tmp".to_owned(),
    );
    env
}

fn run_probe(
    program: &Path,
    args: &[&str],
    env: &BTreeMap<String, String>,
    timeout: Duration,
) -> Option<(bool, Vec<u8>, Vec<u8>)> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut stdout = Vec::new();
                let mut stderr = Vec::new();
                if let Some(pipe) = child.stdout.take() {
                    use std::io::Read as _;
                    let _ = pipe.take(64 * 1024).read_to_end(&mut stdout);
                }
                if let Some(pipe) = child.stderr.take() {
                    use std::io::Read as _;
                    let _ = pipe.take(64 * 1024).read_to_end(&mut stderr);
                }
                return Some((status.success(), stdout, stderr));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Some((false, Vec::new(), Vec::new()));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn default_adapter_env(
    workspace: &RenderWorkspace,
    adapter_parent: &Path,
    toolchain_paths: &[PathBuf],
    bubblewrap_paths: bool,
) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    let home = if bubblewrap_paths {
        "/work/home".to_owned()
    } else {
        workspace.home_dir().to_string_lossy().into_owned()
    };
    let tmp = if bubblewrap_paths {
        "/work/tmp".to_owned()
    } else {
        workspace.tmp_dir().to_string_lossy().into_owned()
    };
    let xdg = if bubblewrap_paths {
        "/work/xdg".to_owned()
    } else {
        workspace.xdg_dir().to_string_lossy().into_owned()
    };
    let cache = if bubblewrap_paths {
        "/work/cache".to_owned()
    } else {
        workspace.cache_dir().to_string_lossy().into_owned()
    };
    let mut path_parts = Vec::new();
    if bubblewrap_paths {
        path_parts.push("/opt/adapter".to_owned());
        for index in 0..toolchain_paths.len() {
            path_parts.push(format!("/opt/toolchains/{index}"));
        }
        path_parts.push("/usr/bin".to_owned());
        path_parts.push("/usr/sbin".to_owned());
        path_parts.push("/bin".to_owned());
        path_parts.push("/sbin".to_owned());
    } else {
        path_parts.push(adapter_parent.to_string_lossy().into_owned());
        for path in toolchain_paths {
            path_parts.push(path.to_string_lossy().into_owned());
        }
    }
    let path_separator = if cfg!(windows) { ';' } else { ':' };
    env.insert(
        "PATH".to_owned(),
        path_parts.join(&path_separator.to_string()),
    );
    env.insert("HOME".to_owned(), home.clone());
    env.insert("TMPDIR".to_owned(), tmp.clone());
    env.insert("TMP".to_owned(), tmp.clone());
    env.insert("TEMP".to_owned(), tmp);
    env.insert("XDG_CONFIG_HOME".to_owned(), format!("{xdg}/config"));
    env.insert("XDG_CACHE_HOME".to_owned(), format!("{xdg}/cache"));
    env.insert("XDG_DATA_HOME".to_owned(), format!("{xdg}/data"));
    env.insert("XDG_RUNTIME_DIR".to_owned(), format!("{xdg}/runtime"));
    env.insert("DOTNET_CLI_HOME".to_owned(), format!("{home}/dotnet"));
    env.insert("NUGET_PACKAGES".to_owned(), format!("{cache}/nuget"));
    env.insert(
        "DOTNET_ADD_GLOBAL_TOOLS_TO_PATH".to_owned(),
        "false".to_owned(),
    );
    env.insert("DOTNET_CLI_TELEMETRY_OPTOUT".to_owned(), "1".to_owned());
    env.insert("DOTNET_NOLOGO".to_owned(), "1".to_owned());
    env.insert(
        "DOTNET_SKIP_FIRST_TIME_EXPERIENCE".to_owned(),
        "1".to_owned(),
    );
    env.insert("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned());
    env.insert(
        "GIT_CONFIG_GLOBAL".to_owned(),
        if bubblewrap_paths {
            "/dev/null".to_owned()
        } else if cfg!(windows) {
            "NUL".to_owned()
        } else {
            "/dev/null".to_owned()
        },
    );
    env.insert("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned());
    env.insert("NO_COLOR".to_owned(), "1".to_owned());
    env.insert("LANG".to_owned(), "C.UTF-8".to_owned());
    if cfg!(windows) && !bubblewrap_paths {
        for key in ["SystemRoot", "WINDIR"] {
            if let Ok(value) = std::env::var(key) {
                env.insert(key.to_owned(), value);
            }
        }
    }
    env
}

fn ensure_scratch_dirs(workspace: &RenderWorkspace) -> Result<(), SandboxError> {
    for path in [
        workspace.home_dir().join("dotnet"),
        workspace.cache_dir().join("nuget"),
        workspace.xdg_dir().join("config"),
        workspace.xdg_dir().join("cache"),
        workspace.xdg_dir().join("data"),
        workspace.xdg_dir().join("runtime"),
        workspace.xdg_dir().join("docker"),
    ] {
        fs::create_dir_all(&path).map_err(|_| {
            SandboxError::new(
                RendererErrorKind::SandboxStartFailed,
                "Failed to prepare isolated sandbox scratch directories.",
            )
        })?;
    }
    Ok(())
}

fn logical_mounts(
    workspace: &RenderWorkspace,
    toolchain_paths: &[PathBuf],
    cache_paths: &[PathBuf],
) -> Vec<RendererSandboxMount> {
    let mut mounts = vec![
        RendererSandboxMount {
            kind: RenderMountKind::Source,
            source: "source-snapshot".to_owned(),
            target: "/work/source".to_owned(),
            access: RenderMountAccess::ReadOnly,
        },
        RendererSandboxMount {
            kind: RenderMountKind::Output,
            source: "fresh-output".to_owned(),
            target: "/work/out".to_owned(),
            access: RenderMountAccess::ReadWrite,
        },
        RendererSandboxMount {
            kind: RenderMountKind::Home,
            source: workspace
                .home_dir()
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("home")
                .to_owned(),
            target: "/work/home".to_owned(),
            access: RenderMountAccess::ReadWrite,
        },
        RendererSandboxMount {
            kind: RenderMountKind::Temp,
            source: "tmp".to_owned(),
            target: "/work/tmp".to_owned(),
            access: RenderMountAccess::ReadWrite,
        },
    ];
    if workspace.cache_dir().is_dir() || !cache_paths.is_empty() {
        mounts.push(RendererSandboxMount {
            kind: RenderMountKind::Cache,
            source: "cache-scratch".to_owned(),
            target: "/work/cache".to_owned(),
            access: RenderMountAccess::ReadWrite,
        });
    }
    for (index, _) in toolchain_paths.iter().enumerate() {
        mounts.push(RendererSandboxMount {
            kind: RenderMountKind::Toolchain,
            source: "project-toolchain".to_owned(),
            target: format!("/opt/toolchains/{index}"),
            access: RenderMountAccess::ReadOnly,
        });
    }
    for (index, _) in cache_paths.iter().enumerate() {
        mounts.push(RendererSandboxMount {
            kind: RenderMountKind::Cache,
            source: "project-cache".to_owned(),
            target: format!("/opt/caches/{index}"),
            access: RenderMountAccess::ReadOnly,
        });
    }
    mounts
}

/// Builds a validated launch plan for the configured sandbox mode.
///
/// # Errors
///
/// Returns typed `sandbox_unavailable` / `sandbox_start_failed` errors when the selected security
/// boundary is unavailable; never silently downgrades bubblewrap/Docker to process mode.
#[allow(clippy::too_many_lines)]
pub fn build_sandbox_launch(
    config: &SandboxConfig,
    workspace: &RenderWorkspace,
    request: &RenderRequest,
    adapter_program: &Path,
    adapter_args: &[String],
) -> Result<SandboxLaunch, SandboxError> {
    ensure_scratch_dirs(workspace)?;
    if !adapter_program.is_file() {
        return Err(SandboxError::new(
            RendererErrorKind::RendererStaleBuild,
            "Adapter executable is unavailable.",
        ));
    }
    let canonical_adapter = fs::canonicalize(adapter_program).map_err(|_| {
        SandboxError::new(
            RendererErrorKind::RendererStaleBuild,
            "Adapter executable is unavailable.",
        )
    })?;
    let adapter_parent = canonical_adapter
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let sandbox_limits = RendererSandboxLimits {
        wall_timeout_ms: request.limits.wall_timeout_ms,
        cpu_seconds: request.limits.cpu_seconds,
        memory_bytes: request.limits.memory_bytes,
        address_space_bytes: request.limits.address_space_bytes,
        max_file_bytes: request.limits.max_artifact_bytes,
        max_open_files: 256,
        max_processes: 128,
        rlimit_nproc: None,
    };
    let mounts = logical_mounts(workspace, &config.toolchain_paths, &config.cache_paths);
    let host_env = default_adapter_env(workspace, &adapter_parent, &config.toolchain_paths, false);
    let mut env_keys: Vec<String> = host_env.keys().cloned().collect();
    env_keys.sort();
    env_keys.dedup();
    let plan = RendererSandboxPlan {
        mode: config.mode,
        security_boundary: config.mode.is_security_boundary_capable(),
        dev_only: config.mode == RendererSandboxMode::Process,
        network: config.network,
        loopback_isolated: true,
        source_read_only: true,
        output_writable: true,
        host_home_exposed: false,
        docker_socket_exposed: false,
        ssh_agent_exposed: false,
        env_keys: env_keys.clone(),
        mounts,
        limits: sandbox_limits,
        render_limits: RenderLimits::clone(&request.limits),
    };
    if let Err(issues) = plan.validate() {
        let _ = issues;
        return Err(SandboxError::new(
            RendererErrorKind::SandboxStartFailed,
            "Renderer sandbox plan failed validation.",
        ));
    }
    match config.mode {
        RendererSandboxMode::Process => Ok(SandboxLaunch {
            program: canonical_adapter.to_string_lossy().into_owned(),
            args: adapter_args.to_vec(),
            cwd: workspace.root().to_path_buf(),
            env: host_env,
            plan,
            security_boundary: false,
            dev_only: true,
        }),
        RendererSandboxMode::Bubblewrap => {
            let capabilities = probe_bubblewrap(config);
            if !capabilities.available {
                return Err(SandboxError::new(
                    RendererErrorKind::SandboxUnavailable,
                    capabilities
                        .reason
                        .as_deref()
                        .unwrap_or("Bubblewrap sandbox is unavailable."),
                ));
            }
            build_bubblewrap_launch(
                config,
                workspace,
                request,
                &canonical_adapter,
                adapter_args,
                plan,
            )
        }
        RendererSandboxMode::Docker => {
            let capabilities = probe_docker(config);
            if !capabilities.available {
                return Err(SandboxError::new(
                    RendererErrorKind::SandboxUnavailable,
                    capabilities
                        .reason
                        .as_deref()
                        .unwrap_or("Docker sandbox is unavailable."),
                ));
            }
            build_docker_launch(
                config,
                workspace,
                request,
                &canonical_adapter,
                adapter_args,
                plan,
            )
        }
    }
}

#[allow(clippy::too_many_lines)]
fn build_bubblewrap_launch(
    config: &SandboxConfig,
    workspace: &RenderWorkspace,
    request: &RenderRequest,
    adapter_program: &Path,
    adapter_args: &[String],
    plan: RendererSandboxPlan,
) -> Result<SandboxLaunch, SandboxError> {
    let adapter_name = adapter_program
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            SandboxError::new(
                RendererErrorKind::RendererStaleBuild,
                "Adapter executable name is invalid.",
            )
        })?;
    let sandbox_adapter = format!("/opt/adapter/{adapter_name}");
    let host_env = default_adapter_env(
        workspace,
        Path::new("/opt/adapter"),
        &config.toolchain_paths,
        true,
    );
    let mut args: Vec<String> = vec![
        "--die-with-parent".to_owned(),
        "--new-session".to_owned(),
        "--unshare-user".to_owned(),
        "--unshare-pid".to_owned(),
        "--unshare-net".to_owned(),
        "--unshare-ipc".to_owned(),
        "--unshare-uts".to_owned(),
        "--clearenv".to_owned(),
        "--proc".to_owned(),
        "/proc".to_owned(),
        "--dev".to_owned(),
        "/dev".to_owned(),
    ];
    for source in ["/usr", "/bin", "/lib", "/lib64", "/sbin"] {
        let path = Path::new(source);
        if path.exists() {
            args.push("--ro-bind".to_owned());
            args.push(source.to_owned());
            args.push(source.to_owned());
        }
    }
    if Path::new("/etc/ld.so.cache").exists() {
        args.push("--ro-bind".to_owned());
        args.push("/etc/ld.so.cache".to_owned());
        args.push("/etc/ld.so.cache".to_owned());
    }
    args.push("--dir".to_owned());
    args.push("/opt".to_owned());
    args.push("--dir".to_owned());
    args.push("/opt/adapter".to_owned());
    args.push("--ro-bind".to_owned());
    args.push(adapter_program.to_string_lossy().into_owned());
    args.push(sandbox_adapter.clone());
    if !config.toolchain_paths.is_empty() {
        args.push("--dir".to_owned());
        args.push("/opt/toolchains".to_owned());
    }
    for (index, toolchain) in config.toolchain_paths.iter().enumerate() {
        if toolchain.exists() {
            args.push("--ro-bind".to_owned());
            args.push(toolchain.to_string_lossy().into_owned());
            args.push(format!("/opt/toolchains/{index}"));
        }
    }
    if !config.cache_paths.is_empty() {
        args.push("--dir".to_owned());
        args.push("/opt/caches".to_owned());
    }
    for (index, cache) in config.cache_paths.iter().enumerate() {
        if cache.exists() {
            args.push("--ro-bind".to_owned());
            args.push(cache.to_string_lossy().into_owned());
            args.push(format!("/opt/caches/{index}"));
        }
    }
    args.push("--dir".to_owned());
    args.push("/work".to_owned());
    for (source, target) in [
        (workspace.output_dir(), "/work/out"),
        (&workspace.home_dir(), "/work/home"),
        (&workspace.tmp_dir(), "/work/tmp"),
        (&workspace.cache_dir(), "/work/cache"),
        (&workspace.xdg_dir(), "/work/xdg"),
    ] {
        args.push("--bind".to_owned());
        args.push(source.to_string_lossy().into_owned());
        args.push(target.to_owned());
    }
    // Source snapshot is mounted read-only.
    args.push("--ro-bind".to_owned());
    args.push(workspace.source_dir().to_string_lossy().into_owned());
    args.push("/work/source".to_owned());
    args.push("--chdir".to_owned());
    args.push("/work".to_owned());
    for (key, value) in &host_env {
        args.push("--setenv".to_owned());
        args.push(key.clone());
        args.push(value.clone());
    }
    let wrapper = sandbox_wrapper_script(request, &plan, true);
    args.push("--".to_owned());
    args.push("/bin/sh".to_owned());
    args.push("-c".to_owned());
    args.push(wrapper);
    args.push("sh".to_owned());
    args.push(sandbox_adapter);
    args.extend(adapter_args.iter().cloned());
    Ok(SandboxLaunch {
        program: config.bwrap_bin.to_string_lossy().into_owned(),
        args,
        cwd: workspace.root().to_path_buf(),
        env: probe_env(),
        plan,
        security_boundary: true,
        dev_only: false,
    })
}

#[allow(clippy::too_many_lines)]
fn build_docker_launch(
    config: &SandboxConfig,
    workspace: &RenderWorkspace,
    request: &RenderRequest,
    adapter_program: &Path,
    adapter_args: &[String],
    plan: RendererSandboxPlan,
) -> Result<SandboxLaunch, SandboxError> {
    let adapter_name = adapter_program
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            SandboxError::new(
                RendererErrorKind::RendererStaleBuild,
                "Adapter executable name is invalid.",
            )
        })?;
    let (docker_program, docker_override_env) = split_docker_program(&config.docker_bin);
    let adapter_parent = adapter_program
        .parent()
        .ok_or_else(|| {
            SandboxError::new(
                RendererErrorKind::RendererStaleBuild,
                "Adapter executable directory is invalid.",
            )
        })?
        .to_path_buf();
    let mut args: Vec<String> = vec![
        "run".to_owned(),
        "--rm".to_owned(),
        "--network".to_owned(),
        "none".to_owned(),
        "--read-only".to_owned(),
        "--cap-drop".to_owned(),
        "ALL".to_owned(),
        "--security-opt".to_owned(),
        "no-new-privileges".to_owned(),
        "--user".to_owned(),
        "65534:65534".to_owned(),
        "--workdir".to_owned(),
        "/work".to_owned(),
        "--tmpfs".to_owned(),
        "/tmp:rw,noexec,nosuid,size=64m".to_owned(),
        "--pids-limit".to_owned(),
        plan.limits.max_processes.to_string(),
        "--memory".to_owned(),
        plan.limits.memory_bytes.to_string(),
        "--memory-swap".to_owned(),
        plan.limits.memory_bytes.to_string(),
        "--cpus".to_owned(),
        "1".to_owned(),
        "--ulimit".to_owned(),
        format!(
            "as={}:{}",
            plan.limits.address_space_bytes, plan.limits.address_space_bytes
        ),
        "--ulimit".to_owned(),
        format!(
            "fsize={}:{}",
            plan.limits.max_file_bytes, plan.limits.max_file_bytes
        ),
        "--ulimit".to_owned(),
        format!(
            "nofile={}:{}",
            plan.limits.max_open_files, plan.limits.max_open_files
        ),
    ];
    if let Some(nproc) = plan.limits.rlimit_nproc {
        args.push("--ulimit".to_owned());
        args.push(format!("nproc={nproc}:{nproc}"));
    }
    let add_mount = |args: &mut Vec<String>, host: &Path, target: &str, readonly: bool| {
        let mut spec = format!(
            "type=bind,source={},target={target}",
            host.to_string_lossy()
        );
        if readonly {
            spec.push_str(",readonly");
        }
        args.push("--mount".to_owned());
        args.push(spec);
    };
    add_mount(&mut args, workspace.source_dir(), "/work/source", true);
    add_mount(&mut args, workspace.output_dir(), "/work/out", false);
    add_mount(&mut args, &workspace.home_dir(), "/work/home", false);
    add_mount(&mut args, &workspace.tmp_dir(), "/work/tmp", false);
    add_mount(&mut args, &workspace.cache_dir(), "/work/cache", false);
    add_mount(&mut args, &workspace.xdg_dir(), "/work/xdg", false);
    add_mount(&mut args, &adapter_parent, "/opt/adapter", true);
    for (index, toolchain) in config.toolchain_paths.iter().enumerate() {
        if toolchain.exists() {
            add_mount(
                &mut args,
                toolchain,
                &format!("/opt/toolchains/{index}"),
                true,
            );
        }
    }
    for (index, cache) in config.cache_paths.iter().enumerate() {
        if cache.exists() {
            add_mount(&mut args, cache, &format!("/opt/caches/{index}"), true);
        }
    }
    let adapter_env = default_adapter_env(
        workspace,
        Path::new("/opt/adapter"),
        &config.toolchain_paths,
        true,
    );
    for (key, value) in &adapter_env {
        args.push("--env".to_owned());
        args.push(format!("{key}={value}"));
    }
    args.push(config.docker_image.clone());
    args.push("/bin/sh".to_owned());
    args.push("-c".to_owned());
    args.push(sandbox_wrapper_script(request, &plan, false));
    args.push("sh".to_owned());
    args.push(format!("/opt/adapter/{adapter_name}"));
    args.extend(adapter_args.iter().cloned());

    let mut launch_env = BTreeMap::new();
    launch_env.insert(
        "PATH".to_owned(),
        if cfg!(windows) {
            "C:\\Windows\\System32".to_owned()
        } else {
            "/usr/bin:/bin".to_owned()
        },
    );
    launch_env.insert(
        "HOME".to_owned(),
        workspace.home_dir().to_string_lossy().into_owned(),
    );
    launch_env.insert(
        "DOCKER_CONFIG".to_owned(),
        workspace
            .xdg_dir()
            .join("docker")
            .to_string_lossy()
            .into_owned(),
    );
    launch_env.extend(docker_override_env);
    Ok(SandboxLaunch {
        program: docker_program,
        args,
        cwd: workspace.root().to_path_buf(),
        env: launch_env,
        plan,
        security_boundary: true,
        dev_only: false,
    })
}

fn split_docker_program(program: &Path) -> (String, BTreeMap<String, String>) {
    // Allow tests/CI to configure a plain executable path only; no shell splitting is supported.
    (program.to_string_lossy().into_owned(), BTreeMap::new())
}

fn sandbox_wrapper_script(
    request: &RenderRequest,
    plan: &RendererSandboxPlan,
    limit_with_shell: bool,
) -> String {
    use std::fmt::Write as _;
    let mut script = String::new();
    if limit_with_shell {
        let cpu = plan.limits.cpu_seconds.max(1);
        let address_kb = (plan.limits.address_space_bytes / 1024).max(1024);
        let file_blocks = (plan.limits.max_file_bytes / 512).max(1);
        let _ = write!(
            script,
            "ulimit -t {cpu} 2>/dev/null || true; \
             ulimit -v {address_kb} 2>/dev/null || true; \
             ulimit -f {file_blocks} 2>/dev/null || true; \
             ulimit -n {} 2>/dev/null || true; ",
            plan.limits.max_open_files
        );
    } else {
        script.push_str("ulimit -n 256 2>/dev/null || true; ");
    }
    if plan.network == RenderNetworkPolicy::IsolatedLoopback {
        script.push_str("ip link set lo up >/dev/null 2>&1 || true; ");
    }
    let _ = request;
    script.push_str("exec \"$@\"");
    script
}

/// Returns a human-readable honest caveat for the selected mode (for logs/metadata).
#[must_use]
pub const fn sandbox_mode_caveat(mode: RendererSandboxMode) -> &'static str {
    match mode {
        RendererSandboxMode::Bubblewrap => {
            "bubblewrap namespaces, read-only source, isolated writable output, minimal env"
        }
        RendererSandboxMode::Docker => {
            "docker non-root, network none, read-only rootfs, cap-drop ALL, read-only source"
        }
        RendererSandboxMode::Process => {
            "process mode is a dev/Windows fallback and NOT a security boundary"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atrium_contracts::common::Metadata;
    use atrium_contracts::ids::{ProjectId, RenderRequestId};
    use atrium_contracts::renderer::{
        RenderAction, RenderProject, RenderVariantRequest, RendererAdapter, Viewport,
    };

    fn sample_request() -> RenderRequest {
        RenderRequest {
            protocol_version: 1,
            request_id: RenderRequestId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e20").unwrap(),
            action: RenderAction::Render,
            adapter: RendererAdapter::StaticHtml,
            adapter_config: Metadata::new(),
            project: RenderProject {
                project_id: ProjectId::parse("0193b7a2-5c1e-7f30-9a44-2b8f1c6d9e00").unwrap(),
                source_dir: ".".to_owned(),
                source_commit: "abc123".to_owned(),
            },
            output_dir: "out".to_owned(),
            variants: vec![RenderVariantRequest {
                id: "desktop".to_owned(),
                name: "Desktop".to_owned(),
                viewport: Viewport {
                    width: 1440,
                    height: 900,
                    device_scale_factor: 1.0,
                },
                route: Some("/".to_owned()),
                theme: None,
            }],
            limits: RenderLimits::default(),
        }
    }

    #[test]
    fn process_mode_plan_is_explicitly_dev_only_and_not_security_boundary() {
        let request = sample_request();
        let root =
            std::env::temp_dir().join(format!("atrium-render-sandbox-test-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let workspace = RenderWorkspace::create(&root).unwrap();
        let adapter_path = std::env::current_exe().unwrap();
        let config = SandboxConfig {
            mode: RendererSandboxMode::Process,
            ..SandboxConfig::default()
        };
        let launch = build_sandbox_launch(
            &config,
            &workspace,
            &request,
            &adapter_path,
            &["arg".to_owned()],
        )
        .unwrap();
        assert!(!launch.security_boundary);
        assert!(launch.dev_only);
        assert!(!launch.plan.security_boundary);
        assert!(launch.plan.dev_only);
        assert!(launch.plan.validate().is_ok());
        assert_eq!(launch.args, ["arg"]);
        assert_eq!(
            launch
                .env
                .get("DOTNET_ADD_GLOBAL_TOOLS_TO_PATH")
                .map(String::as_str),
            Some("false")
        );
        assert!(!launch.env.contains_key("DATABASE_URL"));
        assert!(!launch.env.contains_key("SSH_AUTH_SOCK"));
        assert_eq!(
            sandbox_mode_caveat(RendererSandboxMode::Process),
            "process mode is a dev/Windows fallback and NOT a security boundary"
        );
        drop(workspace);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sandbox_config_lookup_parses_modes_and_rejects_unknown() {
        let config = sandbox_config_from_lookup(
            |key| match key {
                SANDBOX_MODE_ENV => Some("docker".to_owned()),
                DOCKER_IMAGE_ENV => Some("example/image:1".to_owned()),
                NETWORK_POLICY_ENV => Some("isolated_loopback".to_owned()),
                _ => None,
            },
            vec![PathBuf::from("/opt/toolchain")],
        )
        .unwrap();
        assert_eq!(config.mode, RendererSandboxMode::Docker);
        assert_eq!(config.docker_image, "example/image:1");
        assert_eq!(config.network, RenderNetworkPolicy::IsolatedLoopback);
        assert_eq!(config.toolchain_paths, [PathBuf::from("/opt/toolchain")]);
        assert!(
            sandbox_config_from_lookup(
                |key| { (key == SANDBOX_MODE_ENV).then(|| "magic".to_owned()) },
                Vec::new()
            )
            .is_err()
        );
        assert!(
            sandbox_config_from_lookup(
                |key| { (key == NETWORK_POLICY_ENV).then(|| "host".to_owned()) },
                Vec::new()
            )
            .is_err()
        );
    }

    #[test]
    fn capability_probe_is_honest_on_this_host() {
        let config = SandboxConfig::default();
        let capabilities = probe_sandbox_capabilities(&config);
        assert!(capabilities.process.available);
        assert!(capabilities.available_mode_names().contains(&"process"));
        if !cfg!(unix) {
            assert!(!capabilities.bubblewrap.available);
            assert!(capabilities.bubblewrap.reason.is_some());
        }
        // Docker availability is whatever the daemon reports; never claimed without probing.
        if !capabilities.docker.available {
            assert!(capabilities.docker.reason.is_some());
        }
    }
}
