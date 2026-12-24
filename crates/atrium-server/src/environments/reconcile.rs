//! Background reconciliation loop for Environment Management deployments (AT-S16).
//!
//! The loop periodically polls active dispatched deployments and drains deferred automatic alpha
//! commits so an alpha rollout progresses unattended after checkout sync without requiring a user
//! to open the UI and press **Refresh status**. Transient provider status-observation failures are
//! not terminal: the deployment stays active and is retried on the next tick.

use std::time::Duration;

use tokio::task::JoinHandle;

use crate::AppState;
use crate::audit::redact_log_message;

use super::EnvironmentError;
use super::service::{EnvironmentReconciliationReport, reconcile_environment_deployments_once};

/// Environment variable configuring the automatic deployment reconciliation interval in
/// milliseconds. `0` disables the background sweep (useful for tests/one-shot tooling).
pub const ENVIRONMENT_RECONCILE_INTERVAL_ENV: &str = "ATRIUM_ENVIRONMENT_RECONCILE_INTERVAL_MS";
/// Default automatic reconciliation interval (15 seconds).
pub const DEFAULT_ENVIRONMENT_RECONCILE_INTERVAL_MS: u64 = 15_000;

/// Parses the reconciliation interval setting; `None`/empty uses the default, `0` disables
/// reconciliation.
#[must_use]
pub fn parse_reconcile_interval(raw: Option<&str>) -> Option<Duration> {
    match raw.map(str::trim) {
        None | Some("") => Some(Duration::from_millis(
            DEFAULT_ENVIRONMENT_RECONCILE_INTERVAL_MS,
        )),
        Some("0") => None,
        Some(value) => value
            .parse::<u64>()
            .ok()
            .map(|millis| Duration::from_millis(millis.max(1))),
    }
}

/// Reads the reconciliation interval from the process environment.
#[must_use]
pub fn reconcile_interval_from_env() -> Option<Duration> {
    let raw = std::env::var(ENVIRONMENT_RECONCILE_INTERVAL_ENV).ok();
    parse_reconcile_interval(raw.as_deref())
}

/// Runs one reconciliation sweep with the server clock.
///
/// # Errors
///
/// Returns [`EnvironmentError`] when the sweep cannot load reconciliation candidates from
/// PostgreSQL; per-environment failures are reported in the returned report.
pub async fn reconcile_once(
    state: &AppState,
) -> Result<EnvironmentReconciliationReport, EnvironmentError> {
    reconcile_environment_deployments_once(state).await
}

/// Spawns the periodic reconciliation loop unless disabled by configuration.
#[must_use]
pub fn spawn_reconciliation_loop(state: AppState) -> Option<JoinHandle<()>> {
    let interval = reconcile_interval_from_env()?;
    Some(spawn_reconciliation_loop_with_interval(state, interval))
}

/// Spawns the periodic reconciliation loop with an explicit interval.
#[must_use]
pub fn spawn_reconciliation_loop_with_interval(
    state: AppState,
    interval: Duration,
) -> JoinHandle<()> {
    let interval = interval.max(Duration::from_millis(1));
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match reconcile_once(&state).await {
                Ok(report)
                    if report.polled_deployments > 0
                        || report.alpha_deployments_dispatched > 0
                        || report.transient_failures > 0 =>
                {
                    tracing::debug!(
                        polled = report.polled_deployments,
                        updated = report.updated_deployments,
                        confirmed = report.confirmed_deployments,
                        transient_failures = report.transient_failures,
                        alpha_dispatched = report.alpha_deployments_dispatched,
                        "environment deployment reconciliation sweep completed"
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(
                        error = %redact_log_message(&error.to_string()),
                        "environment deployment reconciliation sweep failed"
                    );
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_parsing_default_disable_and_invalid() {
        assert_eq!(
            parse_reconcile_interval(None),
            Some(Duration::from_millis(
                DEFAULT_ENVIRONMENT_RECONCILE_INTERVAL_MS
            ))
        );
        assert_eq!(
            parse_reconcile_interval(Some("")),
            Some(Duration::from_secs(15))
        );
        assert_eq!(parse_reconcile_interval(Some("0")), None);
        assert_eq!(
            parse_reconcile_interval(Some("250")),
            Some(Duration::from_millis(250))
        );
        assert_eq!(parse_reconcile_interval(Some("not-a-number")), None);
    }
}
