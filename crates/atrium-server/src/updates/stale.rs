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
use atrium_contracts::renderer::RendererRegistration;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::{
    Freshness, PlatformExpectation, StaleBuildEvaluation, StaleBuildSnapshot, StaleReason,
    WorkerBuildReport, WorkerStaleBuildView, evaluate_stale_build,
};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Row};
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
/// Environment variable holding the expected commit (mirrors server config).
pub const EXPECTED_COMMIT_ENV: &str = "ATRIUM_EXPECTED_COMMIT";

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
            if parsed.is_empty() || parsed.len() > 32 {
                return Err(ExpectedConfigError::InvalidRenderers);
            }
            let mut seen = std::collections::BTreeSet::new();
            for renderer in &parsed {
                if !seen.insert(renderer.name) {
                    return Err(ExpectedConfigError::InvalidRenderers);
                }
                if renderer.adapter_version.trim().is_empty()
                    || renderer.adapter_version.len() > 64
                    || renderer.protocol_versions.is_empty()
                    || renderer.protocol_versions.contains(&0)
                {
                    return Err(ExpectedConfigError::InvalidRenderers);
                }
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

/// Loads the expected platform policy from process environment and validated server config.
///
/// # Errors
///
/// Returns [`ExpectedConfigError`] when a configured value is malformed.
pub fn platform_expectation_from_env(
    config: &ServerConfig,
) -> Result<PlatformExpectation, ExpectedConfigError> {
    platform_expectation_from_lookup(config.expected_commit(), |name| std::env::var(name).ok())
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
    capabilities
        .get("renderers")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<RendererRegistration>>(value).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
struct WorkerBuildRow {
    id: Uuid,
    name: String,
    version: String,
    build_commit: String,
    capabilities: Value,
}

fn map_worker_row(row: &sqlx::postgres::PgRow) -> Result<WorkerBuildRow, UpdateError> {
    let capabilities: Json<Value> = row.try_get("capabilities")?;
    Ok(WorkerBuildRow {
        id: row.try_get("id")?,
        name: row.try_get("name")?,
        version: row.try_get("version")?,
        build_commit: row.try_get("build_commit")?,
        capabilities: capabilities.0,
    })
}

fn build_report(worker: &WorkerBuildRow) -> WorkerBuildReport {
    WorkerBuildReport {
        version: worker.version.clone(),
        build_commit: worker.build_commit.clone(),
        renderers: renderers_from_capabilities(&worker.capabilities),
    }
}

fn view_from_evaluation(
    worker: &WorkerBuildRow,
    evaluation: &StaleBuildEvaluation,
    evaluated_at: OffsetDateTime,
) -> Result<WorkerStaleBuildView, UpdateError> {
    Ok(WorkerStaleBuildView {
        worker_id: WorkerId::from_uuid(worker.id),
        name: worker.name.clone(),
        reported_version: worker.version.clone(),
        reported_build_commit: worker.build_commit.clone(),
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
    #[allow(clippy::too_many_lines)]
    pub async fn evaluate_worker(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<WorkerStaleBuildView, UpdateError> {
        let mut tx = self.pool.begin().await?;
        let worker = Self::load_worker_for_update(&mut tx, worker_id)
            .await?
            .ok_or(UpdateError::NotFound)?;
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

        let report = build_report(&worker);
        let evaluation = evaluate_stale_build(&report, &self.expectation);
        let reasons_json = serde_json::to_value(&evaluation.reasons)
            .map_err(|_| UpdateError::Internal("stale_reasons_encode"))?;
        let renderers_json =
            serde_json::to_value(renderers_from_capabilities(&worker.capabilities))
                .map_err(|_| UpdateError::Internal("stale_renderers_encode"))?;
        let reasons_changed = previous
            .as_ref()
            .is_none_or(|prev| prev.reasons != reasons_json);
        let stale_changed = previous.as_ref().is_none_or(|prev| {
            prev.stale_build != evaluation.stale_build
                || prev.stale_renderer != evaluation.stale_renderer
                || prev.build_status != evaluation.build_status.as_str()
                || prev.renderer_status != evaluation.renderer_status.as_str()
        });
        let now_is_stale = evaluation.stale_build || evaluation.stale_renderer;
        let should_emit = now_is_stale
            && match &previous {
                None => true,
                Some(prev) => {
                    prev.stale_build != evaluation.stale_build
                        || prev.stale_renderer != evaluation.stale_renderer
                        || prev.build_status != evaluation.build_status.as_str()
                        || prev.renderer_status != evaluation.renderer_status.as_str()
                        || reasons_changed
                }
            };

        sqlx::query(
            "INSERT INTO worker_build_status ( \
                 worker_id, reported_version, reported_build_commit, expected_version, \
                 expected_commit, build_status, renderer_status, stale_build, stale_renderer, \
                 degraded, design_render_allowed, reasons, renderers, evaluated_at, updated_at \
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14) \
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
                 evaluated_at = EXCLUDED.evaluated_at, \
                 updated_at = EXCLUDED.updated_at",
        )
        .bind(worker_id)
        .bind(&worker.version)
        .bind(&worker.build_commit)
        .bind(self.expectation.expected_version.as_deref())
        .bind(self.expectation.expected_commit.as_deref())
        .bind(evaluation.build_status.as_str())
        .bind(evaluation.renderer_status.as_str())
        .bind(evaluation.stale_build)
        .bind(evaluation.stale_renderer)
        .bind(evaluation.degraded)
        .bind(evaluation.design_render_allowed)
        .bind(Json(reasons_json.clone()))
        .bind(Json(renderers_json))
        .bind(now)
        .execute(tx.as_mut())
        .await?;

        sqlx::query("UPDATE workers SET stale_build = $2, updated_at = $3 WHERE id = $1")
            .bind(worker_id)
            .bind(evaluation.stale_build)
            .bind(now)
            .execute(tx.as_mut())
            .await?;

        if should_emit || (now_is_stale && stale_changed) {
            let payload = json!({
                "worker_id": worker_id,
                "name": worker.name,
                "version": worker.version,
                "build_commit": worker.build_commit,
                "status": if evaluation.degraded { "degraded" } else { "idle" },
                "stale_build": evaluation.stale_build,
                "stale_renderer": evaluation.stale_renderer,
                "degraded": evaluation.degraded,
                "design_render_allowed": evaluation.design_render_allowed,
                "build_status": evaluation.build_status.as_str(),
                "renderer_status": evaluation.renderer_status.as_str(),
                "expected_version": self.expectation.expected_version.as_deref(),
                "expected_commit": self.expectation.expected_commit.as_deref(),
                "reasons": evaluation.reasons,
            });
            let event = NewEvent::new(
                "worker.stale_build",
                None,
                QueueActor::Worker(worker_id),
                payload.clone(),
                now,
            )
            .with_links(None, None, Some(worker_id))
            .with_resource("worker", worker_id.to_string(), None);
            append_event_in_tx(&mut tx, &event).await?;
            record_audit_in_tx(
                &mut tx,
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
        tx.commit().await?;
        let view = view_from_evaluation(&worker, &evaluation, now)?;
        Ok(view)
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
        let ids: Vec<Uuid> =
            sqlx::query_scalar("SELECT id FROM workers ORDER BY registered_at ASC, id ASC")
                .fetch_all(&self.pool)
                .await?;
        let mut views = Vec::with_capacity(ids.len());
        for id in ids {
            views.push(self.evaluate_worker(id, now).await?);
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
            let evaluation = evaluate_stale_build(&build_report(&worker), &self.expectation);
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
        let row = sqlx::query(
            "SELECT w.id, w.name, w.version, w.build_commit, s.build_status, s.renderer_status, \
                    s.stale_build, s.stale_renderer, s.degraded, s.design_render_allowed, \
                    s.reasons, s.evaluated_at \
             FROM worker_build_status s JOIN workers w ON w.id = s.worker_id \
             WHERE s.worker_id = $1",
        )
        .bind(worker_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let reasons: Json<Value> = row.try_get("reasons")?;
        let reasons: Vec<StaleReason> = serde_json::from_value(reasons.0).unwrap_or_default();
        let build_status_raw: String = row.try_get("build_status")?;
        let renderer_status_raw: String = row.try_get("renderer_status")?;
        let evaluated_at: OffsetDateTime = row.try_get("evaluated_at")?;
        Ok(Some(WorkerStaleBuildView {
            worker_id: WorkerId::from_uuid(row.try_get("id")?),
            name: row.try_get("name")?,
            reported_version: row.try_get("version")?,
            reported_build_commit: row.try_get("build_commit")?,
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
        let evaluation = evaluate_stale_build(&build_report(&worker), &self.expectation);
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
