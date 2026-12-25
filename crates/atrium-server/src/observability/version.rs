//! Build/version/uptime helpers for Ops (P7-01).
//!
//! Version and commit metadata are reported honestly: the crate version comes from Cargo, and the
//! build commit is only present when injected at compile time via `ATRIUM_BUILD_COMMIT`. When no
//! commit was injected the field is omitted (never fabricated). Uptime is computed from an
//! explicit process start timestamp and an explicit snapshot timestamp.

use std::sync::OnceLock;

use atrium_contracts::ops::{OpsConfigSummaryView, OpsRuntimeView, OpsVersionView};
use atrium_contracts::time::Timestamp;

use crate::ServerConfig;
use crate::artifacts::storage::ArtifactConfig;
use crate::observability::logging::{LogStoreConfig, global_log_store};

/// Stable service binary name reported in runtime snapshots.
pub const SERVICE_NAME: &str = "atrium-server";
/// Server crate version compiled into this binary.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Compile-time injected build commit, when the build environment provided one.
pub const BUILD_COMMIT_ENV: &str = "ATRIUM_BUILD_COMMIT";

static PROCESS_STARTED_AT: OnceLock<Timestamp> = OnceLock::new();

/// Records the process start timestamp once (called by `main` at startup).
///
/// # Panics
///
/// Panics only if the Unix epoch itself is not representable (never in practice).
pub fn mark_process_started() {
    let _ = PROCESS_STARTED_AT.set(Timestamp::now().unwrap_or_else(|_| {
        Timestamp::from_unix_millis(0)
            .expect("unix epoch timestamp is always representable in years 0000..=9999")
    }));
}

/// Records an explicit process start timestamp once (tests/tools).
pub fn mark_process_started_at(started_at: Timestamp) {
    let _ = PROCESS_STARTED_AT.set(started_at);
}

/// Returns the recorded process start timestamp, if any.
#[must_use]
pub fn process_started_at() -> Option<Timestamp> {
    PROCESS_STARTED_AT.get().copied()
}

/// Returns the recorded process start timestamp or `fallback` when not recorded.
#[must_use]
pub fn process_started_at_or(fallback: Timestamp) -> Timestamp {
    PROCESS_STARTED_AT.get().copied().unwrap_or(fallback)
}

/// Formats an optional compile-time/runtime build commit honestly.
///
/// Empty/whitespace values become `None`; surrounding whitespace is trimmed and the value is
/// bounded to 128 characters. No placeholder such as `unknown` is fabricated.
#[must_use]
pub fn format_build_commit(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    Some(value.chars().take(128).collect())
}

/// Returns the compile-time injected server build commit, when present.
#[must_use]
pub fn build_commit() -> Option<String> {
    format_build_commit(option_env!("ATRIUM_BUILD_COMMIT"))
}

/// Computes saturating uptime milliseconds from `started_at` to `now`.
#[must_use]
pub fn uptime_ms(started_at: Timestamp, now: Timestamp) -> u64 {
    let delta = i128::from(now.unix_millis()) - i128::from(started_at.unix_millis());
    if delta <= 0 {
        0
    } else {
        u64::try_from(delta).unwrap_or(u64::MAX)
    }
}

/// Builds the safe configuration subset exposed to Ops admins.
#[must_use]
pub fn config_summary(config: &ServerConfig, artifacts: &ArtifactConfig) -> OpsConfigSummaryView {
    let log = global_log_store().config();
    OpsConfigSummaryView {
        supervisor_enabled: config.supervisor_enabled(),
        supervisor_tick_interval_ms: config.supervisor_tick_interval_ms(),
        supervisor_wake_fallback_ms: config.supervisor_wake_fallback_ms(),
        deploy_drain_timeout_ms: config.deploy_drain_timeout_ms(),
        supervisor_base_project_slots: config.supervisor_base_project_slots(),
        worker_offline_after_ms: config.worker_offline_after_ms(),
        cookie_secure: config.cookie_secure(),
        dev_insecure_cookies: config.dev_insecure_cookies(),
        public_url_configured: config.public_url().is_some(),
        log_filter: config.log_filter().to_owned(),
        log_ring_capacity_entries: u64::try_from(log.capacity_entries).unwrap_or(u64::MAX),
        log_ring_max_bytes: u64::try_from(log.max_bytes).unwrap_or(u64::MAX),
        log_ring_retention_ms: log.retention_ms,
        artifact_project_quota_bytes: artifacts.project_max_bytes,
        artifact_project_quota_count: artifacts.project_max_count,
        artifact_total_quota_bytes: artifacts.total_max_bytes,
        artifact_total_quota_count: artifacts.total_max_count,
    }
}

/// Builds runtime/build metadata for an explicit snapshot time and migration version.
#[must_use]
pub fn runtime_view(
    config: &ServerConfig,
    artifacts: &ArtifactConfig,
    started_at: Timestamp,
    now: Timestamp,
    migration_version: Option<u64>,
) -> OpsRuntimeView {
    OpsRuntimeView {
        service: SERVICE_NAME.to_owned(),
        version: SERVER_VERSION.to_owned(),
        build_commit: build_commit(),
        expected_worker_commit: config
            .expected_commit()
            .and_then(|value| format_build_commit(Some(value))),
        migration_version,
        started_at,
        uptime_ms: uptime_ms(started_at, now),
        config: config_summary(config, artifacts),
    }
}

/// Builds the `GET /api/v1/ops/version` response.
#[must_use]
pub fn version_view(
    config: &ServerConfig,
    artifacts: &ArtifactConfig,
    started_at: Timestamp,
    now: Timestamp,
    as_of_seq: u64,
    migration_version: Option<u64>,
) -> OpsVersionView {
    OpsVersionView {
        server_time: now,
        as_of: now,
        as_of_seq,
        runtime: runtime_view(config, artifacts, started_at, now, migration_version),
    }
}

/// Returns the effective safe log store config in runtime snapshots/tests.
#[must_use]
pub const fn default_log_store_config() -> LogStoreConfig {
    LogStoreConfig {
        capacity_entries: crate::observability::logging::DEFAULT_LOG_RING_CAPACITY,
        max_bytes: crate::observability::logging::DEFAULT_LOG_RING_MAX_BYTES,
        retention_ms: crate::observability::logging::DEFAULT_LOG_RING_RETENTION_MS,
    }
}
