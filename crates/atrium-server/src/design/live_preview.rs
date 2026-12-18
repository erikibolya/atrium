//! Bounded live-preview session lifecycle and reaper (P9-10).
//!
//! Live preview sessions are short-lived rows in `design_preview_sessions`: at most one in-flight
//! or ready session per study, with a clamped TTL. The static sanitized variant snapshot stays the
//! default and fallback. This module owns the explicit-enablement host contract, bounded session
//! start/stop, and the deterministic TTL/stale-start cleanup pass. It never touches rows inside
//! their TTL and never deletes history (stopped rows remain as audit history).

use std::sync::Arc;
use std::time::Duration;

use atrium_contracts::ids::{DesignStudyId, DesignVariantId, LivePreviewSessionId};
use atrium_contracts::preview::{
    LivePreviewSessionStatus, LivePreviewSessionView, LivePreviewStatusView,
};
use serde_json::json;
use sqlx::{PgPool, Row};
use time::{Duration as TimeDuration, OffsetDateTime};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{database_error, timestamp_from_datetime};
use crate::design::live_preview_host::{
    DisabledLivePreviewHost, LivePreviewHost, LivePreviewHostResult, LivePreviewLaunchRequest,
    LivePreviewSettings,
};
use crate::error::{ApiError, ApiResult, ErrorCode};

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

/// Resolves live-preview settings and the concrete host for the current process environment.
#[must_use]
pub fn resolve_host_for_state(state: &AppState) -> (LivePreviewSettings, Arc<dyn LivePreviewHost>) {
    let preview = state.config().preview_config();
    let settings = LivePreviewSettings::from_env(&preview, state.config().database_url());
    let host = settings.clone().host();
    (settings, host)
}

/// Stops every bounded live-preview session whose TTL elapsed, whose start is stale, or whose
/// previous stop failed, calling the host to remove each instance first.
///
/// # Errors
///
/// Returns API database errors when the sweep cannot access PostgreSQL.
pub async fn reap_live_preview_sessions(
    pool: &PgPool,
    host: &dyn LivePreviewHost,
    now: OffsetDateTime,
) -> ApiResult<u64> {
    let stale_start = now - TimeDuration::minutes(LIVE_PREVIEW_STALE_STARTING_MINUTES);
    let rows = sqlx::query(
        "SELECT id, container_id, status FROM design_preview_sessions \
         WHERE status = 'stop_failed' \
            OR (status IN ('starting', 'ready') \
                AND (expires_at <= $1 \
                     OR (status = 'starting' AND started_at <= $2))) \
         ORDER BY started_at ASC, id ASC",
    )
    .bind(now)
    .bind(stale_start)
    .fetch_all(pool)
    .await
    .map_err(|error| database_error(&error))?;
    let mut stopped = 0_u64;
    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let container_id: Option<String> = row
            .try_get("container_id")
            .map_err(|_| ApiError::internal_error())?;
        let result = host.stop(container_id.as_deref()).await;
        if result.succeeded {
            let updated = sqlx::query(
                "UPDATE design_preview_sessions \
                 SET status = 'stopped', stopped_at = $2, updated_at = $2, \
                     last_error = CASE WHEN status = 'stop_failed' \
                         THEN COALESCE(last_error, 'preview_stop_failed') \
                         ELSE last_error END \
                 WHERE id = $1 AND status IN ('starting', 'ready', 'stop_failed')",
            )
            .bind(id)
            .bind(now)
            .execute(pool)
            .await
            .map_err(|error| database_error(&error))?;
            stopped = stopped.saturating_add(updated.rows_affected());
        } else {
            sqlx::query(
                "UPDATE design_preview_sessions \
                 SET status = 'stop_failed', stopped_at = NULL, \
                     last_error = 'preview_stop_failed', updated_at = $2 \
                 WHERE id = $1 AND status IN ('starting', 'ready', 'stop_failed')",
            )
            .bind(id)
            .bind(now)
            .execute(pool)
            .await
            .map_err(|error| database_error(&error))?;
        }
    }
    Ok(stopped)
}

/// Reaper helper for callers/tests without a configured concrete host (safe disabled host).
///
/// # Errors
///
/// Returns API database errors when the sweep cannot access PostgreSQL.
pub async fn expire_live_preview_sessions(pool: &PgPool, now: OffsetDateTime) -> ApiResult<u64> {
    reap_live_preview_sessions(pool, &DisabledLivePreviewHost, now).await
}

/// Runs one live-preview reaper pass with the configured host using the server clock.
///
/// # Errors
///
/// Returns API errors when the sweep cannot access PostgreSQL or update rows.
pub async fn reap_once(state: &AppState) -> ApiResult<u64> {
    let (_settings, host) = resolve_host_for_state(state);
    reap_live_preview_sessions(state.pool(), host.as_ref(), state.auth().now()).await
}

/// Loads the latest bounded live-preview session for one study in a project.
///
/// # Errors
///
/// Returns API database/corrupt-row errors.
pub async fn get_live_preview_status(
    pool: &PgPool,
    project_id: Uuid,
    study_id: Uuid,
    enabled: bool,
) -> ApiResult<LivePreviewStatusView> {
    let study_exists: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM design_studies WHERE id = $1 AND project_id = $2")
            .bind(study_id)
            .bind(project_id)
            .fetch_optional(pool)
            .await
            .map_err(|error| database_error(&error))?;
    if study_exists.is_none() {
        return Err(ApiError::not_found());
    }
    let row = sqlx::query(
        "SELECT s.id, s.study_id, s.variant_id, s.status, s.started_at, s.expires_at, \
                s.stopped_at, s.last_error \
         FROM design_preview_sessions s \
         JOIN design_studies ds ON ds.id = s.study_id \
         WHERE s.study_id = $1 AND ds.project_id = $2 \
         ORDER BY s.started_at DESC, s.id DESC LIMIT 1",
    )
    .bind(study_id)
    .bind(project_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| database_error(&error))?;
    let session = match row {
        None => None,
        Some(row) => {
            let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
            let study: Uuid = row
                .try_get("study_id")
                .map_err(|_| ApiError::internal_error())?;
            let variant: Uuid = row
                .try_get("variant_id")
                .map_err(|_| ApiError::internal_error())?;
            let status_raw: String = row
                .try_get("status")
                .map_err(|_| ApiError::internal_error())?;
            let status = LivePreviewSessionStatus::parse(&status_raw)
                .ok_or_else(ApiError::internal_error)?;
            let started_at: OffsetDateTime = row
                .try_get("started_at")
                .map_err(|_| ApiError::internal_error())?;
            let expires_at: OffsetDateTime = row
                .try_get("expires_at")
                .map_err(|_| ApiError::internal_error())?;
            let stopped_at: Option<OffsetDateTime> = row
                .try_get("stopped_at")
                .map_err(|_| ApiError::internal_error())?;
            let last_error: Option<String> = row
                .try_get("last_error")
                .map_err(|_| ApiError::internal_error())?;
            Some(LivePreviewSessionView {
                id: LivePreviewSessionId::from_uuid(id),
                study_id: DesignStudyId::from_uuid(study),
                variant_id: DesignVariantId::from_uuid(variant),
                status,
                started_at: timestamp_from_datetime(started_at)?,
                expires_at: timestamp_from_datetime(expires_at)?,
                stopped_at: stopped_at.map(timestamp_from_datetime).transpose()?,
                last_error,
                preview_url: None,
            })
        }
    };
    Ok(LivePreviewStatusView { enabled, session })
}

/// Starts (or joins) the single bounded live-preview session for one rendered/approved variant.
///
/// The study row is locked while checking/stopping any previous active session and inserting the
/// new `starting` row, so concurrent clicks cannot create two instances. The host launch happens
/// after commit so a crash leaves the deterministic `starting` row for the reaper.
///
/// # Errors
///
/// Returns not-found, conflict, dependency-unavailable or database errors.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
pub async fn start_live_preview_session(
    pool: &PgPool,
    host: &dyn LivePreviewHost,
    settings: &LivePreviewSettings,
    project_id: Uuid,
    study_id: Uuid,
    variant_id: Uuid,
    actor_account_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<LivePreviewStatusView> {
    if !settings.host_available() || !host.is_available() {
        return Err(ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview host is not available.",
        )
        .with_details(json!({
            "reason": "live_preview_host_unavailable",
            "enabled": true,
        })));
    }
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    let study_id_locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM design_studies WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(study_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    if study_id_locked.is_none() {
        return Err(ApiError::not_found());
    }
    let variant_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM design_variants WHERE id = $1 AND study_id = $2")
            .bind(variant_id)
            .bind(study_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| database_error(&error))?;
    let Some(variant_status) = variant_status else {
        return Err(ApiError::not_found());
    };
    if !matches!(variant_status.as_str(), "ready" | "approved") {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "The design variant is not rendered yet.",
        )
        .with_details(json!({ "reason": "variant_not_rendered" })));
    }
    let active = sqlx::query(
        "SELECT id, status, started_at, expires_at, container_id \
         FROM design_preview_sessions \
         WHERE study_id = $1 AND status IN ('starting', 'ready', 'stop_failed') \
         ORDER BY started_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(study_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(active) = active {
        let active_id: Uuid = active
            .try_get("id")
            .map_err(|_| ApiError::internal_error())?;
        let status: String = active
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let started_at: OffsetDateTime = active
            .try_get("started_at")
            .map_err(|_| ApiError::internal_error())?;
        let expires_at: OffsetDateTime = active
            .try_get("expires_at")
            .map_err(|_| ApiError::internal_error())?;
        let container_id: Option<String> = active
            .try_get("container_id")
            .map_err(|_| ApiError::internal_error())?;
        let still_launching = status == "starting"
            && expires_at > now
            && started_at > now - TimeDuration::minutes(LIVE_PREVIEW_STALE_STARTING_MINUTES);
        if (status == "ready" && expires_at > now) || still_launching {
            tx.commit().await.map_err(|error| database_error(&error))?;
            return get_live_preview_status(pool, project_id, study_id, true).await;
        }
        let stopped = host.stop(container_id.as_deref()).await;
        if !stopped.succeeded {
            sqlx::query(
                "UPDATE design_preview_sessions \
                 SET status = 'stop_failed', stopped_at = NULL, \
                     last_error = 'preview_stop_failed', updated_at = $2 \
                 WHERE id = $1",
            )
            .bind(active_id)
            .bind(now)
            .execute(&mut *tx)
            .await
            .map_err(|error| database_error(&error))?;
            tx.commit().await.map_err(|error| database_error(&error))?;
            return Err(ApiError::new(
                ErrorCode::DependencyUnavailable,
                "The previous preview instance could not be stopped.",
            )
            .with_details(json!({
                "reason": "preview_stop_failed",
                "enabled": true,
            })));
        }
        sqlx::query(
            "UPDATE design_preview_sessions \
             SET status = 'stopped', stopped_at = $2, updated_at = $2, \
                 last_error = COALESCE(last_error, 'preview_expired') \
             WHERE id = $1",
        )
        .bind(active_id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| database_error(&error))?;
    }
    let session_id = Uuid::now_v7();
    let container_name = format!("atrium-design-preview-{}", session_id.simple());
    let expires_at = now + settings.ttl();
    sqlx::query(
        "INSERT INTO design_preview_sessions \
         (id, study_id, variant_id, status, container_id, started_by, started_at, expires_at, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, 'starting', $4, $5, $6, $7, $6, $6)",
    )
    .bind(session_id)
    .bind(study_id)
    .bind(variant_id)
    .bind(&container_name)
    .bind(actor_account_id)
    .bind(now)
    .bind(expires_at)
    .execute(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    tx.commit().await.map_err(|error| database_error(&error))?;

    let request = LivePreviewLaunchRequest {
        session_id,
        project_id,
        study_id,
        variant_id,
        container_name: container_name.clone(),
    };
    let launched = host.start(&request).await;
    let updated_at = now;
    if !launched.succeeded {
        let cleaned = host.stop(Some(&container_name)).await.succeeded;
        let message = bounded_error(&launched);
        sqlx::query(
            "UPDATE design_preview_sessions \
             SET status = $2, stopped_at = $3, last_error = $4, updated_at = $5 \
             WHERE id = $1",
        )
        .bind(session_id)
        .bind(if cleaned { "failed" } else { "stop_failed" })
        .bind(cleaned.then_some(updated_at))
        .bind(if cleaned {
            message
        } else {
            "preview_stop_failed".to_owned()
        })
        .bind(updated_at)
        .execute(pool)
        .await
        .map_err(|error| database_error(&error))?;
        return Err(ApiError::new(
            ErrorCode::DependencyUnavailable,
            "Live preview host could not start the isolated preview.",
        )
        .with_details(json!({
            "reason": "live_preview_start_failed",
            "enabled": true,
        })));
    }
    let instance_id = launched
        .instance_id
        .clone()
        .unwrap_or_else(|| container_name.clone());
    let instance_url = launched.instance_url.clone();
    let saved = sqlx::query(
        "UPDATE design_preview_sessions \
         SET status = 'ready', container_id = $2, instance_url = $3, updated_at = $4 \
         WHERE id = $1",
    )
    .bind(session_id)
    .bind(&instance_id)
    .bind(&instance_url)
    .bind(now)
    .execute(pool)
    .await;
    if let Err(error) = saved {
        let cleaned = host.stop(Some(instance_id.as_str())).await.succeeded;
        let _ = sqlx::query(
            "UPDATE design_preview_sessions \
             SET status = $2, stopped_at = $3, last_error = $4, updated_at = $5 \
             WHERE id = $1",
        )
        .bind(session_id)
        .bind(if cleaned { "failed" } else { "stop_failed" })
        .bind(cleaned.then_some(now))
        .bind(if cleaned {
            "The preview session could not be saved."
        } else {
            "preview_stop_failed"
        })
        .bind(now)
        .execute(pool)
        .await;
        return Err(database_error(&error));
    }
    get_live_preview_status(pool, project_id, study_id, true).await
}

fn bounded_error(result: &LivePreviewHostResult) -> String {
    result
        .error
        .as_deref()
        .unwrap_or("The isolated preview instance did not start.")
        .chars()
        .take(300)
        .collect()
}

/// Stops the active bounded live-preview session for one study in a project (idempotent).
///
/// # Errors
///
/// Returns API database errors or not-found for a missing/foreign-project study.
pub async fn stop_live_preview_sessions(
    pool: &PgPool,
    host: &dyn LivePreviewHost,
    project_id: Uuid,
    study_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    let study_exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM design_studies WHERE id = $1 AND project_id = $2 FOR UPDATE",
    )
    .bind(study_id)
    .bind(project_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    if study_exists.is_none() {
        return Err(ApiError::not_found());
    }
    let active = sqlx::query(
        "SELECT id, container_id FROM design_preview_sessions \
         WHERE study_id = $1 AND status IN ('starting', 'ready', 'stop_failed') \
         ORDER BY started_at DESC, id DESC LIMIT 1 FOR UPDATE",
    )
    .bind(study_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(active) = active else {
        tx.commit().await.map_err(|error| database_error(&error))?;
        return Ok(());
    };
    let id: Uuid = active
        .try_get("id")
        .map_err(|_| ApiError::internal_error())?;
    let container_id: Option<String> = active
        .try_get("container_id")
        .map_err(|_| ApiError::internal_error())?;
    let stopped = host.stop(container_id.as_deref()).await;
    if stopped.succeeded {
        sqlx::query(
            "UPDATE design_preview_sessions \
             SET status = 'stopped', stopped_at = $2, updated_at = $2 \
             WHERE id = $1",
        )
        .bind(id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| database_error(&error))?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(())
    } else {
        sqlx::query(
            "UPDATE design_preview_sessions \
             SET status = 'stop_failed', stopped_at = NULL, \
                 last_error = 'preview_stop_failed', updated_at = $2 \
             WHERE id = $1",
        )
        .bind(id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| database_error(&error))?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Err(ApiError::new(
            ErrorCode::DependencyUnavailable,
            "The isolated preview instance could not be stopped.",
        )
        .with_details(json!({
            "reason": "preview_stop_failed",
            "enabled": true,
        })))
    }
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
