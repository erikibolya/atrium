//! Consistent read-only Ops snapshots: overview, version, runs, storage, workers and alerts.
//!
//! Every PostgreSQL read runs inside one repeatable-read, read-only transaction with an explicit
//! `now` supplied by the caller (never a hidden wall clock), so all sections of a response
//! describe the same database snapshot. Metrics/worker/queue accounting is delegated to the
//! P3-08 [`MetricsService`] read models; storage counts/quota/backup verification reuse P4-01
//! [`crate::artifacts::verify_backup`] and artifact store configuration; worker stale-build
//! freshness reuses the P3-09 [`StaleBuildService`] read model.
//!
//! All returned text is redacted and bounded (task/project/worker names, titles, event summary).
//! Responses never contain storage paths, storage keys, credentials, prompts or raw event
//! payloads.

use std::collections::HashSet;
use std::time::Instant;

use atrium_contracts::ops::{ComponentStatus, HealthChecks};
use atrium_contracts::ops::{
    OPS_RECENT_FAILED_WINDOW_MS, OPS_STUCK_RUN_CRITERIA, OpsAlertsView, OpsBackupVerificationView,
    OpsOverviewView, OpsProjectAllowlistView, OpsProjectStorageView, OpsQuotaView,
    OpsReadinessView, OpsRetentionConfigView, OpsRunListQuery, OpsRunSummaryView, OpsRunView,
    OpsRunsView, OpsStorageQuery, OpsStorageSummaryView, OpsStorageView,
    OpsTemporaryBoostSummaryView, OpsVersionView, OpsWorkerDetailView, ReadinessStatus,
};
use atrium_contracts::projects::ProjectStatus;
use atrium_contracts::time::Timestamp;
use atrium_contracts::updates::PlatformExpectation;
use atrium_contracts::validation::Validate;
use atrium_contracts::worker::{ToolchainInfo, WorkerCapabilities, WorkerDesiredState};
use serde_json::Value;
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::api::http::{
    CursorPosition, database_error, datetime_from_micros, datetime_from_timestamp, decode_cursor,
    encode_cursor, query_validation_failed, timestamp_from_datetime,
};
use crate::artifacts::{ArtifactStore, BackupVerificationReport, verify_backup};
use crate::error::{ApiError, ApiResult};
use crate::metrics::MetricsService;
use crate::metrics::service::set_repeatable_read_read_only;
use crate::observability::alerts::{
    AlertMeasurements, AlertThresholds, AlertTracker, evaluate_alerts, summarize_alerts,
};
use crate::observability::version::{runtime_view, version_view};
use crate::queue::{WorkerStatus, parse_failure_class, parse_failure_reason, parse_run_status};
use crate::supervisor::{SupervisorError, deploy_drain_active};
use crate::updates::StaleBuildService;
use crate::updates::UpdateJobService;

const DEFAULT_STORAGE_LIMIT: u32 = 20;
const DEFAULT_RUNS_LIMIT: u32 = 50;

/// PostgreSQL-backed read-only observability service (P7-01).
#[derive(Clone)]
pub struct ObservabilityService {
    pool: PgPool,
    config: crate::ServerConfig,
    artifact_store: ArtifactStore,
    started_at: Timestamp,
    thresholds: AlertThresholds,
    tracker: AlertTracker,
}

impl std::fmt::Debug for ObservabilityService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ObservabilityService")
            .field("started_at", &self.started_at)
            .field("thresholds", &self.thresholds)
            .finish_non_exhaustive()
    }
}

impl ObservabilityService {
    /// Creates a service over the shared pool, validated server config and artifact store.
    #[must_use]
    pub fn new(
        pool: PgPool,
        config: crate::ServerConfig,
        artifact_store: ArtifactStore,
        started_at: Timestamp,
    ) -> Self {
        Self {
            pool,
            config,
            artifact_store,
            started_at,
            thresholds: AlertThresholds::from_env(),
            tracker: crate::observability::alerts::global_alert_tracker().clone(),
        }
    }

    /// Overrides alert thresholds (tests/tools).
    #[must_use]
    pub const fn with_thresholds(mut self, thresholds: AlertThresholds) -> Self {
        self.thresholds = thresholds;
        self
    }

    /// Overrides the alert transition tracker (tests/tools).
    #[must_use]
    pub fn with_alert_tracker(mut self, tracker: AlertTracker) -> Self {
        self.tracker = tracker;
        self
    }

    /// Overrides the recorded process start timestamp (tests/tools).
    #[must_use]
    pub const fn with_started_at(mut self, started_at: Timestamp) -> Self {
        self.started_at = started_at;
        self
    }

    fn metrics_service(&self) -> MetricsService {
        let offline_after = Duration::milliseconds(
            i64::try_from(self.config.worker_offline_after_ms()).unwrap_or(i64::MAX / 2),
        );
        MetricsService::new(self.pool.clone())
            .with_expected_commit(self.config.expected_commit())
            .with_worker_offline_after(offline_after)
    }

    async fn begin_snapshot_tx(&self) -> ApiResult<Transaction<'_, Postgres>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        set_repeatable_read_read_only(&mut tx).await?;
        Ok(tx)
    }

    /// Loads the version/build/config snapshot.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope on database/timestamp failures.
    pub async fn load_version(&self, now: OffsetDateTime) -> ApiResult<OpsVersionView> {
        let now_ts = timestamp_from_datetime(now)?;
        let mut tx = self.begin_snapshot_tx().await?;
        let as_of_seq = load_global_seq_in_tx(tx.as_mut()).await?;
        let (migration_version, _) = load_migration_info_in_tx(tx.as_mut()).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(version_view(
            &self.config,
            self.artifact_store.config(),
            self.started_at,
            now_ts,
            as_of_seq,
            migration_version,
        ))
    }

    /// Loads the consistent Ops overview snapshot.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope on database/storage failures.
    #[allow(clippy::too_many_lines)]
    pub async fn load_overview(&self, now: OffsetDateTime) -> ApiResult<OpsOverviewView> {
        let now_ts = timestamp_from_datetime(now)?;
        let root_writable = self.artifact_store.check_writable().is_ok();
        let mut tx = self.begin_snapshot_tx().await?;
        let db_latency_ms = measure_db_latency_in_tx(tx.as_mut()).await?;
        let (migration_version, migrations_current) =
            load_migration_info_in_tx(tx.as_mut()).await?;
        let metrics_query = self.thresholds.failed_rate_metrics_query(now_ts);
        let metrics = self
            .metrics_service()
            .load_ops_metrics_in_tx(&mut tx, &metrics_query, now)
            .await?;
        let storage_summary =
            load_storage_summary_in_tx(tx.as_mut(), root_writable, self.artifact_store.config())
                .await?;
        let quota_usage_bps =
            load_storage_quota_usage_bps_in_tx(tx.as_mut(), self.artifact_store.config()).await?;
        let runs = load_run_summary_in_tx(tx.as_mut(), None, now, now_ts).await?;
        let temporary_boosts = load_temporary_boost_summary_in_tx(tx.as_mut(), now).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;

        let measurements = AlertMeasurements::from_metrics(
            &metrics.workers,
            &metrics.queue,
            &metrics.runs,
            true,
            root_writable,
            quota_usage_bps,
        );
        let findings = evaluate_alerts(&measurements, &self.thresholds, now_ts);
        let tracked = self.tracker.apply(findings, now_ts);
        let alert_summary = summarize_alerts(&tracked);

        let readiness = build_readiness(
            migrations_current,
            root_writable,
            db_latency_ms,
            migration_version,
        );
        let runtime = runtime_view(
            &self.config,
            self.artifact_store.config(),
            self.started_at,
            now_ts,
            migration_version,
        );
        Ok(OpsOverviewView {
            server_time: now_ts,
            as_of: now_ts,
            as_of_seq: metrics.as_of_seq,
            runtime,
            readiness,
            workers: metrics.workers,
            queue: metrics.queue,
            runs,
            storage: storage_summary,
            alerts: alert_summary,
            temporary_boosts,
        })
    }

    /// Loads the deterministic alert snapshot at explicit `now`.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope on database failures.
    pub async fn load_alerts(&self, now: OffsetDateTime) -> ApiResult<OpsAlertsView> {
        let now_ts = timestamp_from_datetime(now)?;
        let root_writable = self.artifact_store.check_writable().is_ok();
        let mut tx = self.begin_snapshot_tx().await?;
        let metrics_query = self.thresholds.failed_rate_metrics_query(now_ts);
        let metrics = self
            .metrics_service()
            .load_ops_metrics_in_tx(&mut tx, &metrics_query, now)
            .await?;
        let quota_usage_bps =
            load_storage_quota_usage_bps_in_tx(tx.as_mut(), self.artifact_store.config()).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        let measurements = AlertMeasurements::from_metrics(
            &metrics.workers,
            &metrics.queue,
            &metrics.runs,
            true,
            root_writable,
            quota_usage_bps,
        );
        let findings = evaluate_alerts(&measurements, &self.thresholds, now_ts);
        let items = self.tracker.apply(findings, now_ts);
        let summary = summarize_alerts(&items);
        Ok(OpsAlertsView {
            server_time: now_ts,
            as_of: now_ts,
            items,
            summary,
        })
    }

    /// Loads the bounded runs snapshot and optional category/project filter.
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope on validation, cursor or database failures.
    #[allow(clippy::too_many_lines)]
    pub async fn load_runs(
        &self,
        query: &OpsRunListQuery,
        now: OffsetDateTime,
    ) -> ApiResult<OpsRunsView> {
        query.validate().map_err(query_validation_failed)?;
        let now_ts = timestamp_from_datetime(now)?;
        let limit = query.limit.unwrap_or(DEFAULT_RUNS_LIMIT);
        let scope = runs_cursor_scope(query);
        let before = query
            .cursor
            .as_deref()
            .map(|cursor| decode_cursor(cursor, &scope))
            .transpose()?;
        let project_id = query
            .project_id
            .map(atrium_contracts::ids::ProjectId::as_uuid);
        let snapshot_ms = now_ts.unix_millis();
        let mut tx = self.begin_snapshot_tx().await?;
        let as_of_seq = load_global_seq_in_tx(tx.as_mut()).await?;
        let summary = load_run_summary_in_tx(tx.as_mut(), project_id, now, now_ts).await?;
        let category_clause = category_clause(query.category);
        let cursor_time = before
            .map(|position| datetime_from_micros(position.key))
            .transpose()?;
        let cursor_id = before.map(|position| position.id);
        let sql = format!(
            "SELECT r.id, r.task_id, r.attempt_number, r.status, r.failure_class, \
                    r.failure_reason, r.worker_id, r.started_at, r.finished_at, r.created_at, \
                    t.title AS task_title, t.project_id, p.name AS project_name, \
                    w.name AS worker_name, w.last_heartbeat_at, \
                    lease.id AS lease_id, lease.claimed_at AS lease_claimed_at, \
                    lease.deadline AS lease_expires_at, \
                    le.type AS last_event_type, le.occurred_at AS last_event_at, \
                    le.payload AS last_event_payload \
             FROM runs r \
             JOIN tasks t ON t.id = r.task_id \
             JOIN projects p ON p.id = t.project_id \
             LEFT JOIN workers w ON w.id = r.worker_id \
             LEFT JOIN LATERAL ( \
                 SELECT c.id, c.claimed_at, \
                        command_lease_deadline(c.lease_expires_at, c.lease_renewed_at, $7) AS deadline \
                 FROM worker_commands c \
                 WHERE c.run_id = r.id AND c.status IN ('claimed', 'running') \
                 ORDER BY (command_lease_deadline(c.lease_expires_at, c.lease_renewed_at, $7) > $2) DESC NULLS LAST, \
                          deadline DESC NULLS LAST, c.id DESC \
                 LIMIT 1 \
             ) lease ON TRUE \
             LEFT JOIN LATERAL ( \
                 SELECT e.type, e.occurred_at, e.payload \
                 FROM events e \
                 WHERE e.run_id = r.id \
                 ORDER BY e.seq DESC LIMIT 1 \
             ) le ON TRUE \
             WHERE ($1::uuid IS NULL OR t.project_id = $1) \
               AND {category_clause} \
               AND ($4::timestamptz IS NULL \
                    OR (r.created_at, r.id) < ($4::timestamptz, $5::uuid)) \
             ORDER BY r.created_at DESC, r.id DESC \
             LIMIT $6"
        );
        let limit_i64 = i64::from(limit).saturating_add(1);
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(project_id)
            .bind(now)
            .bind(
                now - Duration::milliseconds(
                    i64::try_from(OPS_RECENT_FAILED_WINDOW_MS).unwrap_or(i64::MAX / 2),
                ),
            )
            .bind(cursor_time)
            .bind(cursor_id)
            .bind(limit_i64)
            .bind(crate::queue::DEFAULT_LEASE_TTL)
            .fetch_all(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(map_run_row(row, now, snapshot_ms)?);
        }
        let has_more = items.len() > usize::try_from(limit).unwrap_or(usize::MAX);
        if has_more {
            items.truncate(usize::try_from(limit).unwrap_or(items.len()));
        }
        let next_cursor = if has_more {
            let last = items.last().ok_or_else(ApiError::internal_error)?;
            let created = datetime_from_timestamp(last.created_at)?;
            let position = CursorPosition {
                key: crate::api::http::datetime_micros(created)?,
                id: last.run_id.as_uuid(),
            };
            Some(encode_cursor(&scope, position)?)
        } else {
            None
        };
        Ok(OpsRunsView {
            server_time: now_ts,
            as_of: now_ts,
            as_of_seq,
            summary,
            stuck_criteria: OPS_STUCK_RUN_CRITERIA.to_owned(),
            items,
            next_cursor,
            has_more,
        })
    }

    /// Loads the storage snapshot (DB counts/usage/quota + P4-01 backup verification).
    ///
    /// # Errors
    ///
    /// Returns the shared API error envelope on validation, database or storage failures.
    pub async fn load_storage(
        &self,
        query: &OpsStorageQuery,
        now: OffsetDateTime,
    ) -> ApiResult<OpsStorageView> {
        query.validate().map_err(query_validation_failed)?;
        let now_ts = timestamp_from_datetime(now)?;
        let limit = query.limit.unwrap_or(DEFAULT_STORAGE_LIMIT);
        let root_writable = self.artifact_store.check_writable().is_ok();
        let mut tx = self.begin_snapshot_tx().await?;
        let as_of_seq = load_global_seq_in_tx(tx.as_mut()).await?;
        let summary =
            load_storage_summary_in_tx(tx.as_mut(), root_writable, self.artifact_store.config())
                .await?;
        let projects =
            load_project_storage_in_tx(tx.as_mut(), self.artifact_store.config(), limit).await?;
        let last_cleanup_at = load_last_cleanup_in_tx(tx.as_mut()).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        let report = verify_backup(&self.pool, &self.artifact_store).await?;
        let backup_verification = backup_verification_view(&report, now_ts);
        Ok(OpsStorageView {
            server_time: now_ts,
            as_of: now_ts,
            as_of_seq,
            summary,
            retention: retention_config(&self.artifact_store),
            last_cleanup_at,
            projects,
            backup_verification,
        })
    }

    /// Loads detailed safe worker information at explicit `now`.
    ///
    /// # Errors
    ///
    /// Returns `404 not_found` for unknown workers or the shared API error envelope on failures.
    #[allow(clippy::too_many_lines)]
    pub async fn load_worker_detail(
        &self,
        worker_id: Uuid,
        now: OffsetDateTime,
    ) -> ApiResult<OpsWorkerDetailView> {
        let now_ts = timestamp_from_datetime(now)?;
        let mut tx = self.begin_snapshot_tx().await?;
        let as_of_seq = load_global_seq_in_tx(tx.as_mut()).await?;
        let workers = self
            .metrics_service()
            .load_ops_workers_in_tx(&mut tx, now)
            .await?;
        let Some(health) = workers
            .workers
            .into_iter()
            .find(|worker| worker.worker_id.as_uuid() == worker_id)
        else {
            return Err(ApiError::not_found());
        };
        let extra = load_worker_extra_in_tx(tx.as_mut(), worker_id).await?;
        let allowlist = load_worker_project_allowlist_in_tx(tx.as_mut(), worker_id).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;

        let deploy_draining = deploy_drain_active(&self.pool).await.map_err(|error| {
            supervisor_error("deploy drain lookup failed", &error);
            ApiError::internal_error()
        })?;
        let stored_status =
            WorkerStatus::parse(&extra.stored_status).ok_or_else(ApiError::internal_error)?;
        let external = if health.revoked_at.is_some() || deploy_draining {
            WorkerDesiredState::Drain
        } else {
            match stored_status {
                WorkerStatus::Draining => WorkerDesiredState::Drain,
                WorkerStatus::Updating => WorkerDesiredState::Update,
                WorkerStatus::Idle
                | WorkerStatus::Busy
                | WorkerStatus::Degraded
                | WorkerStatus::Offline => WorkerDesiredState::Run,
            }
        };
        let decision = UpdateJobService::new(self.pool.clone())
            .heartbeat_state(worker_id, Some(external), now)
            .await
            .map_err(crate::updates::UpdateError::into_api_error)?;
        let build_status =
            StaleBuildService::new(self.pool.clone(), PlatformExpectation::default())
                .persisted_status(worker_id)
                .await
                .map_err(crate::updates::UpdateError::into_api_error)?;
        Ok(OpsWorkerDetailView {
            server_time: now_ts,
            as_of: now_ts,
            as_of_seq,
            expected_commit: workers.expected_commit,
            health,
            protocol_version: extra.protocol_version,
            desired_state: decision.desired_state,
            capabilities: parse_capabilities(&extra.capabilities),
            toolchains: parse_toolchains(&extra.toolchains, &extra.capabilities),
            capacity_labels: parse_capacity_labels(&extra.capabilities),
            capability_tags: extra.capability_tags,
            project_allowlist: allowlist,
            build_status,
        })
    }
}

fn supervisor_error(context: &'static str, error: &SupervisorError) {
    tracing::warn!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "{context}"
    );
}

fn build_readiness(
    migrations_current: bool,
    root_writable: bool,
    db_latency_ms: Option<u64>,
    migration_version: Option<u64>,
) -> OpsReadinessView {
    let migrations = if migrations_current {
        ComponentStatus::Ok
    } else {
        ComponentStatus::Failing
    };
    let artifact_store = if root_writable {
        ComponentStatus::Ok
    } else {
        ComponentStatus::Failing
    };
    let checks = HealthChecks {
        database: ComponentStatus::Ok,
        migrations,
        artifact_store,
    };
    let status = if migrations_current && root_writable {
        ReadinessStatus::Ready
    } else {
        ReadinessStatus::NotReady
    };
    OpsReadinessView {
        status,
        checks,
        db_latency_ms,
        migration_version,
        artifact_root_writable: root_writable,
    }
}

async fn measure_db_latency_in_tx(conn: &mut PgConnection) -> ApiResult<Option<u64>> {
    let started = Instant::now();
    let ok = sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(conn)
        .await
        .map(|_| ())
        .map_err(|error| database_error(&error));
    ok?;
    Ok(Some(
        u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    ))
}

async fn load_global_seq_in_tx(conn: &mut PgConnection) -> ApiResult<u64> {
    let seq: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0)::bigint FROM events")
        .fetch_one(conn)
        .await
        .map_err(|error| database_error(&error))?;
    u64::try_from(seq).map_err(|_| ApiError::internal_error())
}

async fn load_migration_info_in_tx(conn: &mut PgConnection) -> ApiResult<(Option<u64>, bool)> {
    let rows = match sqlx::query_as::<_, (i64, bool)>(
        "SELECT version, success FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(conn)
    .await
    {
        Ok(rows) => rows,
        Err(error) if is_undefined_table(&error) => return Ok((None, false)),
        Err(error) => return Err(database_error(&error)),
    };
    let mut failed = false;
    let mut applied: HashSet<i64> = HashSet::new();
    let mut max_version: Option<u64> = None;
    for (version, success) in rows {
        if success {
            applied.insert(version);
            if let Ok(version) = u64::try_from(version) {
                max_version = Some(max_version.map_or(version, |current| current.max(version)));
            }
        } else {
            failed = true;
        }
    }
    let expected = crate::db::migrations::embedded_versions();
    let current = !failed && expected.iter().all(|version| applied.contains(version));
    Ok((max_version, current))
}

fn is_undefined_table(error: &sqlx::Error) -> bool {
    matches!(
        error,
        sqlx::Error::Database(database_error)
            if database_error.code().as_deref() == Some("42P01")
    )
}

async fn load_storage_summary_in_tx(
    conn: &mut PgConnection,
    root_writable: bool,
    config: &crate::artifacts::ArtifactConfig,
) -> ApiResult<OpsStorageSummaryView> {
    let row = sqlx::query(
        "SELECT \
            COUNT(*)::bigint AS total_artifacts, \
            COUNT(*) FILTER (WHERE deleted_at IS NULL AND purged_at IS NULL)::bigint \
                AS active_artifacts, \
            COUNT(*) FILTER (WHERE deleted_at IS NOT NULL AND purged_at IS NULL)::bigint \
                AS soft_deleted_artifacts, \
            COUNT(*) FILTER (WHERE purged_at IS NOT NULL)::bigint AS purged_artifacts, \
            COALESCE(SUM(size_bytes) FILTER (WHERE purged_at IS NULL), 0)::bigint \
                AS total_metadata_bytes \
         FROM artifacts",
    )
    .fetch_one(conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(OpsStorageSummaryView {
        artifact_root_writable: root_writable,
        total_artifacts: row_u64(&row, "total_artifacts")?,
        active_artifacts: row_u64(&row, "active_artifacts")?,
        soft_deleted_artifacts: row_u64(&row, "soft_deleted_artifacts")?,
        purged_artifacts: row_u64(&row, "purged_artifacts")?,
        total_metadata_bytes: row_u64(&row, "total_metadata_bytes")?,
        total_quota: OpsQuotaView {
            max_bytes: config.total_max_bytes,
            max_count: config.total_max_count,
        },
    })
}

async fn load_project_storage_in_tx(
    conn: &mut PgConnection,
    config: &crate::artifacts::ArtifactConfig,
    limit: u32,
) -> ApiResult<Vec<OpsProjectStorageView>> {
    let rows = sqlx::query(
        "WITH usage AS ( \
            SELECT project_id, COUNT(*)::bigint AS artifact_count, \
                   COALESCE(SUM(size_bytes), 0)::bigint AS total_bytes \
            FROM artifacts WHERE purged_at IS NULL GROUP BY project_id \
         ) \
         SELECT p.id, p.name, \
                COALESCE(u.artifact_count, 0)::bigint AS artifact_count, \
                COALESCE(u.total_bytes, 0)::bigint AS total_bytes, \
                q.max_bytes AS quota_max_bytes, q.max_count AS quota_max_count \
         FROM projects p \
         LEFT JOIN usage u ON u.project_id = p.id \
         LEFT JOIN project_artifact_quotas q ON q.project_id = p.id \
         WHERE p.deleted_at IS NULL \
         ORDER BY COALESCE(u.total_bytes, 0) DESC, COALESCE(u.artifact_count, 0) DESC, \
                  p.id ASC \
         LIMIT $1",
    )
    .bind(i64::from(limit))
    .fetch_all(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut projects = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(|error| database_error(&error))?;
        let name: String = row
            .try_get("name")
            .map_err(|error| database_error(&error))?;
        let artifact_count = row_u64(row, "artifact_count")?;
        let total_bytes = row_u64(row, "total_bytes")?;
        let override_bytes: Option<i64> = row
            .try_get("quota_max_bytes")
            .map_err(|error| database_error(&error))?;
        let override_count: Option<i64> = row
            .try_get("quota_max_count")
            .map_err(|error| database_error(&error))?;
        let quota = OpsQuotaView {
            max_bytes: override_bytes
                .and_then(|value| u64::try_from(value).ok())
                .or(config.project_max_bytes),
            max_count: override_count
                .and_then(|value| u64::try_from(value).ok())
                .or(config.project_max_count),
        };
        let bytes_usage_bps = usage_bps(total_bytes, quota.max_bytes);
        let count_usage_bps = usage_bps(artifact_count, quota.max_count);
        let over_quota = quota.max_bytes.is_some_and(|limit| total_bytes > limit)
            || quota.max_count.is_some_and(|limit| artifact_count > limit);
        projects.push(OpsProjectStorageView {
            project_id: atrium_contracts::ids::ProjectId::from_uuid(id),
            project_name: redact_bounded(&name, 200),
            artifact_count,
            total_bytes,
            quota,
            bytes_usage_bps,
            count_usage_bps,
            over_quota,
        });
    }
    Ok(projects)
}

async fn load_storage_quota_usage_bps_in_tx(
    conn: &mut PgConnection,
    config: &crate::artifacts::ArtifactConfig,
) -> ApiResult<Option<u64>> {
    let default_bytes = config
        .project_max_bytes
        .map(|value| i64::try_from(value).unwrap_or(i64::MAX));
    let default_count = config
        .project_max_count
        .map(|value| i64::try_from(value).unwrap_or(i64::MAX));
    let row = sqlx::query(
        "WITH usage AS ( \
            SELECT project_id, COUNT(*)::bigint AS artifact_count, \
                   COALESCE(SUM(size_bytes), 0)::bigint AS total_bytes \
            FROM artifacts WHERE purged_at IS NULL GROUP BY project_id \
         ), joined AS ( \
            SELECT COALESCE(u.total_bytes, 0)::bigint AS total_bytes, \
                   COALESCE(u.artifact_count, 0)::bigint AS artifact_count, \
                   COALESCE(q.max_bytes, $1::bigint) AS max_bytes, \
                   COALESCE(q.max_count, $2::bigint) AS max_count \
            FROM projects p \
            LEFT JOIN usage u ON u.project_id = p.id \
            LEFT JOIN project_artifact_quotas q ON q.project_id = p.id \
            WHERE p.deleted_at IS NULL \
         ), ratios AS ( \
            SELECT CASE \
                     WHEN max_bytes IS NULL THEN 0 \
                     WHEN max_bytes <= 0 THEN \
                         CASE WHEN total_bytes = 0 THEN 0 ELSE 1000000 END \
                     ELSE LEAST((total_bytes::numeric * 10000 / max_bytes)::bigint, 1000000) \
                   END AS bytes_bps, \
                   CASE \
                     WHEN max_count IS NULL THEN 0 \
                     WHEN max_count <= 0 THEN \
                         CASE WHEN artifact_count = 0 THEN 0 ELSE 1000000 END \
                     ELSE LEAST((artifact_count::numeric * 10000 / max_count)::bigint, 1000000) \
                   END AS count_bps, \
                   (max_bytes IS NOT NULL OR max_count IS NOT NULL) AS limited \
            FROM joined \
         ) \
         SELECT COALESCE(MAX(GREATEST(bytes_bps, count_bps)), 0)::bigint AS max_bps, \
                COALESCE(BOOL_OR(limited), false) AS has_limited \
         FROM ratios",
    )
    .bind(default_bytes)
    .bind(default_count)
    .fetch_one(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let has_limited: bool = row
        .try_get("has_limited")
        .map_err(|error| database_error(&error))?;
    if !has_limited {
        return Ok(None);
    }
    let max_bps = row_u64(&row, "max_bps")?;
    Ok(Some(max_bps))
}

async fn load_last_cleanup_in_tx(conn: &mut PgConnection) -> ApiResult<Option<Timestamp>> {
    let created: Option<OffsetDateTime> = sqlx::query_scalar(
        "SELECT MAX(created_at) FROM audit_events WHERE action = 'artifact.cleanup'",
    )
    .fetch_one(conn)
    .await
    .map_err(|error| database_error(&error))?;
    created.map(timestamp_from_datetime).transpose()
}

fn usage_bps(used: u64, limit: Option<u64>) -> Option<u64> {
    let limit = limit?;
    if limit == 0 {
        return Some(if used == 0 { 0 } else { 1_000_000 });
    }
    let ratio = u128::from(used) * 10_000 / u128::from(limit);
    Some(u64::try_from(ratio.min(1_000_000)).unwrap_or(1_000_000))
}

fn retention_config(store: &ArtifactStore) -> OpsRetentionConfigView {
    let config = store.config();
    OpsRetentionConfigView {
        soft_delete_grace_seconds: config.soft_delete_grace_seconds,
        tombstone_retention_seconds: config.tombstone_retention_seconds,
        default_retention_seconds: config.default_retention_seconds,
        orphan_temp_max_age_seconds: config.orphan_temp_max_age_seconds,
    }
}

fn backup_verification_view(
    report: &BackupVerificationReport,
    verified_at: Timestamp,
) -> OpsBackupVerificationView {
    OpsBackupVerificationView {
        verified_at,
        healthy: report.is_healthy(),
        total_artifacts: report.total_artifacts,
        active_artifacts: report.active_artifacts,
        soft_deleted_artifacts: report.soft_deleted_artifacts,
        purged_artifacts: report.purged_artifacts,
        total_metadata_bytes: report.total_metadata_bytes,
        referenced_blobs: report.referenced_blobs,
        verified_blobs: report.verified_blobs,
        missing_blobs: report.missing_blobs,
        hash_mismatches: report.hash_mismatches,
        size_mismatches: report.size_mismatches,
        unsafe_blobs: report.unsafe_blobs,
        stored_blobs: report.stored_blobs,
        stored_bytes: report.stored_bytes,
        orphan_blobs: report.orphan_blobs,
        orphan_bytes: report.orphan_bytes,
        temp_files: report.temp_files,
    }
}

async fn load_run_summary_in_tx(
    conn: &mut PgConnection,
    project_id: Option<Uuid>,
    now: OffsetDateTime,
    _now_ts: Timestamp,
) -> ApiResult<OpsRunSummaryView> {
    let recent_cutoff = now
        - Duration::milliseconds(
            i64::try_from(OPS_RECENT_FAILED_WINDOW_MS).unwrap_or(i64::MAX / 2),
        );
    let row = sqlx::query(
        "SELECT \
            COUNT(*) FILTER (WHERE r.status IN ('starting', 'running'))::bigint AS active, \
            COUNT(*) FILTER ( \
                WHERE r.status IN ('starting', 'running') \
                  AND NOT EXISTS ( \
                      SELECT 1 FROM worker_commands c \
                      WHERE c.run_id = r.id AND c.status IN ('claimed', 'running') \
                        AND command_lease_deadline(c.lease_expires_at, c.lease_renewed_at, $4) > $2 \
                  ) \
            )::bigint AS stuck, \
            COUNT(*) FILTER (WHERE r.status = 'waiting_for_approval')::bigint \
                AS awaiting_review, \
            COUNT(*) FILTER ( \
                WHERE r.status = 'failed' \
                  AND COALESCE(r.finished_at, r.updated_at) >= $3 \
            )::bigint AS recent_failed, \
            (SELECT COUNT(*)::bigint FROM worker_commands c \
             WHERE c.status IN ('claimed', 'running') \
               AND (c.lease_expires_at IS NULL OR command_lease_deadline(c.lease_expires_at, c.lease_renewed_at, $4) <= $2) \
               AND ($1::uuid IS NULL OR c.project_id = $1)) AS expired_leases \
         FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE ($1::uuid IS NULL OR t.project_id = $1)",
    )
    .bind(project_id)
    .bind(now)
    .bind(recent_cutoff)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_one(conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(OpsRunSummaryView {
        active: row_u64(&row, "active")?,
        stuck: row_u64(&row, "stuck")?,
        awaiting_review: row_u64(&row, "awaiting_review")?,
        recent_failed: row_u64(&row, "recent_failed")?,
        recent_failed_window_ms: OPS_RECENT_FAILED_WINDOW_MS,
        expired_leases: row_u64(&row, "expired_leases")?,
    })
}

fn category_clause(category: Option<atrium_contracts::ops::OpsRunCategory>) -> &'static str {
    match category {
        None => {
            "((r.status IN ('starting', 'running')) \
                 OR r.status = 'waiting_for_approval' \
                 OR (r.status = 'failed' \
                     AND COALESCE(r.finished_at, r.updated_at) >= $3))"
        }
        Some(atrium_contracts::ops::OpsRunCategory::Active) => {
            "r.status IN ('starting', 'running')"
        }
        Some(atrium_contracts::ops::OpsRunCategory::Stuck) => {
            "r.status IN ('starting', 'running') \
             AND NOT EXISTS ( \
                 SELECT 1 FROM worker_commands c2 \
                 WHERE c2.run_id = r.id AND c2.status IN ('claimed', 'running') \
                   AND command_lease_deadline(c2.lease_expires_at, c2.lease_renewed_at, $7) > $2 \
             )"
        }
        Some(atrium_contracts::ops::OpsRunCategory::AwaitingReview) => {
            "r.status = 'waiting_for_approval'"
        }
        Some(atrium_contracts::ops::OpsRunCategory::RecentFailed) => {
            "r.status = 'failed' AND COALESCE(r.finished_at, r.updated_at) >= $3"
        }
    }
}

fn runs_cursor_scope(query: &OpsRunListQuery) -> String {
    let category = query
        .category
        .map_or_else(|| "all".to_owned(), |category| category.as_str().to_owned());
    let project = query
        .project_id
        .map_or_else(|| "all".to_owned(), |project_id| project_id.to_string());
    format!("ops_runs:v1:{category}:{project}")
}

#[allow(clippy::too_many_lines)]
fn map_run_row(
    row: &sqlx::postgres::PgRow,
    now: OffsetDateTime,
    now_ms: i64,
) -> ApiResult<OpsRunView> {
    let run_id: Uuid = row.try_get("id").map_err(|error| database_error(&error))?;
    let task_id: Uuid = row
        .try_get("task_id")
        .map_err(|error| database_error(&error))?;
    let attempt_raw: i32 = row
        .try_get("attempt_number")
        .map_err(|error| database_error(&error))?;
    let attempt_number = u32::try_from(attempt_raw).map_err(|_| ApiError::internal_error())?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|error| database_error(&error))?;
    let status = parse_run_status(&status_raw).ok_or_else(ApiError::internal_error)?;
    let failure_class_raw: Option<String> = row
        .try_get("failure_class")
        .map_err(|error| database_error(&error))?;
    let failure_reason_raw: Option<String> = row
        .try_get("failure_reason")
        .map_err(|error| database_error(&error))?;
    let failure_class = failure_class_raw
        .as_deref()
        .map(|raw| parse_failure_class(raw).ok_or_else(ApiError::internal_error))
        .transpose()?;
    let failure_reason = failure_reason_raw
        .as_deref()
        .map(|raw| parse_failure_reason(raw).ok_or_else(ApiError::internal_error))
        .transpose()?;
    let worker_id_raw: Option<Uuid> = row
        .try_get("worker_id")
        .map_err(|error| database_error(&error))?;
    let started_at: Option<OffsetDateTime> = row
        .try_get("started_at")
        .map_err(|error| database_error(&error))?;
    let finished_at: Option<OffsetDateTime> = row
        .try_get("finished_at")
        .map_err(|error| database_error(&error))?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|error| database_error(&error))?;
    let task_title: String = row
        .try_get("task_title")
        .map_err(|error| database_error(&error))?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|error| database_error(&error))?;
    let project_name: String = row
        .try_get("project_name")
        .map_err(|error| database_error(&error))?;
    let worker_name: Option<String> = row
        .try_get("worker_name")
        .map_err(|error| database_error(&error))?;
    let worker_last_heartbeat_at: Option<OffsetDateTime> = row
        .try_get("last_heartbeat_at")
        .map_err(|error| database_error(&error))?;
    let lease_id_raw: Option<Uuid> = row
        .try_get("lease_id")
        .map_err(|error| database_error(&error))?;
    let lease_claimed_at: Option<OffsetDateTime> = row
        .try_get("lease_claimed_at")
        .map_err(|error| database_error(&error))?;
    let lease_expires_at: Option<OffsetDateTime> = row
        .try_get("lease_expires_at")
        .map_err(|error| database_error(&error))?;
    let last_event_type: Option<String> = row
        .try_get("last_event_type")
        .map_err(|error| database_error(&error))?;
    let last_event_at: Option<OffsetDateTime> = row
        .try_get("last_event_at")
        .map_err(|error| database_error(&error))?;
    let last_event_payload: Option<Json<Value>> = row
        .try_get("last_event_payload")
        .map_err(|error| database_error(&error))?;

    let now_ms_i128 = i128::from(now_ms);
    let worker_heartbeat_age_ms = worker_last_heartbeat_at
        .map(|heartbeat| age_ms(now_ms_i128, i128::from(offset_millis(heartbeat))));
    let active_lease = lease_id_raw.filter(|_| lease_expires_at.is_some_and(|expiry| expiry > now));
    let lease_expired =
        lease_id_raw.is_some() && lease_expires_at.is_some_and(|expiry| expiry <= now);
    let is_active_status = matches!(
        status,
        atrium_core::RunStatus::Starting | atrium_core::RunStatus::Running
    );
    let stuck = is_active_status && active_lease.is_none();
    let awaiting_review = matches!(status, atrium_core::RunStatus::WaitingForApproval);
    let lease_age_ms =
        lease_claimed_at.map(|claimed| age_ms(now_ms_i128, i128::from(offset_millis(claimed))));
    let last_event_summary = last_event_payload
        .as_ref()
        .and_then(|payload| extract_event_summary(&payload.0));
    Ok(OpsRunView {
        run_id: atrium_contracts::ids::RunId::from_uuid(run_id),
        task_id: atrium_contracts::ids::TaskId::from_uuid(task_id),
        task_title: redact_bounded(&task_title, 200),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
        project_name: redact_bounded(&project_name, 200),
        status: status.into(),
        failure_class: failure_class.map(Into::into),
        failure_reason: failure_reason.map(Into::into),
        attempt_number,
        worker_id: worker_id_raw.map(atrium_contracts::ids::WorkerId::from_uuid),
        worker_name: worker_name.map(|name| redact_bounded(&name, 200)),
        worker_last_heartbeat_at: worker_last_heartbeat_at
            .map(timestamp_from_datetime)
            .transpose()?,
        worker_heartbeat_age_ms,
        lease_id: lease_id_raw.map(atrium_contracts::ids::LeaseId::from_uuid),
        lease_claimed_at: lease_claimed_at.map(timestamp_from_datetime).transpose()?,
        lease_expires_at: lease_expires_at.map(timestamp_from_datetime).transpose()?,
        lease_age_ms,
        lease_expired,
        stuck,
        awaiting_review,
        created_at: timestamp_from_datetime(created_at)?,
        started_at: started_at.map(timestamp_from_datetime).transpose()?,
        finished_at: finished_at.map(timestamp_from_datetime).transpose()?,
        last_event_at: last_event_at.map(timestamp_from_datetime).transpose()?,
        last_event_type: last_event_type.map(|value| redact_bounded(&value, 128)),
        last_event_summary,
    })
}

fn offset_millis(value: OffsetDateTime) -> i64 {
    i64::try_from(value.unix_timestamp_nanos() / 1_000_000).unwrap_or(i64::MAX)
}

fn age_ms(now_ms: i128, then_ms: i128) -> u64 {
    if then_ms >= now_ms {
        0
    } else {
        u64::try_from(now_ms - then_ms).unwrap_or(u64::MAX)
    }
}

fn extract_event_summary(payload: &Value) -> Option<String> {
    for key in ["summary", "message", "phase", "status"] {
        if let Some(text) = payload.get(key).and_then(Value::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(redact_bounded(trimmed, 200));
            }
        }
    }
    None
}

fn redact_bounded(input: &str, max_chars: usize) -> String {
    let redacted = atrium_core::redaction::RedactionConfig::new()
        .with_max_chars(max_chars)
        .redact_text(input);
    atrium_core::redaction::bound_text(&redacted, max_chars)
}

fn row_u64(row: &sqlx::postgres::PgRow, column: &str) -> ApiResult<u64> {
    let value: i64 = row
        .try_get(column)
        .map_err(|error| database_error(&error))?;
    u64::try_from(value).map_err(|_| ApiError::internal_error())
}

struct WorkerExtraRow {
    stored_status: String,
    protocol_version: u32,
    capabilities: Value,
    toolchains: Value,
    capability_tags: Vec<String>,
}

async fn load_worker_extra_in_tx(
    conn: &mut PgConnection,
    worker_id: Uuid,
) -> ApiResult<WorkerExtraRow> {
    let row = sqlx::query(
        "SELECT status, protocol_version, capabilities, toolchains, capability_tags \
         FROM workers WHERE id = $1",
    )
    .bind(worker_id)
    .fetch_optional(conn)
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let stored_status: String = row
        .try_get("status")
        .map_err(|error| database_error(&error))?;
    let protocol_raw: i32 = row
        .try_get("protocol_version")
        .map_err(|error| database_error(&error))?;
    let protocol_version = u32::try_from(protocol_raw).map_err(|_| ApiError::internal_error())?;
    let capabilities: Json<Value> = row
        .try_get("capabilities")
        .map_err(|error| database_error(&error))?;
    let toolchains: Json<Value> = row
        .try_get("toolchains")
        .map_err(|error| database_error(&error))?;
    let capability_tags: Vec<String> = row
        .try_get("capability_tags")
        .map_err(|error| database_error(&error))?;
    Ok(WorkerExtraRow {
        stored_status,
        protocol_version,
        capabilities: capabilities.0,
        toolchains: toolchains.0,
        capability_tags,
    })
}

async fn load_worker_project_allowlist_in_tx(
    conn: &mut PgConnection,
    worker_id: Uuid,
) -> ApiResult<Vec<OpsProjectAllowlistView>> {
    let rows = sqlx::query(
        "SELECT p.id, p.name, p.status \
         FROM agent_tokens t \
         JOIN agent_token_projects tp ON tp.token_id = t.id \
         JOIN projects p ON p.id = tp.project_id \
         WHERE t.worker_id = $1 AND p.deleted_at IS NULL \
         ORDER BY p.id ASC",
    )
    .bind(worker_id)
    .fetch_all(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let mut allowlist = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: Uuid = row.try_get("id").map_err(|error| database_error(&error))?;
        let name: String = row
            .try_get("name")
            .map_err(|error| database_error(&error))?;
        let status_raw: String = row
            .try_get("status")
            .map_err(|error| database_error(&error))?;
        let status = match status_raw.as_str() {
            "active" => ProjectStatus::Active,
            "archived" => ProjectStatus::Archived,
            _ => return Err(ApiError::internal_error()),
        };
        allowlist.push(OpsProjectAllowlistView {
            project_id: atrium_contracts::ids::ProjectId::from_uuid(id),
            name: redact_bounded(&name, 200),
            status,
        });
    }
    Ok(allowlist)
}

fn sanitize_json(value: &Value) -> Value {
    atrium_core::redaction::RedactionConfig::default()
        .with_max_chars(512)
        .redact_json_value(value)
}

fn parse_capabilities(value: &Value) -> Option<WorkerCapabilities> {
    let sanitized = sanitize_json(value);
    serde_json::from_value::<WorkerCapabilities>(sanitized)
        .ok()
        .map(|mut capabilities| {
            for toolchain in &mut capabilities.toolchains {
                toolchain.name = redact_bounded(&toolchain.name, 100);
                toolchain.version = redact_bounded(&toolchain.version, 100);
            }
            capabilities
        })
}

fn parse_toolchains(toolchains: &Value, capabilities: &Value) -> Vec<ToolchainInfo> {
    let parsed = serde_json::from_value::<Vec<ToolchainInfo>>(sanitize_json(toolchains))
        .ok()
        .filter(|items| !items.is_empty())
        .or_else(|| {
            serde_json::from_value::<Vec<ToolchainInfo>>(sanitize_json(
                capabilities.get("toolchains").unwrap_or(&Value::Null),
            ))
            .ok()
        })
        .unwrap_or_default();
    parsed
        .into_iter()
        .take(32)
        .map(|mut toolchain| {
            toolchain.name = redact_bounded(&toolchain.name, 100);
            toolchain.version = redact_bounded(&toolchain.version, 100);
            toolchain
        })
        .collect()
}

async fn load_temporary_boost_summary_in_tx(
    conn: &mut PgConnection,
    now: OffsetDateTime,
) -> ApiResult<OpsTemporaryBoostSummaryView> {
    let active_boosts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM temporary_agent_boosts \
         WHERE status = 'active' \
           AND (mode = 'taskset' OR (expires_at IS NOT NULL AND expires_at > $1))",
    )
    .bind(now)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    let active_agents: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM temporary_agent_boost_agents a \
         JOIN temporary_agent_boosts b ON b.id = a.boost_id \
         WHERE a.status = 'active' AND b.status = 'active' \
           AND (b.mode = 'taskset' OR (b.expires_at IS NOT NULL AND b.expires_at > $1))",
    )
    .bind(now)
    .fetch_one(&mut *conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(OpsTemporaryBoostSummaryView {
        active_boosts: u64::try_from(active_boosts.max(0)).unwrap_or(0),
        active_agents: u64::try_from(active_agents.max(0)).unwrap_or(0),
    })
}

fn parse_capacity_labels(capabilities: &Value) -> Vec<String> {
    capabilities
        .get("capacity_labels")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .take(16)
                .map(|label| redact_bounded(label, 64))
                .collect()
        })
}
