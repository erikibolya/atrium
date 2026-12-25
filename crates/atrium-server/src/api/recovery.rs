//! Periodic idempotent lease-expiry recovery sweep wiring (P2-01 sweep called from server main).
//!
//! `ATRIUM_LOOP_RECOVERY_INTERVAL_MS` configures the interval; `0` disables the background sweep
//! (useful for tests/one-shot tooling). The sweep itself is idempotent and safe under concurrent
//! workers; it releases expired leases without consuming task attempts.

use std::time::Duration;

use tokio::task::JoinHandle;

use crate::AppState;
use crate::audit::redact_log_message;
use crate::queue::{QueueError, QueueService, RecoveryReport};

/// Environment variable configuring the periodic lease recovery interval in milliseconds.
pub const LOOP_RECOVERY_INTERVAL_ENV: &str = "ATRIUM_LOOP_RECOVERY_INTERVAL_MS";
/// Default periodic lease recovery interval (30 seconds).
pub const DEFAULT_LOOP_RECOVERY_INTERVAL_MS: u64 = 30_000;

/// Parses the recovery interval setting; `None`/empty uses the default, `0` disables the sweep.
#[must_use]
pub fn parse_recovery_interval(raw: Option<&str>) -> Option<Duration> {
    match raw.map(str::trim) {
        None | Some("") => Some(Duration::from_millis(DEFAULT_LOOP_RECOVERY_INTERVAL_MS)),
        Some("0") => None,
        Some(value) => value
            .parse::<u64>()
            .ok()
            .map(|millis| Duration::from_millis(millis.max(1))),
    }
}

/// Reads the recovery interval from the process environment.
#[must_use]
pub fn recovery_interval_from_env() -> Option<Duration> {
    let raw = std::env::var(LOOP_RECOVERY_INTERVAL_ENV).ok();
    parse_recovery_interval(raw.as_deref())
}

/// Runs one idempotent expired-lease/stale-worker recovery sweep using the server clock.
///
/// # Errors
///
/// Returns [`QueueError`] when the sweep cannot access PostgreSQL.
pub async fn recover_once(state: &AppState) -> Result<RecoveryReport, QueueError> {
    QueueService::new(state.pool().clone())
        .recover_expired(state.auth().now())
        .await
}

/// Spawns the periodic recovery loop unless disabled by configuration.
#[must_use]
pub fn spawn_recovery_loop(state: AppState) -> Option<JoinHandle<()>> {
    let interval = recovery_interval_from_env()?;
    Some(tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match recover_once(&state).await {
                Ok(report)
                    if !report.recovered_commands.is_empty()
                        || !report.workers_marked_offline.is_empty() =>
                {
                    tracing::info!(
                        recovered_commands = report.recovered_commands.len(),
                        workers_marked_offline = report.workers_marked_offline.len(),
                        "lease recovery sweep completed"
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(
                        error = %redact_log_message(&error.to_string()),
                        "lease recovery sweep failed"
                    );
                }
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_parsing_default_disable_and_invalid() {
        assert_eq!(
            parse_recovery_interval(None),
            Some(Duration::from_millis(DEFAULT_LOOP_RECOVERY_INTERVAL_MS))
        );
        assert_eq!(
            parse_recovery_interval(Some("")),
            Some(Duration::from_secs(30))
        );
        assert_eq!(parse_recovery_interval(Some("0")), None);
        assert_eq!(
            parse_recovery_interval(Some("250")),
            Some(Duration::from_millis(250))
        );
        assert_eq!(parse_recovery_interval(Some("not-a-number")), None);
    }
}
