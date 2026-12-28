//! Expected platform build/update policy and stale-build/stale-renderer evaluation (P3-09).
//!
//! The pure comparison rules live in `atrium_contracts::updates`; this module loads the expected
//! platform configuration from server environment/config, evaluates registered workers, persists
//! the typed result in `worker_build_status`, emits `worker.stale_build` event/audit rows once per
//! transition and exposes a read snapshot for P3-08 Ops metrics.
//!
//! Environment keys (validated, values never echoed in errors):
//! - `ATRIUM_EXPECTED_COMMIT` (existing; full or short hex commit, validated here)
//! - `ATRIUM_EXPECTED_VERSION` (optional semver expected worker/platform version)
//! - `ATRIUM_EXPECTED_RENDERERS` (optional JSON array matching `RendererRegistration`)

use std::str::FromStr;

use atrium_contracts::ids::WorkerId;
use atrium_contracts::renderer::{RendererRegistration, renderer_registration_issues};
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    FIRST_PARTY_RENDERERS, Freshness, PlatformExpectation, StaleBuildEvaluation,
    StaleBuildSnapshot, StaleReason, WorkerBuildReport, WorkerStaleBuildView, evaluate_stale_build,
};
use atrium_core::redaction::RedactionConfig;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::http::timestamp_from_datetime;
use crate::config::ServerConfig;
use crate::queue::QueueActor;
use crate::queue::tx::{NewEvent, append_event_in_tx, record_audit_in_tx};
use crate::updates::error::UpdateError;

/// Environment variable holding the expected platform/worker version.
pub const EXPECTED_VERSION_ENV: &str = "ATRIUM_EXPECTED_VERSION";
/// Environment variable holding the expected renderer manifest JSON array.
pub const EXPECTED_RENDERERS_ENV: &str = "ATRIUM_EXPECTED_RENDERERS";
pub use crate::config::EXPECTED_COMMIT_ENV;

/// Expected platform configuration validation error (fixed messages; values never echoed).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExpectedConfigError {
    /// `ATRIUM_EXPECTED_COMMIT` is not a 7..=64 character hex commit.
    #[error("ATRIUM_EXPECTED_COMMIT must be 7..=64 hex characters")]
    InvalidCommit,
    /// `ATRIUM_EXPECTED_VERSION` is not a semantic version.
    #[error("ATRIUM_EXPECTED_VERSION must be a valid semantic version")]
    InvalidVersion,
    /// `ATRIUM_EXPECTED_RENDERERS` is not a valid bounded renderer manifest JSON array.
    #[error("ATRIUM_EXPECTED_RENDERERS must be a JSON array of renderer registrations")]
    InvalidRenderers,
}

/// Loads the expected platform policy from an explicit expected commit plus a lookup function.
///
/// This is the testable core that never reads process environment implicitly.
///
/// # Errors
///
/// Returns [`ExpectedConfigError`] when a configured value is malformed.
pub fn platform_expectation_from_lookup<F>(
    expected_commit: Option<&str>,
    lookup: F,
) -> Result<PlatformExpectation, ExpectedConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let commit_raw = expected_commit
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            lookup(EXPECTED_COMMIT_ENV)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        });
    let expected_commit = match commit_raw {
        Some(value) => {
            let lower = value.to_ascii_lowercase();
            if !(7..=64).contains(&lower.len())
                || !lower.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return Err(ExpectedConfigError::InvalidCommit);
            }
            Some(lower)
        }
        None => None,
    };
    let expected_version = match lookup(EXPECTED_VERSION_ENV)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        Some(value) => {
            if atrium_contracts::updates::SemVer::parse(&value).is_none() {
                return Err(ExpectedConfigError::InvalidVersion);
            }
            Some(value)
        }
        None => None,
    };
    let expected_renderers = match lookup(EXPECTED_RENDERERS_ENV)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    {
        Some(raw) => {
            let parsed: Vec<RendererRegistration> =
                serde_json::from_str(&raw).map_err(|_| ExpectedConfigError::InvalidRenderers)?;
            if parsed.is_empty() || !renderer_registration_issues(&parsed, "/renderers").is_empty()
            {
                return Err(ExpectedConfigError::InvalidRenderers);
            }
            parsed
        }
        None => Vec::new(),
    };
    Ok(PlatformExpectation {
        expected_version,
        expected_commit,
        expected_renderers,
    })
}

/// Returns the platform policy captured when the server configuration was loaded.
/// Retains the fallible API for callers outside the server.
///
/// # Errors
///
/// Invalid values are already rejected by [`ServerConfig::from_lookup`].
pub fn platform_expectation_from_env(
    config: &ServerConfig,
) -> Result<PlatformExpectation, ExpectedConfigError> {
    Ok(config.expected_platform().clone())
}

/// Loads the expected platform policy from process environment without a `ServerConfig`.
///
/// # Errors
///
/// Returns [`ExpectedConfigError`] when a configured value is malformed.
pub fn platform_expectation_from_process_env() -> Result<PlatformExpectation, ExpectedConfigError> {
    platform_expectation_from_lookup(None, |name| std::env::var(name).ok())
}

/// Validates the expectation configuration (startup wiring helper).
///
/// # Errors
///
/// Returns [`ExpectedConfigError`] when a configured value is malformed.
pub fn validate_expected_platform(
    expected_commit: Option<&str>,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<PlatformExpectation, ExpectedConfigError> {
    platform_expectation_from_lookup(expected_commit, lookup)
}

/// Parses persisted worker capabilities JSON into renderer registrations (missing/invalid -> empty).
#[must_use]
pub fn renderers_from_capabilities(capabilities: &Value) -> Vec<RendererRegistration> {
    // Older reports could contain contradictory adapters or unbounded protocol
    // arrays. Never persist a partial list or let a first match authorize work.
    let Some(value) = capabilities.get("renderers") else {
        return Vec::new();
    };
    if !value.as_array().is_some_and(|items| {
        items.len() <= FIRST_PARTY_RENDERERS.len()
            && items.iter().all(|item| {
                item.get("protocol_versions")
                    .and_then(Value::as_array)
                    .is_some_and(|versions| {
                        versions.len() <= atrium_contracts::renderer::MAX_RENDERER_PROTOCOLS
                    })
            })
    }) {
        return Vec::new();
    }
    Vec::<RendererRegistration>::deserialize(value)
        .ok()
        .filter(|items| renderer_registration_issues(items, "/renderers").is_empty())
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
struct WorkerBuildRow {
    id: Uuid,
    name: String,
    report: WorkerBuildReport,
}

// Apply this at ingestion and when reading rows written by older servers.
// An invalid version or commit stays invalid after redaction and cannot
// satisfy the configured SemVer or hex comparison.
pub(crate) fn worker_field(value: &str) -> String {
    RedactionConfig::default()
        .with_max_chars(128)
        .redact_text(value.trim())
}

fn map_worker_row(row: &sqlx::postgres::PgRow) -> Result<WorkerBuildRow, UpdateError> {
    let capabilities: Json<Value> = row.try_get("capabilities")?;
    Ok(WorkerBuildRow {
        id: row.try_get("id")?,
        name: worker_field(row.try_get("name")?),
        report: WorkerBuildReport {
            version: worker_field(row.try_get("version")?),
            build_commit: worker_field(row.try_get("build_commit")?),
            renderers: renderers_from_capabilities(&capabilities.0),
        },
    })
}

fn view_from_evaluation(
    worker: &WorkerBuildRow,
    evaluation: &StaleBuildEvaluation,
    evaluated_at: OffsetDateTime,
) -> Result<WorkerStaleBuildView, UpdateError> {
    Ok(WorkerStaleBuildView {
        worker_id: WorkerId::from_uuid(worker.id),
        name: worker.name.clone(),
        reported_version: worker.report.version.clone(),
        reported_build_commit: worker.report.build_commit.clone(),
        build_status: evaluation.build_status,
        renderer_status: evaluation.renderer_status,
        stale_build: evaluation.stale_build,
        stale_renderer: evaluation.stale_renderer,
        degraded: evaluation.degraded,
        design_render_allowed: evaluation.design_render_allowed,
        reasons: evaluation.reasons.clone(),
        evaluated_at: timestamp_from_datetime(evaluated_at)?,
    })
}

#[derive(Debug, Clone)]
struct PreviousBuildStatus {
    build_status: String,
    renderer_status: String,
    stale_build: bool,
    stale_renderer: bool,
    reasons: Value,
}

/// PostgreSQL-backed stale-build service and read model.
#[derive(Debug, Clone)]
pub struct StaleBuildService {
    pool: PgPool,
    expectation: PlatformExpectation,
}

impl StaleBuildService {
    /// Creates a service with an injected platform expectation.
    #[must_use]
    pub fn new(pool: PgPool, expectation: PlatformExpectation) -> Self {
        Self { pool, expectation }
    }

    /// Returns the configured platform expectation.
    #[must_use]
    pub const fn expectation(&self) -> &PlatformExpectation {
        &self.expectation
    }

    /// Returns the database pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    async fn load_worker(
        pool: &PgPool,
        worker_id: Uuid,
    ) -> Result<Option<WorkerBuildRow>, UpdateError> {
        let row = sqlx::query(
            "SELECT id, name, version, build_commit, capabilities FROM workers WHERE id = $1",
        )
        .bind(worker_id)
        .fetch_optional(pool)
        .await?;
        row.as_ref().map(map_worker_row).transpose()
    }

    async fn load_worker_for_update(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        worker_id: Uuid,
    ) -> Result<Option<WorkerBuildRow>, UpdateError> {
        let row = sqlx::query(
            "SELECT id, name, version, build_commit, capabilities FROM workers WHERE id = $1 FOR UPDATE",
        )
        .bind(worker_id)
        .fetch_optional(tx.as_mut())
        .await?;
        row.as_ref().map(map_worker_row).transpose()
    }

    /// Evaluates one worker at `now`, persists the typed evaluation and emits stale event/audit on
    /// a stale transition.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] when the worker does not exist or persistence fails.
    pub async fn evaluate_worker(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<WorkerStaleBuildView, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let worker = Self::load_worker_for_update(&mut tx, worker_id)
            .await?
            .ok_or(UpdateError::NotFound)?;
        let view = self.evaluate_locked(&mut tx, &worker, now).await?;
        tx.commit().await?;
        Ok(view)
    }

    async fn evaluate_locked(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        worker: &WorkerBuildRow,
        now: OffsetDateTime,
    ) -> Result<WorkerStaleBuildView, UpdateError> {
        let evaluation = Self::persist_locked(
            tx,
            worker.id,
            &worker.name,
            &worker.report,
            &self.expectation,
            now,
        )
        .await?;
        view_from_evaluation(worker, &evaluation, now)
    }

    /// Registration and heartbeat already hold the worker lock. Use exactly
    /// the fields returned by the write, including unchanged capabilities.
    #[allow(clippy::too_many_lines)]
    pub(crate) async fn persist_locked(
        tx: &mut Transaction<'_, Postgres>,
        worker_id: Uuid,
        name: &str,
        report: &WorkerBuildReport,
        expectation: &PlatformExpectation,
        now: OffsetDateTime,
    ) -> Result<StaleBuildEvaluation, UpdateError> {
        let previous = sqlx::query(
            "SELECT build_status, renderer_status, stale_build, stale_renderer, reasons \
             FROM worker_build_status WHERE worker_id = $1",
        )
        .bind(worker_id)
        .fetch_optional(tx.as_mut())
        .await?
        .map(|row| -> Result<PreviousBuildStatus, sqlx::Error> {
            let reasons: Json<Value> = row.try_get("reasons")?;
            Ok(PreviousBuildStatus {
                build_status: row.try_get("build_status")?,
                renderer_status: row.try_get("renderer_status")?,
                stale_build: row.try_get("stale_build")?,
                stale_renderer: row.try_get("stale_renderer")?,
                reasons: reasons.0,
            })
        })
        .transpose()?;

        let evaluation = evaluate_stale_build(report, expectation);
        let reasons_json = serde_json::to_value(&evaluation.reasons)
            .map_err(|_| UpdateError::Internal("stale_reasons_encode"))?;
        let should_emit = evaluation.degraded
            && previous.as_ref().is_none_or(|prev| {
                prev.stale_build != evaluation.stale_build
                    || prev.stale_renderer != evaluation.stale_renderer
                    || prev.build_status != evaluation.build_status.as_str()
                    || prev.renderer_status != evaluation.renderer_status.as_str()
                    || prev.reasons != reasons_json
            });

        sqlx::query(
            "INSERT INTO worker_build_status ( \
                 worker_id, reported_version, reported_build_commit, expected_version, \
                 expected_commit, build_status, renderer_status, stale_build, stale_renderer, \
                 degraded, design_render_allowed, reasons, renderers, expected_renderers, evaluated_at, updated_at \
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $15) \
             ON CONFLICT (worker_id) DO UPDATE SET \
                 reported_version = EXCLUDED.reported_version, \
                 reported_build_commit = EXCLUDED.reported_build_commit, \
                 expected_version = EXCLUDED.expected_version, \
                 expected_commit = EXCLUDED.expected_commit, \
                 build_status = EXCLUDED.build_status, \
                 renderer_status = EXCLUDED.renderer_status, \
                 stale_build = EXCLUDED.stale_build, \
                 stale_renderer = EXCLUDED.stale_renderer, \
                 degraded = EXCLUDED.degraded, \
                 design_render_allowed = EXCLUDED.design_render_allowed, \
                 reasons = EXCLUDED.reasons, \
                 renderers = EXCLUDED.renderers, \
                 expected_renderers = EXCLUDED.expected_renderers, \
                 evaluated_at = EXCLUDED.evaluated_at, \
                 updated_at = EXCLUDED.updated_at",
        )
        .bind(worker_id)
        .bind(&report.version)
        .bind(&report.build_commit)
        .bind(expectation.expected_version.as_deref())
        .bind(expectation.expected_commit.as_deref())
        .bind(evaluation.build_status.as_str())
        .bind(evaluation.renderer_status.as_str())
        .bind(evaluation.stale_build)
        .bind(evaluation.stale_renderer)
        .bind(evaluation.degraded)
        .bind(evaluation.design_render_allowed)
        .bind(Json(reasons_json))
        .bind(Json(&report.renderers))
        .bind(Json(&expectation.expected_renderers))
        .bind(now)
        .execute(tx.as_mut())
        .await?;

        sqlx::query(
            "UPDATE workers SET stale_build = $2, updated_at = GREATEST(updated_at, $3)
                     WHERE id = $1 AND stale_build IS DISTINCT FROM $2",
        )
        .bind(worker_id)
        .bind(evaluation.stale_build)
        .bind(now)
        .execute(tx.as_mut())
        .await?;

        if should_emit {
            let payload = json!({
                "worker_id": worker_id,
                "name": name,
                "version": report.version,
                "build_commit": report.build_commit,
                "status": "degraded",
                "stale_build": evaluation.stale_build,
                "stale_renderer": evaluation.stale_renderer,
                "degraded": evaluation.degraded,
                "design_render_allowed": evaluation.design_render_allowed,
                "build_status": evaluation.build_status.as_str(),
                "renderer_status": evaluation.renderer_status.as_str(),
                "expected_version": expectation.expected_version.as_deref(),
                "expected_commit": expectation.expected_commit.as_deref(),
                "reasons": evaluation.reasons,
            });
            let event = NewEvent::new(
                "worker.stale_build",
                None,
                QueueActor::Worker(worker_id),
                payload,
                now,
            )
            .with_links(None, None, Some(worker_id))
            .with_resource("worker", worker_id.to_string(), None);
            append_event_in_tx(tx, &event).await?;
            record_audit_in_tx(
                tx,
                QueueActor::Worker(worker_id),
                "worker.stale_build",
                None,
                "worker",
                worker_id,
                json!({
                    "stale_build": evaluation.stale_build,
                    "stale_renderer": evaluation.stale_renderer,
                    "degraded": evaluation.degraded,
                    "build_status": evaluation.build_status.as_str(),
                    "renderer_status": evaluation.renderer_status.as_str(),
                    "reason_count": evaluation.reasons.len(),
                }),
            )
            .await?;
        }
        Ok(evaluation)
    }

    /// Evaluates every registered worker at `now` (persisting transitions) and returns views.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/persistence failures.
    pub async fn evaluate_all(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<WorkerStaleBuildView>, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let views = self.evaluate_all_in_tx(&mut tx, now).await?;
        tx.commit().await?;
        Ok(views)
    }

    pub(super) async fn evaluate_all_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: OffsetDateTime,
    ) -> Result<Vec<WorkerStaleBuildView>, UpdateError> {
        // Take locks in the same order as scheduling, then retain the
        // original registration order for the response.
        let rows = sqlx::query(
            "SELECT * FROM (
                SELECT id, name, version, build_commit, capabilities, registered_at
                FROM workers ORDER BY id FOR UPDATE
             ) locked ORDER BY registered_at, id",
        )
        .fetch_all(tx.as_mut())
        .await?;
        let mut views = Vec::with_capacity(rows.len());
        for row in rows {
            views.push(
                self.evaluate_locked(tx, &map_worker_row(&row)?, now)
                    .await?,
            );
        }
        Ok(views)
    }

    /// Returns a read-only snapshot for P3-08 Ops metrics without mutating rows.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn snapshot(&self, now: OffsetDateTime) -> Result<StaleBuildSnapshot, UpdateError> {
        let rows = sqlx::query(
            "SELECT id, name, version, build_commit, capabilities FROM workers \
             ORDER BY name ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut workers = Vec::with_capacity(rows.len());
        for row in &rows {
            let worker = map_worker_row(row)?;
            let evaluation = evaluate_stale_build(&worker.report, &self.expectation);
            workers.push(view_from_evaluation(&worker, &evaluation, now)?);
        }
        Ok(StaleBuildSnapshot {
            server_time: timestamp_from_datetime(now)?,
            expected_version: self.expectation.expected_version.clone(),
            expected_commit: self.expectation.expected_commit.clone(),
            expected_renderers: self.expectation.expected_renderers.clone(),
            workers,
        })
    }

    /// Reads the persisted evaluation for a worker, if it was evaluated before.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] on database/timestamp failures.
    pub async fn persisted_status(
        &self,
        worker_id: Uuid,
    ) -> Result<Option<WorkerStaleBuildView>, UpdateError> {
        Self::persisted_status_on(&self.pool, worker_id).await
    }

    pub(crate) async fn persisted_status_on<'a>(
        executor: impl sqlx::Executor<'a, Database = Postgres>,
        worker_id: Uuid,
    ) -> Result<Option<WorkerStaleBuildView>, UpdateError> {
        let row = sqlx::query(
            "SELECT w.id, w.name, s.reported_version, s.reported_build_commit, s.build_status, s.renderer_status, \
                    s.stale_build, s.stale_renderer, s.degraded, s.design_render_allowed, \
                    s.reasons, s.evaluated_at \
             FROM worker_build_status s JOIN workers w ON w.id = s.worker_id \
             WHERE s.worker_id = $1",
        )
        .bind(worker_id)
        .fetch_optional(executor)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let reasons: Json<Value> = row.try_get("reasons")?;
        let safe_reasons = RedactionConfig::default()
            .with_max_chars(128)
            .redact_json_value(&reasons.0);
        let reasons: Vec<StaleReason> = serde_json::from_value(safe_reasons).unwrap_or_default();
        let build_status_raw: String = row.try_get("build_status")?;
        let renderer_status_raw: String = row.try_get("renderer_status")?;
        let evaluated_at: OffsetDateTime = row.try_get("evaluated_at")?;
        Ok(Some(WorkerStaleBuildView {
            worker_id: WorkerId::from_uuid(row.try_get("id")?),
            name: worker_field(row.try_get("name")?),
            reported_version: worker_field(row.try_get("reported_version")?),
            reported_build_commit: worker_field(row.try_get("reported_build_commit")?),
            build_status: Freshness::parse(&build_status_raw).unwrap_or(Freshness::Unknown),
            renderer_status: Freshness::parse(&renderer_status_raw).unwrap_or(Freshness::Unknown),
            stale_build: row.try_get("stale_build")?,
            stale_renderer: row.try_get("stale_renderer")?,
            degraded: row.try_get("degraded")?,
            design_render_allowed: row.try_get("design_render_allowed")?,
            reasons,
            evaluated_at: timestamp_from_datetime(evaluated_at)?,
        }))
    }

    /// Returns the live evaluation for one worker without mutating rows.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] when the worker is missing or the database fails.
    pub async fn preview_worker(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<WorkerStaleBuildView, UpdateError> {
        let worker = Self::load_worker(&self.pool, worker_id)
            .await?
            .ok_or(UpdateError::NotFound)?;
        let evaluation = evaluate_stale_build(&worker.report, &self.expectation);
        view_from_evaluation(&worker, &evaluation, now)
    }

    /// True when the worker may execute `design.render` (stale build/renderer blocks it).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError`] when the worker is missing or the database fails.
    pub async fn design_render_allowed(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<bool, UpdateError> {
        Ok(self
            .preview_worker(worker_id, now)
            .await?
            .design_render_allowed)
    }
}

/// Formats a stale-build snapshot as a bounded log-safe summary (used by diagnostics/tests).
#[must_use]
pub fn snapshot_summary(snapshot: &StaleBuildSnapshot) -> String {
    let stale = snapshot
        .workers
        .iter()
        .filter(|worker| worker.degraded)
        .count();
    format!(
        "workers={} degraded={} expected_commit={}",
        snapshot.workers.len(),
        stale,
        snapshot.expected_commit.as_deref().unwrap_or("unset")
    )
}

/// Parses a wire `Timestamp` from ISO string for tests/tools without panic.
#[must_use]
pub fn parse_timestamp(value: &str) -> Option<Timestamp> {
    Timestamp::from_str(value).ok()
}
