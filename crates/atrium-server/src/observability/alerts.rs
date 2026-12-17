//! Deterministic Ops alert thresholds, pure evaluation and transition state tracking (P7-01).
//!
//! Alerts are observability only: evaluation never changes domain state, never queues/retries
//! work and never gates the supervisor. Inputs are explicit measured values and an explicit
//! `now`; the pure evaluator is deterministic and has no I/O.
//!
//! State transitions (`since`/`last_changed`) are tracked in memory keyed by alert kind. This is
//! intentionally read-only: Ops GET endpoints do not write database rows, events or audit entries.
//! Like the log ring, transition timestamps reset on restart and are single-process only.
//!
//! Threshold configuration environment variables (validated by [`AlertThresholds::from_lookup`]):
//! - `ATRIUM_ALERT_WORKERS_OFFLINE_WARNING` / `_CRITICAL` (defaults 1 / 2)
//! - `ATRIUM_ALERT_WORKERS_STALE_BUILD_WARNING` / `_CRITICAL` (defaults 1 / 3)
//! - `ATRIUM_ALERT_QUEUE_BACKLOG_WARNING` / `_CRITICAL` (defaults 50 / 200)
//! - `ATRIUM_ALERT_QUEUE_OLDEST_AGE_MS_WARNING` / `_CRITICAL` (defaults 300000 / 1800000)
//! - `ATRIUM_ALERT_STUCK_RUNS_WARNING` / `_CRITICAL` (defaults 1 / 5)
//! - `ATRIUM_ALERT_FAILED_RATE_BPS_WARNING` / `_CRITICAL` (defaults 2500 / 5000)
//! - `ATRIUM_ALERT_FAILED_RATE_MIN_SAMPLES` (default 5) and `_WINDOW_MS` (default 3600000)
//! - `ATRIUM_ALERT_ARTIFACT_QUOTA_BPS_WARNING` / `_CRITICAL` (defaults 8500 / 9500)

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use atrium_contracts::metrics::QueueHealthView;
use atrium_contracts::metrics::{
    MetricsBucket, MetricsQuery, RunMetricsView, WorkerHealthSummaryView,
};
use atrium_contracts::ops::{
    OPS_RECENT_FAILED_WINDOW_MS, OpsAlertKind, OpsAlertState, OpsAlertSummaryView, OpsAlertUnit,
    OpsAlertView,
};
use atrium_contracts::time::Timestamp;
use thiserror::Error;

pub(crate) const ALERT_WORKERS_OFFLINE_WARNING_ENV: &str = "ATRIUM_ALERT_WORKERS_OFFLINE_WARNING";
pub(crate) const ALERT_WORKERS_OFFLINE_CRITICAL_ENV: &str = "ATRIUM_ALERT_WORKERS_OFFLINE_CRITICAL";
pub(crate) const ALERT_WORKERS_STALE_BUILD_WARNING_ENV: &str =
    "ATRIUM_ALERT_WORKERS_STALE_BUILD_WARNING";
pub(crate) const ALERT_WORKERS_STALE_BUILD_CRITICAL_ENV: &str =
    "ATRIUM_ALERT_WORKERS_STALE_BUILD_CRITICAL";
pub(crate) const ALERT_QUEUE_BACKLOG_WARNING_ENV: &str = "ATRIUM_ALERT_QUEUE_BACKLOG_WARNING";
pub(crate) const ALERT_QUEUE_BACKLOG_CRITICAL_ENV: &str = "ATRIUM_ALERT_QUEUE_BACKLOG_CRITICAL";
pub(crate) const ALERT_QUEUE_OLDEST_AGE_WARNING_ENV: &str =
    "ATRIUM_ALERT_QUEUE_OLDEST_AGE_MS_WARNING";
pub(crate) const ALERT_QUEUE_OLDEST_AGE_CRITICAL_ENV: &str =
    "ATRIUM_ALERT_QUEUE_OLDEST_AGE_MS_CRITICAL";
pub(crate) const ALERT_STUCK_RUNS_WARNING_ENV: &str = "ATRIUM_ALERT_STUCK_RUNS_WARNING";
pub(crate) const ALERT_STUCK_RUNS_CRITICAL_ENV: &str = "ATRIUM_ALERT_STUCK_RUNS_CRITICAL";
pub(crate) const ALERT_FAILED_RATE_WARNING_ENV: &str = "ATRIUM_ALERT_FAILED_RATE_BPS_WARNING";
pub(crate) const ALERT_FAILED_RATE_CRITICAL_ENV: &str = "ATRIUM_ALERT_FAILED_RATE_BPS_CRITICAL";
pub(crate) const ALERT_FAILED_RATE_MIN_SAMPLES_ENV: &str = "ATRIUM_ALERT_FAILED_RATE_MIN_SAMPLES";
pub(crate) const ALERT_FAILED_RATE_WINDOW_MS_ENV: &str = "ATRIUM_ALERT_FAILED_RATE_WINDOW_MS";
pub(crate) const ALERT_ARTIFACT_QUOTA_WARNING_ENV: &str = "ATRIUM_ALERT_ARTIFACT_QUOTA_BPS_WARNING";
pub(crate) const ALERT_ARTIFACT_QUOTA_CRITICAL_ENV: &str =
    "ATRIUM_ALERT_ARTIFACT_QUOTA_BPS_CRITICAL";

/// Default warning threshold for offline workers.
pub const DEFAULT_WORKERS_OFFLINE_WARNING: u64 = 1;
/// Default critical threshold for offline workers.
pub const DEFAULT_WORKERS_OFFLINE_CRITICAL: u64 = 2;
/// Default warning threshold for stale-build workers.
pub const DEFAULT_WORKERS_STALE_BUILD_WARNING: u64 = 1;
/// Default critical threshold for stale-build workers.
pub const DEFAULT_WORKERS_STALE_BUILD_CRITICAL: u64 = 3;
/// Default warning threshold for queued commands.
pub const DEFAULT_QUEUE_BACKLOG_WARNING: u64 = 50;
/// Default critical threshold for queued commands.
pub const DEFAULT_QUEUE_BACKLOG_CRITICAL: u64 = 200;
/// Default warning threshold for the oldest queued command age (5 minutes).
pub const DEFAULT_QUEUE_OLDEST_AGE_WARNING_MS: u64 = 300_000;
/// Default critical threshold for the oldest queued command age (30 minutes).
pub const DEFAULT_QUEUE_OLDEST_AGE_CRITICAL_MS: u64 = 1_800_000;
/// Default warning threshold for stuck runs.
pub const DEFAULT_STUCK_RUNS_WARNING: u64 = 1;
/// Default critical threshold for stuck runs.
pub const DEFAULT_STUCK_RUNS_CRITICAL: u64 = 5;
/// Default warning threshold for the recent failed-run rate (25%).
pub const DEFAULT_FAILED_RATE_WARNING_BPS: u64 = 2_500;
/// Default critical threshold for the recent failed-run rate (50%).
pub const DEFAULT_FAILED_RATE_CRITICAL_BPS: u64 = 5_000;
/// Default minimum completed runs before the failed-rate alert can fire.
pub const DEFAULT_FAILED_RATE_MIN_SAMPLES: u64 = 5;
/// Default failed-rate evaluation window (1 hour).
pub const DEFAULT_FAILED_RATE_WINDOW_MS: u64 = 3_600_000;
/// Maximum failed-rate evaluation window accepted (7 days).
pub const MAX_FAILED_RATE_WINDOW_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Default warning threshold for artifact quota usage (85%).
pub const DEFAULT_ARTIFACT_QUOTA_WARNING_BPS: u64 = 8_500;
/// Default critical threshold for artifact quota usage (95%).
pub const DEFAULT_ARTIFACT_QUOTA_CRITICAL_BPS: u64 = 9_500;

/// Deterministic alert thresholds loaded from defaults/config/env.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertThresholds {
    /// Offline/stale-worker count warning threshold.
    pub workers_offline_warning: u64,
    /// Offline/stale-worker count critical threshold.
    pub workers_offline_critical: u64,
    /// Stale-build worker count warning threshold.
    pub workers_stale_build_warning: u64,
    /// Stale-build worker count critical threshold.
    pub workers_stale_build_critical: u64,
    /// Queue backlog count warning threshold.
    pub queue_backlog_warning: u64,
    /// Queue backlog count critical threshold.
    pub queue_backlog_critical: u64,
    /// Oldest queued command age warning threshold in milliseconds.
    pub queue_oldest_age_warning_ms: u64,
    /// Oldest queued command age critical threshold in milliseconds.
    pub queue_oldest_age_critical_ms: u64,
    /// Stuck run count warning threshold.
    pub stuck_runs_warning: u64,
    /// Stuck run count critical threshold.
    pub stuck_runs_critical: u64,
    /// Failed-rate warning threshold in basis points.
    pub failed_rate_warning_bps: u64,
    /// Failed-rate critical threshold in basis points.
    pub failed_rate_critical_bps: u64,
    /// Minimum completed runs in the window before failed-rate alerts can fire.
    pub failed_rate_min_samples: u64,
    /// Failed-rate evaluation window in milliseconds.
    pub failed_rate_window_ms: u64,
    /// Artifact quota usage warning threshold in basis points.
    pub artifact_quota_usage_warning_bps: u64,
    /// Artifact quota usage critical threshold in basis points.
    pub artifact_quota_usage_critical_bps: u64,
}

impl Default for AlertThresholds {
    fn default() -> Self {
        Self {
            workers_offline_warning: DEFAULT_WORKERS_OFFLINE_WARNING,
            workers_offline_critical: DEFAULT_WORKERS_OFFLINE_CRITICAL,
            workers_stale_build_warning: DEFAULT_WORKERS_STALE_BUILD_WARNING,
            workers_stale_build_critical: DEFAULT_WORKERS_STALE_BUILD_CRITICAL,
            queue_backlog_warning: DEFAULT_QUEUE_BACKLOG_WARNING,
            queue_backlog_critical: DEFAULT_QUEUE_BACKLOG_CRITICAL,
            queue_oldest_age_warning_ms: DEFAULT_QUEUE_OLDEST_AGE_WARNING_MS,
            queue_oldest_age_critical_ms: DEFAULT_QUEUE_OLDEST_AGE_CRITICAL_MS,
            stuck_runs_warning: DEFAULT_STUCK_RUNS_WARNING,
            stuck_runs_critical: DEFAULT_STUCK_RUNS_CRITICAL,
            failed_rate_warning_bps: DEFAULT_FAILED_RATE_WARNING_BPS,
            failed_rate_critical_bps: DEFAULT_FAILED_RATE_CRITICAL_BPS,
            failed_rate_min_samples: DEFAULT_FAILED_RATE_MIN_SAMPLES,
            failed_rate_window_ms: DEFAULT_FAILED_RATE_WINDOW_MS,
            artifact_quota_usage_warning_bps: DEFAULT_ARTIFACT_QUOTA_WARNING_BPS,
            artifact_quota_usage_critical_bps: DEFAULT_ARTIFACT_QUOTA_CRITICAL_BPS,
        }
    }
}

/// Alert configuration error with fixed messages (invalid values are never echoed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AlertConfigError {
    /// A numeric environment variable was not a positive/valid integer.
    #[error("{0} must be an integer in range")]
    InvalidInteger(&'static str),
    /// A value was outside its accepted range.
    #[error("{0} is out of range")]
    OutOfRange(&'static str),
    /// A warning threshold was configured above its critical threshold.
    #[error("{0} warning threshold must not exceed its critical threshold")]
    WarningAboveCritical(&'static str),
}

impl AlertThresholds {
    /// Loads and validates thresholds from a caller-provided lookup function.
    ///
    /// # Errors
    ///
    /// Returns [`AlertConfigError`] for malformed, out-of-range or inverted thresholds.
    #[allow(clippy::too_many_lines)]
    pub fn from_lookup<F>(lookup: F) -> Result<Self, AlertConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let parse = |name: &'static str, default: u64| -> Result<u64, AlertConfigError> {
            match get(name) {
                None => Ok(default),
                Some(raw) => raw
                    .parse::<u64>()
                    .map_err(|_| AlertConfigError::InvalidInteger(name)),
            }
        };
        let parse_pair = |warning_env: &'static str,
                          warning_default: u64,
                          critical_env: &'static str,
                          critical_default: u64|
         -> Result<(u64, u64), AlertConfigError> {
            let warning = parse(warning_env, warning_default)?;
            let critical = parse(critical_env, critical_default)?;
            if warning > critical {
                return Err(AlertConfigError::WarningAboveCritical(warning_env));
            }
            Ok((warning, critical))
        };
        let (workers_offline_warning, workers_offline_critical) = parse_pair(
            ALERT_WORKERS_OFFLINE_WARNING_ENV,
            DEFAULT_WORKERS_OFFLINE_WARNING,
            ALERT_WORKERS_OFFLINE_CRITICAL_ENV,
            DEFAULT_WORKERS_OFFLINE_CRITICAL,
        )?;
        let (workers_stale_build_warning, workers_stale_build_critical) = parse_pair(
            ALERT_WORKERS_STALE_BUILD_WARNING_ENV,
            DEFAULT_WORKERS_STALE_BUILD_WARNING,
            ALERT_WORKERS_STALE_BUILD_CRITICAL_ENV,
            DEFAULT_WORKERS_STALE_BUILD_CRITICAL,
        )?;
        let (queue_backlog_warning, queue_backlog_critical) = parse_pair(
            ALERT_QUEUE_BACKLOG_WARNING_ENV,
            DEFAULT_QUEUE_BACKLOG_WARNING,
            ALERT_QUEUE_BACKLOG_CRITICAL_ENV,
            DEFAULT_QUEUE_BACKLOG_CRITICAL,
        )?;
        let (queue_oldest_age_warning_ms, queue_oldest_age_critical_ms) = parse_pair(
            ALERT_QUEUE_OLDEST_AGE_WARNING_ENV,
            DEFAULT_QUEUE_OLDEST_AGE_WARNING_MS,
            ALERT_QUEUE_OLDEST_AGE_CRITICAL_ENV,
            DEFAULT_QUEUE_OLDEST_AGE_CRITICAL_MS,
        )?;
        let (stuck_runs_warning, stuck_runs_critical) = parse_pair(
            ALERT_STUCK_RUNS_WARNING_ENV,
            DEFAULT_STUCK_RUNS_WARNING,
            ALERT_STUCK_RUNS_CRITICAL_ENV,
            DEFAULT_STUCK_RUNS_CRITICAL,
        )?;
        let (failed_rate_warning_bps, failed_rate_critical_bps) = parse_pair(
            ALERT_FAILED_RATE_WARNING_ENV,
            DEFAULT_FAILED_RATE_WARNING_BPS,
            ALERT_FAILED_RATE_CRITICAL_ENV,
            DEFAULT_FAILED_RATE_CRITICAL_BPS,
        )?;
        if failed_rate_warning_bps > 100_000 || failed_rate_critical_bps > 100_000 {
            return Err(AlertConfigError::OutOfRange(ALERT_FAILED_RATE_WARNING_ENV));
        }
        let failed_rate_min_samples = parse(
            ALERT_FAILED_RATE_MIN_SAMPLES_ENV,
            DEFAULT_FAILED_RATE_MIN_SAMPLES,
        )?;
        if failed_rate_min_samples == 0 {
            return Err(AlertConfigError::OutOfRange(
                ALERT_FAILED_RATE_MIN_SAMPLES_ENV,
            ));
        }
        let failed_rate_window_ms = parse(
            ALERT_FAILED_RATE_WINDOW_MS_ENV,
            DEFAULT_FAILED_RATE_WINDOW_MS,
        )?;
        if failed_rate_window_ms == 0 || failed_rate_window_ms > MAX_FAILED_RATE_WINDOW_MS {
            return Err(AlertConfigError::OutOfRange(
                ALERT_FAILED_RATE_WINDOW_MS_ENV,
            ));
        }
        let (artifact_quota_usage_warning_bps, artifact_quota_usage_critical_bps) = parse_pair(
            ALERT_ARTIFACT_QUOTA_WARNING_ENV,
            DEFAULT_ARTIFACT_QUOTA_WARNING_BPS,
            ALERT_ARTIFACT_QUOTA_CRITICAL_ENV,
            DEFAULT_ARTIFACT_QUOTA_CRITICAL_BPS,
        )?;
        if artifact_quota_usage_warning_bps > 100_000 || artifact_quota_usage_critical_bps > 100_000
        {
            return Err(AlertConfigError::OutOfRange(
                ALERT_ARTIFACT_QUOTA_WARNING_ENV,
            ));
        }
        Ok(Self {
            workers_offline_warning,
            workers_offline_critical,
            workers_stale_build_warning,
            workers_stale_build_critical,
            queue_backlog_warning,
            queue_backlog_critical,
            queue_oldest_age_warning_ms,
            queue_oldest_age_critical_ms,
            stuck_runs_warning,
            stuck_runs_critical,
            failed_rate_warning_bps,
            failed_rate_critical_bps,
            failed_rate_min_samples,
            failed_rate_window_ms,
            artifact_quota_usage_warning_bps,
            artifact_quota_usage_critical_bps,
        })
    }

    /// Loads thresholds from the process environment, falling back to defaults on errors.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_lookup(|name| std::env::var(name).ok()).unwrap_or_default()
    }

    /// Builds the bounded metrics query window used for the failed-rate alert.
    #[must_use]
    pub fn failed_rate_metrics_query(&self, now: Timestamp) -> MetricsQuery {
        let window_ms = i64::try_from(self.failed_rate_window_ms.min(MAX_FAILED_RATE_WINDOW_MS))
            .unwrap_or(i64::MAX);
        let from_ms = now.unix_millis().saturating_sub(window_ms);
        let from = Timestamp::from_unix_millis(from_ms).unwrap_or(now);
        MetricsQuery {
            from: Some(from),
            to: Some(now),
            bucket: Some(MetricsBucket::Hour),
            team_id: None,
        }
    }
}

/// Measurements consumed by the pure deterministic alert evaluator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertMeasurements {
    /// Database/readiness probe healthy.
    pub database_ready: bool,
    /// Artifact root writable probe healthy.
    pub artifact_root_writable: bool,
    /// Non-revoked offline/stale-heartbeat worker count.
    pub workers_offline: u64,
    /// Non-revoked stale-build worker count.
    pub workers_stale_build: u64,
    /// Queued command count.
    pub queue_backlog: u64,
    /// Oldest queued command age in milliseconds (`None` when queue empty).
    pub oldest_queued_age_ms: Option<u64>,
    /// Runs matching the stuck-run criteria.
    pub stuck_runs: u64,
    /// Failed runs in the failed-rate window.
    pub failed_runs: u64,
    /// Completed runs (succeeded+failed+cancelled) in the failed-rate window.
    pub completed_runs: u64,
    /// Highest project artifact quota usage in basis points (`None` when no limited quota/usage).
    pub artifact_quota_usage_bps: Option<u64>,
}

impl Default for AlertMeasurements {
    fn default() -> Self {
        Self {
            database_ready: true,
            artifact_root_writable: true,
            workers_offline: 0,
            workers_stale_build: 0,
            queue_backlog: 0,
            oldest_queued_age_ms: None,
            stuck_runs: 0,
            failed_runs: 0,
            completed_runs: 0,
            artifact_quota_usage_bps: None,
        }
    }
}

impl AlertMeasurements {
    /// Builds measurements from P3-08 read-model snapshots and storage/root probes.
    #[must_use]
    pub fn from_metrics(
        workers: &WorkerHealthSummaryView,
        queue: &QueueHealthView,
        runs: &RunMetricsView,
        database_ready: bool,
        artifact_root_writable: bool,
        artifact_quota_usage_bps: Option<u64>,
    ) -> Self {
        Self {
            database_ready,
            artifact_root_writable,
            workers_offline: workers.offline,
            workers_stale_build: workers.stale_build,
            queue_backlog: queue.commands.queued,
            oldest_queued_age_ms: queue.oldest_queued_age_ms,
            stuck_runs: queue.stuck_runs,
            failed_runs: runs.by_status.failed,
            completed_runs: runs.completed_runs,
            artifact_quota_usage_bps,
        }
    }

    /// Integer failed-run rate in basis points (0 when no completed runs).
    #[must_use]
    pub fn failed_rate_bps(&self) -> u64 {
        if self.completed_runs == 0 {
            return 0;
        }
        let numerator = u128::from(self.failed_runs) * 10_000;
        let value = numerator / u128::from(self.completed_runs);
        u64::try_from(value.min(u128::from(u64::MAX))).unwrap_or(u64::MAX)
    }
}

/// Evaluates a measured value against optional warning/critical thresholds.
#[must_use]
pub const fn state_for(
    measured: u64,
    warning: Option<u64>,
    critical: Option<u64>,
) -> OpsAlertState {
    if let Some(critical) = critical
        && measured >= critical
    {
        return OpsAlertState::Critical;
    }
    if let Some(warning) = warning
        && measured >= warning
    {
        return OpsAlertState::Warning;
    }
    OpsAlertState::Normal
}

#[allow(clippy::too_many_arguments)]
fn finding(
    kind: OpsAlertKind,
    measured_value: u64,
    unit: OpsAlertUnit,
    warning_threshold: Option<u64>,
    critical_threshold: Option<u64>,
    state: OpsAlertState,
    description: &str,
    now: Timestamp,
) -> OpsAlertView {
    OpsAlertView {
        kind,
        state,
        measured_value,
        unit,
        warning_threshold,
        critical_threshold,
        description: description.to_owned(),
        since: now,
        last_changed: now,
        evaluated_at: now,
    }
}

/// Pure deterministic alert evaluator over explicit measurements, thresholds and `now`.
///
/// Returns one finding per [`OpsAlertKind`] in deterministic declaration order. Empty/healthy
/// measurements produce all-`normal` findings. Transition timestamps returned here start at
/// `now`; apply them through [`AlertTracker`] for stable `since`/`last_changed` across calls.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn evaluate_alerts(
    measurements: &AlertMeasurements,
    thresholds: &AlertThresholds,
    now: Timestamp,
) -> Vec<OpsAlertView> {
    let mut findings = Vec::with_capacity(OpsAlertKind::ALL.len());

    let offline = measurements.workers_offline;
    findings.push(finding(
        OpsAlertKind::WorkersOffline,
        offline,
        OpsAlertUnit::Count,
        Some(thresholds.workers_offline_warning),
        Some(thresholds.workers_offline_critical),
        state_for(
            offline,
            Some(thresholds.workers_offline_warning),
            Some(thresholds.workers_offline_critical),
        ),
        "Non-revoked workers offline or with stale heartbeats.",
        now,
    ));

    let stale = measurements.workers_stale_build;
    findings.push(finding(
        OpsAlertKind::WorkersStaleBuild,
        stale,
        OpsAlertUnit::Count,
        Some(thresholds.workers_stale_build_warning),
        Some(thresholds.workers_stale_build_critical),
        state_for(
            stale,
            Some(thresholds.workers_stale_build_warning),
            Some(thresholds.workers_stale_build_critical),
        ),
        "Non-revoked workers reporting a stale build.",
        now,
    ));

    let backlog = measurements.queue_backlog;
    findings.push(finding(
        OpsAlertKind::QueueBacklog,
        backlog,
        OpsAlertUnit::Count,
        Some(thresholds.queue_backlog_warning),
        Some(thresholds.queue_backlog_critical),
        state_for(
            backlog,
            Some(thresholds.queue_backlog_warning),
            Some(thresholds.queue_backlog_critical),
        ),
        "Queued worker commands waiting to be claimed.",
        now,
    ));

    let oldest_age = measurements.oldest_queued_age_ms.unwrap_or(0);
    findings.push(finding(
        OpsAlertKind::QueueOldestAge,
        oldest_age,
        OpsAlertUnit::Milliseconds,
        Some(thresholds.queue_oldest_age_warning_ms),
        Some(thresholds.queue_oldest_age_critical_ms),
        state_for(
            oldest_age,
            Some(thresholds.queue_oldest_age_warning_ms),
            Some(thresholds.queue_oldest_age_critical_ms),
        ),
        "Age of the oldest queued worker command in milliseconds.",
        now,
    ));

    let stuck = measurements.stuck_runs;
    findings.push(finding(
        OpsAlertKind::StuckRuns,
        stuck,
        OpsAlertUnit::Count,
        Some(thresholds.stuck_runs_warning),
        Some(thresholds.stuck_runs_critical),
        state_for(
            stuck,
            Some(thresholds.stuck_runs_warning),
            Some(thresholds.stuck_runs_critical),
        ),
        "Active runs without a valid unexpired command lease.",
        now,
    ));

    let rate_bps = measurements.failed_rate_bps();
    let rate_state = if measurements.completed_runs < thresholds.failed_rate_min_samples {
        OpsAlertState::Normal
    } else {
        state_for(
            rate_bps,
            Some(thresholds.failed_rate_warning_bps),
            Some(thresholds.failed_rate_critical_bps),
        )
    };
    findings.push(finding(
        OpsAlertKind::FailedRate,
        rate_bps,
        OpsAlertUnit::BasisPoints,
        Some(thresholds.failed_rate_warning_bps),
        Some(thresholds.failed_rate_critical_bps),
        rate_state,
        "Failed run ratio over the recent evaluation window (basis points; requires minimum samples).",
        now,
    ));

    let db_not_ready = u64::from(!measurements.database_ready);
    findings.push(finding(
        OpsAlertKind::DatabaseNotReady,
        db_not_ready,
        OpsAlertUnit::Boolean,
        None,
        Some(1),
        if db_not_ready == 0 {
            OpsAlertState::Normal
        } else {
            OpsAlertState::Critical
        },
        "Database readiness probe failure (0 healthy, 1 failing).",
        now,
    ));

    let root_unwritable = u64::from(!measurements.artifact_root_writable);
    findings.push(finding(
        OpsAlertKind::ArtifactRootUnwritable,
        root_unwritable,
        OpsAlertUnit::Boolean,
        None,
        Some(1),
        if root_unwritable == 0 {
            OpsAlertState::Normal
        } else {
            OpsAlertState::Critical
        },
        "Artifact root writable probe failure (0 writable, 1 failing).",
        now,
    ));

    let quota_usage = measurements.artifact_quota_usage_bps.unwrap_or(0);
    findings.push(finding(
        OpsAlertKind::ArtifactQuotaUsage,
        quota_usage,
        OpsAlertUnit::BasisPoints,
        Some(thresholds.artifact_quota_usage_warning_bps),
        Some(thresholds.artifact_quota_usage_critical_bps),
        state_for(
            quota_usage,
            Some(thresholds.artifact_quota_usage_warning_bps),
            Some(thresholds.artifact_quota_usage_critical_bps),
        ),
        "Highest project artifact quota usage in basis points.",
        now,
    ));

    findings
}

/// Summarizes evaluated alerts into state counters and the highest state.
#[must_use]
pub fn summarize_alerts(alerts: &[OpsAlertView]) -> OpsAlertSummaryView {
    let mut summary = OpsAlertSummaryView {
        normal: 0,
        warning: 0,
        critical: 0,
        total: 0,
        highest: OpsAlertState::Normal,
    };
    for alert in alerts {
        summary.total = summary.total.saturating_add(1);
        match alert.state {
            OpsAlertState::Normal => summary.normal = summary.normal.saturating_add(1),
            OpsAlertState::Warning => {
                summary.warning = summary.warning.saturating_add(1);
                if summary.highest < OpsAlertState::Warning {
                    summary.highest = OpsAlertState::Warning;
                }
            }
            OpsAlertState::Critical => {
                summary.critical = summary.critical.saturating_add(1);
                summary.highest = OpsAlertState::Critical;
            }
        }
    }
    summary
}

#[derive(Debug, Clone, Copy)]
struct TrackedState {
    state: OpsAlertState,
    since: Timestamp,
    last_changed: Timestamp,
}

/// In-memory alert state tracker providing stable `since`/`last_changed` timestamps.
#[derive(Debug, Clone, Default)]
pub struct AlertTracker {
    states: Arc<Mutex<BTreeMap<OpsAlertKind, TrackedState>>>,
}

impl AlertTracker {
    /// Creates an empty tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies evaluated findings at `now`, preserving timestamps while states are unchanged and
    /// advancing `since`/`last_changed` only on state transitions.
    #[must_use]
    pub fn apply(&self, findings: Vec<OpsAlertView>, now: Timestamp) -> Vec<OpsAlertView> {
        let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
        let mut updated = Vec::with_capacity(findings.len());
        for mut finding in findings {
            let entry = states.entry(finding.kind);
            let tracked = match entry {
                std::collections::btree_map::Entry::Vacant(vacant) => {
                    let tracked = TrackedState {
                        state: finding.state,
                        since: now,
                        last_changed: now,
                    };
                    vacant.insert(tracked);
                    tracked
                }
                std::collections::btree_map::Entry::Occupied(mut occupied) => {
                    let current = occupied.get_mut();
                    if current.state != finding.state {
                        *current = TrackedState {
                            state: finding.state,
                            since: now,
                            last_changed: now,
                        };
                    }
                    *current
                }
            };
            finding.since = tracked.since;
            finding.last_changed = tracked.last_changed;
            finding.evaluated_at = now;
            updated.push(finding);
        }
        updated
    }

    /// Clears tracked state (test harness helper).
    pub fn clear(&self) {
        self.states
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

static GLOBAL_ALERT_TRACKER: OnceLock<AlertTracker> = OnceLock::new();

/// Returns the process-wide alert transition tracker.
#[must_use]
pub fn global_alert_tracker() -> &'static AlertTracker {
    GLOBAL_ALERT_TRACKER.get_or_init(AlertTracker::new)
}

/// Default recent-failed window constant re-exported for snapshot code/tests.
pub const SNAPSHOT_RECENT_FAILED_WINDOW_MS: u64 = OPS_RECENT_FAILED_WINDOW_MS;
