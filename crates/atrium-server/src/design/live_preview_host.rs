//! Bounded live-preview host contract and Docker CLI adapter (P9-10).
//!
//! Live preview is disabled by default and only available when explicitly enabled with a dedicated
//! preview origin plus an isolated preview image and separate preview database template. The host
//! contract is intentionally narrow: start one bounded, read-only, capability-dropped instance on
//! an internal Docker network and stop it by deterministic container name. Never accept defaults
//! that reuse the production database credentials.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use uuid::Uuid;

use crate::preview::PreviewConfig;

/// Environment variable configuring the preview image (must be a preview-only image).
pub const LIVE_PREVIEW_IMAGE_ENV: &str = "ATRIUM_LIVE_PREVIEW_IMAGE";
/// Environment variable configuring the internal Docker network for preview instances.
pub const LIVE_PREVIEW_NETWORK_ENV: &str = "ATRIUM_LIVE_PREVIEW_NETWORK";
/// Environment variable configuring the preview-only database connection template.
pub const LIVE_PREVIEW_DB_TEMPLATE_ENV: &str = "ATRIUM_LIVE_PREVIEW_DB_TEMPLATE";
/// Environment variable overriding the Docker CLI executable.
pub const LIVE_PREVIEW_DOCKER_BIN_ENV: &str = "ATRIUM_LIVE_PREVIEW_DOCKER_BIN";
/// Environment variable configuring the loopback bind address for published preview ports.
pub const LIVE_PREVIEW_BIND_ENV: &str = "ATRIUM_LIVE_PREVIEW_BIND_ADDRESS";
/// Environment variable configuring the bounded live-preview TTL in hours (clamped 1..24).
pub const LIVE_PREVIEW_TTL_HOURS_ENV: &str = "ATRIUM_LIVE_PREVIEW_TTL_HOURS";
/// Environment variable configuring the optional read-only artifact root mount.
pub const LIVE_PREVIEW_ARTIFACT_ROOT_ENV: &str = "ATRIUM_LIVE_PREVIEW_ARTIFACT_ROOT";
/// Environment variable configuring the preview container memory limit.
pub const LIVE_PREVIEW_MEMORY_ENV: &str = "ATRIUM_LIVE_PREVIEW_MEMORY";
/// Environment variable configuring the preview container CPU limit.
pub const LIVE_PREVIEW_CPUS_ENV: &str = "ATRIUM_LIVE_PREVIEW_CPUS";
/// Environment variable configuring the preview container PID limit.
pub const LIVE_PREVIEW_PIDS_ENV: &str = "ATRIUM_LIVE_PREVIEW_PIDS";
/// Environment variable configuring the preview container launch timeout in seconds.
pub const LIVE_PREVIEW_LAUNCH_TIMEOUT_ENV: &str = "ATRIUM_LIVE_PREVIEW_LAUNCH_TIMEOUT_SECONDS";

/// Default internal preview network name.
pub const DEFAULT_LIVE_PREVIEW_NETWORK: &str = "atrium-design-preview";
/// Default loopback bind address.
pub const DEFAULT_LIVE_PREVIEW_BIND_ADDRESS: &str = "127.0.0.1";
/// Default preview TTL in hours.
pub const DEFAULT_LIVE_PREVIEW_TTL_HOURS: u8 = 1;
/// Maximum preview TTL in hours.
pub const MAX_LIVE_PREVIEW_TTL_HOURS: u8 = 24;
/// Default preview container memory limit.
pub const DEFAULT_LIVE_PREVIEW_MEMORY: &str = "512m";
/// Default preview container CPU limit.
pub const DEFAULT_LIVE_PREVIEW_CPUS: &str = "1";
/// Default preview container PID limit.
pub const DEFAULT_LIVE_PREVIEW_PIDS: u32 = 128;
/// Default launch timeout in seconds.
pub const DEFAULT_LIVE_PREVIEW_LAUNCH_TIMEOUT_SECONDS: u64 = 120;

/// Resolved bounded live-preview host configuration from process environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePreviewSettings {
    /// Explicit live-preview feature flag.
    pub enabled: bool,
    /// Dedicated preview origin (required to be available).
    pub origin: Option<String>,
    /// Preview-only container image.
    pub image: Option<String>,
    /// Internal Docker network name.
    pub network: String,
    /// Preview-only database connection template containing `{database}`.
    pub database_template: Option<String>,
    /// Docker CLI executable.
    pub docker_bin: String,
    /// Loopback bind address for published ports.
    pub bind_address: String,
    /// Clamped session TTL in hours.
    pub ttl_hours: u8,
    /// Optional artifact root bind-mounted read-only to `/preview`.
    pub artifact_root: Option<String>,
    /// Container memory limit string.
    pub memory_limit: String,
    /// Container CPU limit string.
    pub cpu_limit: String,
    /// Container PID limit.
    pub pids_limit: u32,
    /// Launch timeout in seconds (10..600).
    pub launch_timeout_seconds: u64,
}

impl LivePreviewSettings {
    /// Loads settings from the process environment and resolved preview feature gate.
    #[must_use]
    pub fn from_env(preview: &PreviewConfig, production_database_url: &str) -> Self {
        Self::from_lookup(preview, production_database_url, |name| {
            std::env::var(name).ok()
        })
    }

    /// Loads settings from a lookup function without panicking.
    #[must_use]
    pub fn from_lookup<F>(preview: &PreviewConfig, production_database_url: &str, lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let ttl_hours = get(LIVE_PREVIEW_TTL_HOURS_ENV)
            .and_then(|value| value.parse::<u8>().ok())
            .map_or(DEFAULT_LIVE_PREVIEW_TTL_HOURS, |value| {
                value.clamp(1, MAX_LIVE_PREVIEW_TTL_HOURS)
            });
        let pids_limit = get(LIVE_PREVIEW_PIDS_ENV)
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| (16..=4096).contains(value))
            .unwrap_or(DEFAULT_LIVE_PREVIEW_PIDS);
        let launch_timeout_seconds = get(LIVE_PREVIEW_LAUNCH_TIMEOUT_ENV)
            .and_then(|value| value.parse::<u64>().ok())
            .map_or(DEFAULT_LIVE_PREVIEW_LAUNCH_TIMEOUT_SECONDS, |value| {
                value.clamp(10, 600)
            });
        let database_template = get(LIVE_PREVIEW_DB_TEMPLATE_ENV)
            .filter(|template| database_template_isolated(template, production_database_url));
        Self {
            enabled: preview.live_preview_enabled,
            origin: preview.preview_origin.clone(),
            image: get(LIVE_PREVIEW_IMAGE_ENV).filter(|value| is_safe_image(value)),
            network: get(LIVE_PREVIEW_NETWORK_ENV)
                .unwrap_or_else(|| DEFAULT_LIVE_PREVIEW_NETWORK.to_owned()),
            database_template,
            docker_bin: get(LIVE_PREVIEW_DOCKER_BIN_ENV).unwrap_or_else(|| "docker".to_owned()),
            bind_address: get(LIVE_PREVIEW_BIND_ENV)
                .unwrap_or_else(|| DEFAULT_LIVE_PREVIEW_BIND_ADDRESS.to_owned()),
            ttl_hours,
            artifact_root: get(LIVE_PREVIEW_ARTIFACT_ROOT_ENV),
            memory_limit: get(LIVE_PREVIEW_MEMORY_ENV)
                .unwrap_or_else(|| DEFAULT_LIVE_PREVIEW_MEMORY.to_owned()),
            cpu_limit: get(LIVE_PREVIEW_CPUS_ENV)
                .unwrap_or_else(|| DEFAULT_LIVE_PREVIEW_CPUS.to_owned()),
            pids_limit,
            launch_timeout_seconds,
        }
    }

    /// True only when every safety prerequisite for launching an isolated preview is configured.
    #[must_use]
    pub fn host_available(&self) -> bool {
        self.enabled
            && self.origin.is_some()
            && self.image.is_some()
            && is_safe_network(&self.network)
            && self.database_template.is_some()
            && is_safe_bind_address(&self.bind_address)
            && is_safe_memory(&self.memory_limit)
            && is_safe_cpus(&self.cpu_limit)
            && (16..=4096).contains(&self.pids_limit)
            && !self.docker_bin.is_empty()
            && !self.docker_bin.chars().any(char::is_control)
            && self.artifact_root.as_deref().is_none_or(is_safe_path)
    }

    /// Effective clamped TTL.
    #[must_use]
    pub fn ttl(&self) -> time::Duration {
        time::Duration::hours(i64::from(
            self.ttl_hours.clamp(1, MAX_LIVE_PREVIEW_TTL_HOURS),
        ))
    }

    /// Effective launch timeout.
    #[must_use]
    pub fn launch_timeout(&self) -> Duration {
        Duration::from_secs(self.launch_timeout_seconds.clamp(10, 600))
    }

    /// Returns the concrete host adapter for these settings (disabled when unsafe/incomplete).
    #[must_use]
    pub fn host(self) -> Arc<dyn LivePreviewHost> {
        if self.host_available() {
            Arc::new(DockerLivePreviewHost::new(self))
        } else {
            Arc::new(DisabledLivePreviewHost)
        }
    }
}

/// Bounded launch request passed to a live-preview host.
#[derive(Debug, Clone)]
pub struct LivePreviewLaunchRequest {
    /// Durable session id.
    pub session_id: Uuid,
    /// Owning project id.
    pub project_id: Uuid,
    /// Owning study id.
    pub study_id: Uuid,
    /// Previewed variant id.
    pub variant_id: Uuid,
    /// Deterministic container/instance name.
    pub container_name: String,
}

/// Result of one host start call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePreviewHostResult {
    /// Whether the isolated instance started.
    pub succeeded: bool,
    /// Host instance/container id when started.
    pub instance_id: Option<String>,
    /// Loopback-only instance URL when started (never exposed to browsers directly).
    pub instance_url: Option<String>,
    /// Generic bounded failure reason.
    pub error: Option<String>,
}

impl LivePreviewHostResult {
    /// Successful start.
    #[must_use]
    pub fn ok(instance_id: String, instance_url: String) -> Self {
        Self {
            succeeded: true,
            instance_id: Some(instance_id),
            instance_url: Some(instance_url),
            error: None,
        }
    }

    /// Failed start with a bounded generic reason.
    #[must_use]
    pub fn failed(error: impl Into<String>) -> Self {
        Self {
            succeeded: false,
            instance_id: None,
            instance_url: None,
            error: Some(error.into()),
        }
    }
}

/// Result of one host stop call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivePreviewStopResult {
    /// Whether the host confirmed the instance is gone.
    pub succeeded: bool,
    /// Generic bounded failure reason.
    pub error: Option<String>,
}

impl LivePreviewStopResult {
    /// Successful stop.
    #[must_use]
    pub const fn ok() -> Self {
        Self {
            succeeded: true,
            error: None,
        }
    }

    /// Failed stop (the reaper retries).
    #[must_use]
    pub fn failed(error: impl Into<String>) -> Self {
        Self {
            succeeded: false,
            error: Some(error.into()),
        }
    }
}

/// Object-safe host contract for bounded live-preview instance lifecycle.
#[async_trait]
pub trait LivePreviewHost: Send + Sync {
    /// True only when a concrete isolated host is configured and available.
    fn is_available(&self) -> bool;
    /// Starts one isolated preview instance within its bounded configuration.
    async fn start(&self, request: &LivePreviewLaunchRequest) -> LivePreviewHostResult;
    /// Stops the instance; idempotent for an already removed/empty id.
    async fn stop(&self, instance_id: Option<&str>) -> LivePreviewStopResult;
}

/// Safe default host that never starts anything.
#[derive(Debug, Default)]
pub struct DisabledLivePreviewHost;

#[async_trait]
impl LivePreviewHost for DisabledLivePreviewHost {
    fn is_available(&self) -> bool {
        false
    }

    async fn start(&self, _request: &LivePreviewLaunchRequest) -> LivePreviewHostResult {
        LivePreviewHostResult::failed("Live preview host is not configured.")
    }

    async fn stop(&self, _instance_id: Option<&str>) -> LivePreviewStopResult {
        LivePreviewStopResult::ok()
    }
}

/// Docker CLI live-preview host. All flags are fixed server-side; only validated settings/ids are
/// passed as separate arguments (no shell, no string interpolation).
#[derive(Debug, Clone)]
pub struct DockerLivePreviewHost {
    settings: LivePreviewSettings,
}

impl DockerLivePreviewHost {
    /// Creates a Docker host adapter from validated settings.
    #[must_use]
    pub fn new(settings: LivePreviewSettings) -> Self {
        Self { settings }
    }

    fn run_args(&self, request: &LivePreviewLaunchRequest, host_port: u16) -> Vec<String> {
        build_docker_run_args(&self.settings, request, host_port)
    }

    async fn run_docker(&self, args: &[&str], timeout: Duration) -> Result<DockerOutput, String> {
        let output = tokio::time::timeout(
            timeout,
            tokio::process::Command::new(&self.settings.docker_bin)
                .args(args)
                .output(),
        )
        .await
        .map_err(|_| "Docker command timed out.".to_owned())?
        .map_err(|_| "Docker executable could not be started.".to_owned())?;
        Ok(DockerOutput {
            success: output.status.success(),
            exit_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }
}

struct DockerOutput {
    success: bool,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

#[async_trait]
impl LivePreviewHost for DockerLivePreviewHost {
    fn is_available(&self) -> bool {
        self.settings.host_available()
    }

    async fn start(&self, request: &LivePreviewLaunchRequest) -> LivePreviewHostResult {
        if !self.is_available() {
            return LivePreviewHostResult::failed(
                "Live preview is not configured for this deployment.",
            );
        }
        if !is_safe_container_id(&request.container_name) {
            return LivePreviewHostResult::failed("The preview instance name is not valid.");
        }
        let network = self.settings.network.as_str();
        let inspect = self
            .run_docker(
                &["network", "inspect", "--format", "{{.Internal}}", network],
                Duration::from_secs(10),
            )
            .await;
        match inspect {
            Ok(output) if output.success => {
                if output.stdout != "true" {
                    return LivePreviewHostResult::failed(
                        "The isolated preview network is not internal.",
                    );
                }
            }
            Ok(_) | Err(_) => {
                let created = self
                    .run_docker(
                        &["network", "create", "--internal", network],
                        Duration::from_secs(20),
                    )
                    .await;
                if !matches!(created, Ok(output) if output.success) {
                    return LivePreviewHostResult::failed(
                        "The isolated preview network could not be created.",
                    );
                }
            }
        }
        let Ok(listener) = std::net::TcpListener::bind((self.settings.bind_address.as_str(), 0))
        else {
            return LivePreviewHostResult::failed("No loopback port could be reserved.");
        };
        let host_port = match listener.local_addr() {
            Ok(address) if address.ip().is_loopback() => address.port(),
            _ => return LivePreviewHostResult::failed("No loopback port could be reserved."),
        };
        drop(listener);
        let args = self.run_args(request, host_port);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let started = self
            .run_docker(&arg_refs, self.settings.launch_timeout())
            .await;
        match started {
            Ok(output) if output.success => LivePreviewHostResult::ok(
                request.container_name.clone(),
                format!("http://{}:{host_port}", self.settings.bind_address),
            ),
            Ok(output) => {
                tracing::warn!(
                    container = %request.container_name,
                    exit_code = ?output.exit_code,
                    "live preview container start failed"
                );
                LivePreviewHostResult::failed("The isolated preview instance did not start.")
            }
            Err(_) => LivePreviewHostResult::failed("The isolated preview instance did not start."),
        }
    }

    async fn stop(&self, instance_id: Option<&str>) -> LivePreviewStopResult {
        let Some(instance_id) = instance_id.filter(|value| !value.is_empty()) else {
            return LivePreviewStopResult::ok();
        };
        if !is_safe_container_id(instance_id) {
            return LivePreviewStopResult::failed("The preview instance id is not valid.");
        }
        match self
            .run_docker(&["rm", "--force", instance_id], Duration::from_secs(30))
            .await
        {
            Ok(output) if output.success => LivePreviewStopResult::ok(),
            Ok(output)
                if output
                    .stdout
                    .to_ascii_lowercase()
                    .contains("no such container")
                    || output
                        .stderr
                        .to_ascii_lowercase()
                        .contains("no such container") =>
            {
                LivePreviewStopResult::ok()
            }
            Ok(output) => {
                tracing::warn!(
                    container = %instance_id,
                    exit_code = ?output.exit_code,
                    "live preview container stop failed; the reaper retries"
                );
                LivePreviewStopResult::failed("The isolated preview instance could not be stopped.")
            }
            Err(_) => {
                LivePreviewStopResult::failed("The isolated preview instance could not be stopped.")
            }
        }
    }
}

/// Builds the exact Docker invocation (fixed flags; validated values only). Public for security
/// tests asserting sandboxing/read-only/cap-drop/no-new-privileges/isolation flags.
#[must_use]
pub fn build_docker_run_args(
    settings: &LivePreviewSettings,
    request: &LivePreviewLaunchRequest,
    host_port: u16,
) -> Vec<String> {
    let template = settings.database_template.as_deref().unwrap_or_default();
    let database_name = format!("atrium_dp_{}", request.session_id.simple());
    let connection = template
        .replace("{database}", &database_name)
        .replace("{session}", &request.session_id.simple().to_string());
    let mut args: Vec<String> = [
        "run",
        "--detach",
        "--rm",
        "--name",
        &request.container_name,
        "--network",
        &settings.network,
        "--read-only",
        "--tmpfs",
        "/tmp:rw,noexec,nosuid,size=64m",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--pids-limit",
        &settings.pids_limit.to_string(),
        "--memory",
        &settings.memory_limit,
        "--cpus",
        &settings.cpu_limit,
        "--user",
        "65534:65534",
        "--publish",
        &format!("{}:{host_port}:8080", settings.bind_address),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if let Some(root) = &settings.artifact_root {
        args.extend([
            "--mount".to_owned(),
            format!("type=bind,source={root},target=/preview,readonly"),
        ]);
    }
    args.extend([
        "--env".to_owned(),
        "ATRIUM_PREVIEW=1".to_owned(),
        "--env".to_owned(),
        format!("ATRIUM_PREVIEW_SESSION={}", request.session_id.simple()),
        "--env".to_owned(),
        format!("ATRIUM_PREVIEW_STUDY={}", request.study_id),
        "--env".to_owned(),
        format!("ATRIUM_PREVIEW_VARIANT={}", request.variant_id),
        "--env".to_owned(),
        format!("ATRIUM_PREVIEW_DATABASE={database_name}"),
        "--env".to_owned(),
        format!("ATRIUM_PREVIEW_CONTAINER={}", request.container_name),
        "--env".to_owned(),
        format!(
            "ATRIUM_PREVIEW_ORIGIN={}",
            settings.origin.as_deref().unwrap_or_default()
        ),
        "--env".to_owned(),
        format!("ConnectionStrings__Atrium={connection}"),
        "--label".to_owned(),
        "atrium.design.preview=true".to_owned(),
        "--label".to_owned(),
        format!("atrium.design.session={}", request.session_id.simple()),
        settings.image.clone().unwrap_or_default(),
    ]);
    args
}

/// Safe Docker image reference check (no leading dash, bounded, only image-reference characters).
#[must_use]
pub fn is_safe_image(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 256
        && !value.starts_with('-')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/' | ':' | '@'))
}

/// Safe Docker network name check.
#[must_use]
pub fn is_safe_network(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Safe instance/container id check.
#[must_use]
pub fn is_safe_container_id(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Loopback bind address check.
#[must_use]
pub fn is_safe_bind_address(value: &str) -> bool {
    value
        .trim()
        .parse::<IpAddr>()
        .is_ok_and(|address| address.is_loopback())
}

fn is_safe_memory(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 16
        && value.starts_with(|c: char| c.is_ascii_digit())
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
}

fn is_safe_cpus(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= 16
        && value.chars().all(|c| c.is_ascii_digit() || c == '.')
        && value
            .parse::<f64>()
            .is_ok_and(|cpus| cpus > 0.0 && cpus <= 64.0)
}

fn is_safe_path(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
}

/// True when the preview database template is isolated from production credentials.
#[must_use]
pub fn database_template_isolated(template: &str, production_database_url: &str) -> bool {
    let template = template.trim();
    if template.is_empty() || !template.contains("{database}") {
        return false;
    }
    if template.eq_ignore_ascii_case(production_database_url.trim()) {
        return false;
    }
    let sample = template.replace("{database}", "atrium_preview");
    let Ok(preview_url) = url::Url::parse(&sample) else {
        return false;
    };
    let Ok(production_url) = url::Url::parse(production_database_url.trim()) else {
        return false;
    };
    if !matches!(preview_url.scheme(), "postgres" | "postgresql") {
        return false;
    }
    let preview_password = preview_url.password().unwrap_or_default();
    let production_password = production_url.password().unwrap_or_default();
    production_password.is_empty()
        || (!preview_password.is_empty() && preview_password != production_password)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preview_config(enabled: bool, origin: Option<&str>) -> PreviewConfig {
        PreviewConfig {
            preview_origin: origin.map(str::to_owned),
            live_preview_enabled: enabled,
        }
    }

    fn valid_env() -> impl Fn(&str) -> Option<String> {
        |name: &str| match name {
            LIVE_PREVIEW_IMAGE_ENV => Some("ghcr.io/example/atrium-preview:test".to_owned()),
            LIVE_PREVIEW_DB_TEMPLATE_ENV => {
                Some("postgres://preview:previewpass@db:5432/{database}".to_owned())
            }
            _ => None,
        }
    }

    #[test]
    fn disabled_by_default_and_requires_all_prerequisites() {
        let disabled = LivePreviewSettings::from_lookup(
            &preview_config(false, None),
            "postgres://app:prodpass@db:5432/atrium",
            valid_env(),
        );
        assert!(!disabled.host_available());
        let enabled_no_origin = LivePreviewSettings::from_lookup(
            &preview_config(true, None),
            "postgres://app:prodpass@db:5432/atrium",
            valid_env(),
        );
        assert!(!enabled_no_origin.host_available());
        let enabled = LivePreviewSettings::from_lookup(
            &preview_config(true, Some("https://preview.example.test")),
            "postgres://app:prodpass@db:5432/atrium",
            valid_env(),
        );
        assert!(enabled.host_available());
        assert_eq!(enabled.ttl_hours, DEFAULT_LIVE_PREVIEW_TTL_HOURS);
    }

    #[test]
    fn rejects_production_database_reuse_and_unsafe_values() {
        let prod = "postgres://app:prodpass@db:5432/atrium";
        assert!(!database_template_isolated(prod, prod));
        assert!(!database_template_isolated(
            "postgres://app:prodpass@db:5432/{database}",
            prod
        ));
        assert!(!database_template_isolated(
            "postgres://app@db:5432/atrium",
            prod
        ));
        assert!(database_template_isolated(
            "postgres://preview:previewpass@db:5432/{database}",
            prod
        ));
        assert!(!is_safe_image("--privileged"));
        assert!(!is_safe_image("image with space"));
        assert!(is_safe_image("ghcr.io/example/atrium-preview:1.2.3"));
        assert!(!is_safe_network("bad network"));
        assert!(!is_safe_bind_address("0.0.0.0"));
        assert!(is_safe_bind_address("127.0.0.1"));
        let bad = valid_env();
        let settings = LivePreviewSettings::from_lookup(
            &preview_config(true, Some("https://preview.example.test")),
            prod,
            |name| {
                if name == LIVE_PREVIEW_TTL_HOURS_ENV {
                    Some("255".to_owned())
                } else {
                    bad(name)
                }
            },
        );
        assert_eq!(settings.ttl_hours, MAX_LIVE_PREVIEW_TTL_HOURS);
        assert!(settings.host_available());
    }

    #[test]
    fn run_plan_has_hardened_flags_and_never_uses_shell() {
        let settings = LivePreviewSettings::from_lookup(
            &preview_config(true, Some("https://preview.example.test")),
            "postgres://app:prodpass@db:5432/atrium",
            valid_env(),
        );
        let request = LivePreviewLaunchRequest {
            session_id: Uuid::now_v7(),
            project_id: Uuid::now_v7(),
            study_id: Uuid::now_v7(),
            variant_id: Uuid::now_v7(),
            container_name: "atrium-design-preview-test".to_owned(),
        };
        let args = build_docker_run_args(&settings, &request, 43123);
        let joined = args.join(" ");
        assert!(joined.contains("--read-only"));
        assert!(joined.contains("--cap-drop ALL"));
        assert!(joined.contains("--security-opt no-new-privileges"));
        assert!(joined.contains("--network atrium-design-preview"));
        assert!(joined.contains("--publish 127.0.0.1:43123:8080"));
        assert!(joined.contains("--user 65534:65534"));
        assert!(joined.contains(
            "ConnectionStrings__Atrium=postgres://preview:previewpass@db:5432/atrium_dp_"
        ));
        assert!(!joined.contains("prodpass"));
        assert_eq!(
            args.last().map(String::as_str),
            Some("ghcr.io/example/atrium-preview:test")
        );
    }
}
