//! Runtime configuration for the deterministic supervisor loop.

use std::time::Duration;

use crate::ServerConfig;

/// Default periodic tick interval while the supervisor has active work (1 second).
pub const DEFAULT_TICK_INTERVAL_MS: u64 = 1_000;
/// Default durable fallback poll interval while the queue is stopped (5 seconds).
pub const DEFAULT_WAKE_FALLBACK_MS: u64 = 5_000;
/// Default bounded deploy drain timeout (60 seconds).
pub const DEFAULT_DEPLOY_DRAIN_TIMEOUT_MS: u32 = 60_000;
/// Default worker offline threshold used for capacity snapshots (5 minutes).
pub const DEFAULT_WORKER_OFFLINE_AFTER_MS: u64 = crate::config::DEFAULT_WORKER_OFFLINE_AFTER_MS;
/// Default Ready long-wait incident threshold (5 minutes).
pub const DEFAULT_READY_WAIT_THRESHOLD_MS: u64 = 300_000;
/// Maximum deploy drain timeout accepted from configuration (24 hours).
pub const MAX_DEPLOY_DRAIN_TIMEOUT_MS: u32 = 86_400_000;
/// Default repeated-failure safety gate threshold (parity with the legacy supervisor default).
pub const DEFAULT_MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// Normalized supervisor runtime configuration used by [`crate::supervisor::SupervisorService`]
/// and the background runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisorConfig {
    /// Feature/cutover flag: when false the runner does not start the supervisor path.
    pub enabled: bool,
    /// Tick cadence while active work exists.
    pub tick_interval: Duration,
    /// Durable periodic fallback poll interval while the queue is stopped/idle.
    pub wake_fallback: Duration,
    /// Bounded deploy-wide drain timeout.
    pub deploy_drain_timeout: Duration,
    /// Optional base per-project capacity before active boosts; `None` means the worker pool
    /// capacity (projects are uncapped until a project setting or boost applies).
    pub base_project_capacity: Option<u32>,
    /// Worker heartbeat staleness threshold used by capacity snapshots.
    pub worker_offline_after: Duration,
    /// Validated build policy used to identify live Designer workers.
    pub expected_platform: atrium_contracts::updates::PlatformExpectation,
    /// Server default for new Designer plans recovered without an HTTP request.
    pub agent_timeout_ms: u64,
    /// Number of consecutive task-attributable terminal run failures that stops a project loop.
    /// Zero disables the repeated-failure gate.
    pub max_consecutive_failures: u32,
    /// Ready work must wait longer than this threshold before an incident may open.
    pub ready_wait_threshold: Duration,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            tick_interval: Duration::from_millis(DEFAULT_TICK_INTERVAL_MS),
            wake_fallback: Duration::from_millis(DEFAULT_WAKE_FALLBACK_MS),
            deploy_drain_timeout: Duration::from_millis(u64::from(DEFAULT_DEPLOY_DRAIN_TIMEOUT_MS)),
            base_project_capacity: None,
            worker_offline_after: Duration::from_millis(DEFAULT_WORKER_OFFLINE_AFTER_MS),
            expected_platform: atrium_contracts::updates::PlatformExpectation::default(),
            agent_timeout_ms: atrium_contracts::worker::DEFAULT_AGENT_TIMEOUT_MS,
            max_consecutive_failures: DEFAULT_MAX_CONSECUTIVE_FAILURES,
            ready_wait_threshold: Duration::from_millis(DEFAULT_READY_WAIT_THRESHOLD_MS),
        }
    }
}

impl SupervisorConfig {
    /// A heartbeat at this cutoff is already offline, just as in lease recovery.
    pub(super) fn heartbeat_threshold(&self, now: time::OffsetDateTime) -> time::OffsetDateTime {
        let ms = i64::try_from(self.worker_offline_after.as_millis()).unwrap_or(i64::MAX);
        now.saturating_sub(time::Duration::milliseconds(ms))
    }

    /// Reads supervisor settings from the validated server configuration.
    #[must_use]
    pub fn from_server_config(config: &ServerConfig) -> Self {
        Self {
            enabled: config.supervisor_enabled(),
            tick_interval: Duration::from_millis(config.supervisor_tick_interval_ms()),
            wake_fallback: Duration::from_millis(config.supervisor_wake_fallback_ms()),
            deploy_drain_timeout: Duration::from_millis(u64::from(
                config.deploy_drain_timeout_ms(),
            )),
            base_project_capacity: config.supervisor_base_project_slots(),
            worker_offline_after: Duration::from_millis(config.worker_offline_after_ms()),
            expected_platform: config.expected_platform().clone(),
            agent_timeout_ms: config.agent_timeout_ms(),
            max_consecutive_failures: DEFAULT_MAX_CONSECUTIVE_FAILURES,
            ready_wait_threshold: Duration::from_millis(config.supervisor_ready_wait_ms()),
        }
    }

    /// Returns the Ready long-wait threshold in integer milliseconds.
    #[must_use]
    pub fn ready_wait_threshold_ms(&self) -> u64 {
        u64::try_from(self.ready_wait_threshold.as_millis()).unwrap_or(u64::MAX)
    }

    /// Returns the deploy drain timeout in integer milliseconds.
    #[must_use]
    pub fn deploy_drain_timeout_ms(&self) -> u32 {
        u32::try_from(self.deploy_drain_timeout.as_millis())
            .unwrap_or(MAX_DEPLOY_DRAIN_TIMEOUT_MS)
            .clamp(1, MAX_DEPLOY_DRAIN_TIMEOUT_MS)
    }
}
