//! Bounded live-preview session reaper (P9-10).
//!
//! Live preview sessions are short-lived rows in `design_preview_sessions`: at most one in-flight
//! or ready session per study, with a clamped TTL. The static sanitized variant snapshot stays the
//! default and fallback. This module owns the deterministic TTL/stale-start cleanup pass; it never
//! touches rows inside their TTL and never deletes history (stopped rows remain as audit history).

use std::time::Duration;

use sqlx::PgPool;
use time::{Duration as TimeDuration, OffsetDateTime};
use tokio::task::JoinHandle;

use crate::AppState;

/// Environment variable configuring the periodic live-preview reaper interval in milliseconds.
pub const LIVE_PREVIEW_REAPER_INTERVAL_ENV: &str = "ATRIUM_LIVE_PREVIEW_REAPER_INTERVAL_MS";
/// Default periodic reaper interval (60 seconds).
pub const DEFAULT_LIVE_PREVIEW_REAPER_INTERVAL_MS: u64 = 60_000;
/// A `starting` row older than this grace window is treated as a crashed/cancelled launch.
pub const LIVE_PREVIEW_STALE_STARTING_MINUTES: i64 = 10;

/// Parses the reaper interval setting; `None`/empty uses the default, `0` disables the sweep.
#[must_use]
pub fn parse_reaper_interval(raw: Option<&str>) -> Option<Duration> {
    match raw.map(str::trim) {
        None | Some("") => Some(Duration::from_millis(
            DEFAULT_LIVE_PREVIEW_REAPER_INTERVAL_MS,
        )),
        Some("0") => None,
        Some(value) => value
            .parse::<u64>()
            .ok()
            .map(|millis| Duration::from_millis(millis.max(1))),
    }
}

/// Reads the reaper interval from the process environment.
#[must_use]
pub fn reaper_interval_from_env() -> Option<Duration> {
    let raw = std::env::var(LIVE_PREVIEW_REAPER_INTERVAL_ENV).ok();
    parse_reaper_interval(raw.as_deref())
}

/// Stops every bounded live-preview session whose TTL elapsed or whose start is stale.
///
/// `stop_failed` rows are retried on every pass so a failed stop cannot leak a host instance. The
/// update is idempotent and only transitions active rows; stopped/failed history is untouched.
///
/// # Errors
///
/// Returns a database error when the sweep cannot access PostgreSQL.
pub async fn expire_live_preview_sessions(
    pool: &PgPool,
    now: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    let stale_start = now - TimeDuration::minutes(LIVE_PREVIEW_STALE_STARTING_MINUTES);
    let result = sqlx::query(
        "UPDATE design_preview_sessions \
         SET status = 'stopped', stopped_at = $1, updated_at = $1, \
             last_error = CASE \
                 WHEN status = 'stop_failed' AND last_error IS NULL THEN 'preview_stop_failed' \
                 ELSE last_error \
             END \
         WHERE status = 'stop_failed' \
            OR (status IN ('starting', 'ready') \
                AND (expires_at <= $1 \
                     OR (status = 'starting' AND started_at <= $2)))",
    )
    .bind(now)
    .bind(stale_start)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Runs one live-preview reaper pass using the server clock.
///
/// # Errors
///
/// Returns a database error when the sweep cannot access PostgreSQL.
pub async fn reap_once(state: &AppState) -> Result<u64, sqlx::Error> {
    expire_live_preview_sessions(state.pool(), state.auth().now()).await
}

/// Spawns the periodic live-preview reaper unless disabled by configuration.
#[must_use]
pub fn spawn_live_preview_reaper(state: AppState) -> Option<JoinHandle<()>> {
    let interval = reaper_interval_from_env()?;
    Some(tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            match reap_once(&state).await {
                Ok(expired) if expired > 0 => {
                    tracing::info!(expired, "live preview reaper sweep completed");
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(error = %error, "live preview reaper sweep failed");
                }
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaper_interval_defaults_disables_and_clamps() {
        assert_eq!(
            parse_reaper_interval(None),
            Some(Duration::from_millis(
                DEFAULT_LIVE_PREVIEW_REAPER_INTERVAL_MS
            ))
        );
        assert_eq!(
            parse_reaper_interval(Some(" ")),
            Some(Duration::from_secs(60))
        );
        assert_eq!(parse_reaper_interval(Some("0")), None);
        assert_eq!(
            parse_reaper_interval(Some("1")),
            Some(Duration::from_millis(1))
        );
        assert_eq!(parse_reaper_interval(Some("not-a-number")), None);
    }
}
