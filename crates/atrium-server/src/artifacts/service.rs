//! Artifact upload, metadata, retention, quota, cleanup and GC service (P4-01).
//!
//! All PostgreSQL mutations for one artifact commit metadata, event and audit rows atomically.
//! Blob writes happen under a per-hash PostgreSQL advisory lock inside the metadata transaction so
//! concurrent uploads, purges and orphan GC cannot delete a blob that is still being referenced.
//! No method here returns storage paths or secrets; error messages are fixed and safe.

use std::collections::HashSet;

use atrium_contracts::validation::ValidationIssue;
use serde_json::json;
use sqlx::{PgPool, Postgres, QueryBuilder, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::api::access::with_request_context;
use crate::api::http::{
    CursorPosition, archived_error, audit_error, body_validation_failed, conflict_error,
    database_error, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor,
    internal_error, payload_too_large_error,
};
use crate::artifacts::model::{
    ARTIFACT_COLUMNS, ArtifactActor, ArtifactListFilter, ArtifactMetadataView, ArtifactPageView,
    ArtifactRecord, CleanupPolicy, CleanupReport, EffectiveQuota, IngestInput, WorkerIngestInput,
    map_artifact_row,
};
use crate::artifacts::storage::{
    ArtifactConfig, ArtifactInspectionError, ArtifactStore, ArtifactStoreError, BlobRemoval,
    StagedUpload, parse_content_hash, storage_key_for, validate_kind,
};
use crate::audit::{AuditError, AuditRecord, AuditRepository};
use crate::auth::RequestContext;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::delivery::{CommandLeaseRow, UPLOAD_SCOPES};
use crate::queue::{NewEvent, append_event_in_tx};
use crate::tokens::grant::{Check, Credential};

/// Result page default and max limit for artifact lists.
pub const ARTIFACT_LIST_DEFAULT_LIMIT: u32 = 50;
/// Maximum artifact list page size.
pub const ARTIFACT_LIST_MAX_LIMIT: u32 = 200;

// A generic upload can reuse a Brief blob under a different id and kind.
// Match both image roles by content, scoped to the outer artifact's project.
pub(crate) const BRIEF_BLOB: &str = "EXISTS (
    SELECT 1 FROM brief_images bi
    JOIN artifacts src ON src.id IN (bi.artifact_id, bi.preview_artifact_id)
    WHERE bi.project_id = artifacts.project_id AND src.project_id = bi.project_id
      AND src.sha256 = artifacts.sha256
)";

/// Shared artifact service over PostgreSQL plus the content-addressed blob store.
#[derive(Debug, Clone)]
pub struct ArtifactService {
    pool: PgPool,
    store: ArtifactStore,
}

/// One transaction covers every file and, for proof uploads, the round,
/// worker evidence, audit and idempotency response. Staging files are still
/// private while waiting for the last database lock.
pub(crate) struct WorkerUpload<'a> {
    pub(crate) tx: Transaction<'static, Postgres>,
    service: &'a ArtifactService,
    command: CommandLeaseRow,
    credential: Option<&'a Credential>,
    now: OffsetDateTime,
    files: Vec<StagedUpload>,
}

impl ArtifactService {
    /// Creates a service over the shared pool and blob store.
    #[must_use]
    pub fn new(pool: PgPool, store: ArtifactStore) -> Self {
        Self { pool, store }
    }

    /// Returns the blob store.
    #[must_use]
    pub const fn store(&self) -> &ArtifactStore {
        &self.store
    }

    /// Returns the database pool.
    #[must_use]
    pub const fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Loads artifact metadata by id (including soft-deleted/tombstone rows).
    ///
    /// # Errors
    ///
    /// Returns a redacted internal error on database/row failures.
    pub async fn get_artifact(&self, artifact_id: Uuid) -> ApiResult<Option<ArtifactRecord>> {
        let sql = format!("SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE id = $1");
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(artifact_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| database_error(&error))?;
        row.as_ref().map(map_artifact_row).transpose()
    }

    /// Lists artifacts for a project using keyset pagination (newest first).
    ///
    /// # Errors
    ///
    /// Returns `422 validation_failed` for out-of-range limits, `400 invalid_cursor` for a
    /// malformed or filter-mismatched cursor and redacted database errors otherwise.
    pub async fn list_for_project(
        &self,
        project_id: Uuid,
        filter: &ArtifactListFilter,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> ApiResult<ArtifactPageView> {
        let limit = limit.unwrap_or(ARTIFACT_LIST_DEFAULT_LIMIT);
        if limit == 0 || limit > ARTIFACT_LIST_MAX_LIMIT {
            return Err(body_validation_failed(vec![ValidationIssue::query(
                "/limit",
                "out_of_range",
                "Must be between 1 and 200.",
            )]));
        }
        let scope = list_cursor_scope(project_id, filter);
        let position = cursor
            .map(|value| decode_cursor(value, &scope))
            .transpose()?;
        let mut builder = QueryBuilder::<Postgres>::new(format!(
            "SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE project_id = "
        ));
        builder.push_bind(project_id);
        builder.push(" AND purged_at IS NULL");
        if !filter.include_brief_images {
            builder.push(" AND NOT ").push(BRIEF_BLOB);
        }
        if !filter.include_deleted {
            builder.push(" AND deleted_at IS NULL");
        }
        if let Some(run_id) = filter.run_id {
            builder.push(" AND run_id = ").push_bind(run_id);
        }
        if let Some(task_id) = filter.task_id {
            builder.push(" AND task_id = ").push_bind(task_id);
        }
        if let Some(kind) = filter.kind.as_deref() {
            builder.push(" AND kind = ").push_bind(kind);
        }
        if let Some(position) = position {
            let created_at = datetime_from_micros(position.key)?;
            builder.push(" AND (created_at < ");
            builder.push_bind(created_at);
            builder.push(" OR (created_at = ");
            builder.push_bind(created_at);
            builder.push(" AND id < ");
            builder.push_bind(position.id);
            builder.push("))");
        }
        builder
            .push(" ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(i64::from(limit) + 1);
        let rows = builder
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| database_error(&error))?;
        let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
        let take = usize::try_from(limit).unwrap_or(rows.len());
        let mut items = Vec::with_capacity(rows.len().min(take));
        let mut last_position = None;
        for row in rows.iter().take(take) {
            let record = map_artifact_row(row)?;
            last_position = Some(CursorPosition {
                key: datetime_micros(record.created_at)?,
                id: record.id,
            });
            items.push(record.metadata_view()?);
        }
        let next_cursor = if has_more {
            last_position
                .map(|position| encode_cursor(&scope, position))
                .transpose()?
        } else {
            None
        };
        Ok(ArtifactPageView {
            items,
            next_cursor,
            has_more,
        })
    }

    /// Ingests a user/project/task/run-staged upload.
    ///
    /// The staged file is inspected (MIME magic sniffing, size/decoder caps, secret scan), moved
    /// atomically to the content-addressed blob path under a per-hash advisory lock and linked to
    /// a metadata row with quota accounting, event and audit records in one transaction.
    ///
    /// # Errors
    ///
    /// Returns typed quota/MIME/size/validation errors, or storage/database errors without paths.
    pub async fn ingest_staged_user(
        &self,
        staged: StagedUpload,
        input: IngestInput,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let view = self
            .ingest_staged_user_in_tx(&mut tx, staged, input, now, context)
            .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(view)
    }

    /// Ingests a user-staged upload inside an existing transaction.
    ///
    /// Callers that need content-level idempotency (for example concurrent Brief image
    /// reimports) acquire the per-content locks and re-check reusable metadata inside the same
    /// transaction before calling this helper; the caller commits the transaction.
    #[allow(clippy::too_many_lines)]
    pub(crate) async fn ingest_staged_user_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        staged: StagedUpload,
        input: IngestInput,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        let mut staged = staged;
        staged.finish().map_err(|error| store_error(&error))?;
        let inspected = self
            .store
            .inspect_staged(&staged)
            .map_err(inspection_error)?;
        let hex = staged.sha256_hex();
        let size_bytes = staged.size_bytes();
        let size_i64 = i64::try_from(size_bytes).map_err(|_| ApiError::internal_error())?;
        let retention_until = input.retention_until.or_else(|| {
            self.store
                .config()
                .default_retention()
                .map(|duration| now + duration)
        });
        let project_status = lock_project_status(tx, input.project_id).await?;
        if project_status == "archived" {
            return Err(archived_error());
        }
        let task_id =
            validate_links_in_tx(tx, input.project_id, input.task_id, input.run_id).await?;
        self.enforce_quota_in_tx(tx, input.project_id, size_i64, 1)
            .await?;
        let storage_key = self.promote_under_lock(tx, staged, &hex).await?;
        let artifact_id = Uuid::now_v7();
        let sha256 = format!("sha256:{hex}");
        let source = if input.source.is_empty() {
            "upload"
        } else {
            input.source.as_str()
        };
        let sql = format!(
            "INSERT INTO artifacts \
             (id, project_id, task_id, run_id, uploaded_by, filename, mime, size_bytes, sha256, \
              storage_key, kind, created_at, source, retention_until, active_content, \
              security_flags, metadata, revision, updated_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,1,$12) \
             RETURNING {ARTIFACT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(artifact_id)
            .bind(input.project_id)
            .bind(task_id)
            .bind(input.run_id)
            .bind(input.actor.account_id())
            .bind(&input.filename)
            .bind(inspected.mime)
            .bind(size_i64)
            .bind(&sha256)
            .bind(&storage_key)
            .bind(input.kind.as_deref())
            .bind(now)
            .bind(source)
            .bind(retention_until)
            .bind(inspected.active_content)
            .bind(&inspected.security_flags)
            .bind(&inspected.metadata)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let record = map_artifact_row(&row)?;
        emit_created_event_and_audit(tx, &record, input.actor, now, context).await?;
        record.metadata_view()
    }

    /// Ingests a staged artifact through the worker-leased `/api/v1/worker/artifacts` path.
    ///
    /// The underlying command, worker binding, lease id, lease expiry and lease token hash are
    /// re-validated inside the metadata transaction; lost/stale/fake leases return `409 lease_lost`
    /// and never create metadata or promote a blob.
    ///
    /// # Errors
    ///
    /// Returns lease-lost, conflict, quota, validation or storage/database errors.
    pub async fn ingest_staged_worker(
        &self,
        staged: StagedUpload,
        input: WorkerIngestInput,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        self.ingest_worker(staged, input, now, context, None).await
    }

    pub(crate) async fn ingest_worker(
        &self,
        staged: StagedUpload,
        input: WorkerIngestInput,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
        credential: Option<&Credential>,
    ) -> ApiResult<ArtifactMetadataView> {
        let mut upload = self
            .begin_worker_upload(
                input.command_id,
                input.worker_id,
                input.lease_id,
                &input.lease_token,
                now,
                credential,
            )
            .await?;
        let artifact = upload
            .stage(
                staged,
                &input.filename,
                input.kind.as_deref(),
                input.agent_token_id,
                context,
            )
            .await?;
        upload.commit().await?;
        Ok(artifact)
    }

    pub(crate) async fn begin_worker_upload<'a>(
        &'a self,
        command_id: Uuid,
        worker_id: Uuid,
        lease_id: Uuid,
        lease_token: &str,
        now: OffsetDateTime,
        credential: Option<&'a Credential>,
    ) -> ApiResult<WorkerUpload<'a>> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let command =
            CommandLeaseRow::lock(&mut tx, command_id, crate::queue::DEFAULT_LEASE_TTL).await?;
        command.prove(worker_id, lease_id, lease_token)?;
        command.check_registration(&mut tx).await?;
        let mut upload = WorkerUpload {
            tx,
            service: self,
            command,
            credential,
            now,
            files: Vec::new(),
        };
        upload.check(Check::Observe).await?;
        Ok(upload)
    }
}

impl WorkerUpload<'_> {
    pub(crate) async fn check(&mut self, check: Check) -> ApiResult<()> {
        if let Some(credential) = self.credential {
            self.now = self
                .command
                .authorize_active(&mut self.tx, credential, UPLOAD_SCOPES, check)
                .await?;
        } else if !self.command.active(self.now) {
            return Err(lease_lost_error());
        }
        Ok(())
    }

    pub(crate) async fn stage(
        &mut self,
        mut staged: StagedUpload,
        filename: &str,
        kind: Option<&str>,
        agent_token_id: Option<Uuid>,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        staged.finish().map_err(|error| store_error(&error))?;
        let inspected = self
            .service
            .store
            .inspect_staged(&staged)
            .map_err(inspection_error)?;
        let hex = staged.sha256_hex();
        let size_i64 =
            i64::try_from(staged.size_bytes()).map_err(|_| ApiError::internal_error())?;
        let command_project = self.command.project_id;
        if self.files.is_empty() {
            if lock_project_status(&mut self.tx, command_project).await? == "archived" {
                return Err(archived_error());
            }
            self.command.design_job(&mut self.tx).await?;
        }
        self.service
            .enforce_quota_in_tx(&mut self.tx, command_project, size_i64, 1)
            .await?;
        let artifact_id = Uuid::now_v7();
        let sha256 = format!("sha256:{hex}");
        let storage_key = storage_key_for(&hex);
        acquire_blob_lock(&mut self.tx, &sha256).await?;
        self.check(Check::Observe).await?;
        let now = self.now;
        let worker_id = self.command.worker_id.ok_or_else(lease_lost_error)?;
        let sql = format!(
            "INSERT INTO artifacts \
             (id, project_id, task_id, run_id, uploaded_by, filename, mime, size_bytes, sha256, \
              storage_key, kind, created_at, source, worker_id, worker_command_id, \
              active_content, security_flags, metadata, revision, updated_at) \
             VALUES ($1,$2,$3,$4,NULL,$5,$6,$7,$8,$9,$10,$11,'worker',$12,$13,$14,$15,$16,1,$11) \
             RETURNING {ARTIFACT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(artifact_id)
            .bind(command_project)
            .bind(self.command.task_id)
            .bind(self.command.run_id)
            .bind(filename)
            .bind(inspected.mime)
            .bind(size_i64)
            .bind(&sha256)
            .bind(&storage_key)
            .bind(kind)
            .bind(now)
            .bind(worker_id)
            .bind(self.command.id)
            .bind(inspected.active_content)
            .bind(&inspected.security_flags)
            .bind(&inspected.metadata)
            .fetch_one(self.tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let record = map_artifact_row(&row)?;
        let actor = ArtifactActor::Worker {
            worker_id,
            agent_token_id,
        };
        emit_created_event_and_audit(&mut self.tx, &record, actor, now, context).await?;
        self.files.push(staged);
        record.metadata_view()
    }

    pub(crate) async fn commit(mut self) -> ApiResult<()> {
        self.check(Check::Delivery).await?;
        for staged in self.files.drain(..) {
            let hex = staged.sha256_hex();
            self.service
                .store
                .commit_staged(staged, &hex)
                .map_err(|error| store_error(&error))?;
        }
        // A shared blob may require a full hash verification. If the lease
        // expires during IO, leave any unreferenced blob to normal orphan GC.
        self.check(Check::Delivery).await?;
        self.tx
            .commit()
            .await
            .map_err(|error| database_error(&error))
    }
}

impl ArtifactService {
    /// Soft-deletes an artifact (idempotent), scheduling purge after the grace period.
    ///
    /// # Errors
    ///
    /// Returns `404 not_found` for unknown/purged rows or database errors.
    pub async fn soft_delete(
        &self,
        artifact_id: Uuid,
        actor: ArtifactActor,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let Some(record) = lock_artifact_in_tx(&mut tx, artifact_id).await? else {
            return Err(ApiError::not_found());
        };
        if record.is_purged() {
            return Err(ApiError::not_found());
        }
        if record.deleted_at.is_some() {
            return record.metadata_view();
        }
        let sql = format!(
            "UPDATE artifacts SET deleted_at = $2, deleted_by = $3, updated_at = $2, \
             revision = revision + 1 WHERE id = $1 RETURNING {ARTIFACT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(artifact_id)
            .bind(now)
            .bind(actor.account_id())
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let updated = map_artifact_row(&row)?;
        record_mutation_event_and_audit(
            &mut tx,
            &updated,
            "artifact.deleted",
            actor,
            now,
            context,
            json!({ "deleted": true }),
        )
        .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        updated.metadata_view()
    }

    /// Restores a soft-deleted artifact (idempotent until purged).
    ///
    /// # Errors
    ///
    /// Returns `404 not_found` for unknown rows, `409 conflict` for purged tombstones or database
    /// errors.
    pub async fn restore(
        &self,
        artifact_id: Uuid,
        actor: ArtifactActor,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let Some(record) = lock_artifact_in_tx(&mut tx, artifact_id).await? else {
            return Err(ApiError::not_found());
        };
        if record.is_purged() {
            return Err(conflict_error("Artifact has been purged."));
        }
        if record.deleted_at.is_none() {
            return record.metadata_view();
        }
        let sql = format!(
            "UPDATE artifacts SET deleted_at = NULL, deleted_by = NULL, updated_at = $2, \
             revision = revision + 1 WHERE id = $1 RETURNING {ARTIFACT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(artifact_id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let updated = map_artifact_row(&row)?;
        record_mutation_event_and_audit(
            &mut tx,
            &updated,
            "artifact.restored",
            actor,
            now,
            context,
            json!({ "restored": true }),
        )
        .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        updated.metadata_view()
    }

    /// Sets or clears the `retention_until` expiry marker (idempotent).
    ///
    /// # Errors
    ///
    /// Returns `404 not_found` for unknown/purged rows or database errors.
    pub async fn set_retention(
        &self,
        artifact_id: Uuid,
        retention_until: Option<OffsetDateTime>,
        actor: ArtifactActor,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<ArtifactMetadataView> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let Some(record) = lock_artifact_in_tx(&mut tx, artifact_id).await? else {
            return Err(ApiError::not_found());
        };
        if record.is_purged() {
            return Err(ApiError::not_found());
        }
        if record.retention_until == retention_until {
            return record.metadata_view();
        }
        let sql = format!(
            "UPDATE artifacts SET retention_until = $2, updated_at = $3, \
             revision = revision + 1 WHERE id = $1 RETURNING {ARTIFACT_COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(artifact_id)
            .bind(retention_until)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let updated = map_artifact_row(&row)?;
        let retention_value = retention_until.map(|value| {
            let millis = value.unix_timestamp_nanos() / 1_000_000;
            i64::try_from(millis)
                .ok()
                .and_then(|millis| atrium_contracts::time::Timestamp::from_unix_millis(millis).ok())
                .map(|timestamp| timestamp.to_string())
        });
        record_mutation_event_and_audit(
            &mut tx,
            &updated,
            "artifact.retention_updated",
            actor,
            now,
            context,
            json!({ "retention_until": retention_value }),
        )
        .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        updated.metadata_view()
    }

    /// Runs bounded, idempotent retention/soft-delete/purge/orphan-blob/temp cleanup.
    ///
    /// Only blobs under the canonical artifact root are removed; symlinks/escapes are skipped and
    /// never followed. Counts are audited as a single `artifact.cleanup` audit row without paths.
    ///
    /// # Errors
    ///
    /// Returns storage/database/audit errors without leaking paths or internal details.
    #[allow(clippy::too_many_lines)]
    pub async fn cleanup(
        &self,
        now: OffsetDateTime,
        policy: CleanupPolicy,
        actor: ArtifactActor,
        context: Option<&RequestContext>,
    ) -> ApiResult<CleanupReport> {
        let batch_size = policy.batch_size.clamp(1, 1000);
        let mut report = CleanupReport::default();
        // 1. Soft-delete active artifacts whose retention expiry has passed.
        loop {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|error| database_error(&error))?;
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "UPDATE artifacts SET deleted_at = $1, updated_at = $1, revision = revision + 1 \
                 WHERE id IN ( \
                    SELECT id FROM artifacts \
                    WHERE purged_at IS NULL AND deleted_at IS NULL \
                      AND retention_until IS NOT NULL AND retention_until <= $1 \
                    ORDER BY created_at ASC, id ASC LIMIT $2 FOR UPDATE SKIP LOCKED \
                 ) RETURNING id",
            )
            .bind(now)
            .bind(batch_size)
            .fetch_all(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            tx.commit().await.map_err(|error| database_error(&error))?;
            let count = u64::try_from(ids.len()).unwrap_or(0);
            report.soft_deleted = report.soft_deleted.saturating_add(count);
            if ids.len() < usize::try_from(batch_size).unwrap_or(usize::MAX) {
                break;
            }
        }
        // 2. Purge soft-deleted artifacts past the grace period (blob only when unreferenced).
        let purge_cutoff = now - policy.soft_delete_grace;
        loop {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|error| database_error(&error))?;
            let candidate_sql = format!(
                "SELECT {ARTIFACT_COLUMNS} FROM artifacts \
                 WHERE purged_at IS NULL AND deleted_at IS NOT NULL AND deleted_at <= $1 \
                 ORDER BY deleted_at ASC, id ASC LIMIT 1 FOR UPDATE SKIP LOCKED"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(candidate_sql))
                .bind(purge_cutoff)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
            let Some(row) = row else {
                tx.commit().await.map_err(|error| database_error(&error))?;
                break;
            };
            let record = map_artifact_row(&row)?;
            acquire_blob_lock(&mut tx, &record.sha256).await?;
            let still_referenced: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM artifacts \
                 WHERE sha256 = $1 AND purged_at IS NULL AND id <> $2",
            )
            .bind(&record.sha256)
            .bind(record.id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            if still_referenced == 0 {
                match self.store.remove_blob(&record.storage_key) {
                    Ok(BlobRemoval::Removed) => {
                        report.blobs_removed = report.blobs_removed.saturating_add(1);
                        report.bytes_reclaimed =
                            report.bytes_reclaimed.saturating_add(record.size_bytes);
                    }
                    Ok(BlobRemoval::AlreadyMissing) => {}
                    Err(ArtifactStoreError::UnsafePath) => {
                        report.unsafe_paths_skipped = report.unsafe_paths_skipped.saturating_add(1);
                    }
                    Err(error) => return Err(store_error(&error)),
                }
            }
            sqlx::query(
                "UPDATE artifacts SET purged_at = $2, gc_attempts = gc_attempts + 1, \
                 last_gc_at = $2, updated_at = $2, revision = revision + 1 \
                 WHERE id = $1",
            )
            .bind(record.id)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            tx.commit().await.map_err(|error| database_error(&error))?;
            report.purged_artifacts = report.purged_artifacts.saturating_add(1);
        }
        // 3. Delete purged metadata tombstones after tombstone retention.
        let tombstone_cutoff = now - policy.tombstone_retention;
        loop {
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|error| database_error(&error))?;
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "DELETE FROM artifacts WHERE id IN ( \
                    SELECT id FROM artifacts \
                    WHERE purged_at IS NOT NULL AND purged_at <= $1 \
                    ORDER BY purged_at ASC, id ASC LIMIT $2 FOR UPDATE SKIP LOCKED \
                 ) RETURNING id",
            )
            .bind(tombstone_cutoff)
            .bind(batch_size)
            .fetch_all(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            tx.commit().await.map_err(|error| database_error(&error))?;
            let count = u64::try_from(ids.len()).unwrap_or(0);
            report.tombstones_deleted = report.tombstones_deleted.saturating_add(count);
            if ids.len() < usize::try_from(batch_size).unwrap_or(usize::MAX) {
                break;
            }
        }
        // 4. Orphan blob GC: blobs physically present under the canonical root but not referenced
        // by any non-purged metadata row. Re-check under the per-hash advisory lock.
        let referenced_keys: HashSet<String> = sqlx::query_scalar(
            "SELECT DISTINCT storage_key FROM artifacts WHERE purged_at IS NULL",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| database_error(&error))?
        .into_iter()
        .collect();
        let stored = self
            .store
            .scan_stored_blobs()
            .map_err(|error| store_error(&error))?;
        for blob in stored {
            if referenced_keys.contains(&blob.storage_key) {
                continue;
            }
            let hash_hex = blob
                .storage_key
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned();
            if parse_content_hash(&format!("sha256:{hash_hex}")).is_err() {
                continue;
            }
            let mut tx = self
                .pool
                .begin()
                .await
                .map_err(|error| database_error(&error))?;
            acquire_blob_lock(&mut tx, &format!("sha256:{hash_hex}")).await?;
            let exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM artifacts \
                 WHERE storage_key = $1 AND purged_at IS NULL)",
            )
            .bind(&blob.storage_key)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            if !exists {
                match self.store.remove_blob(&blob.storage_key) {
                    Ok(BlobRemoval::Removed) => {
                        report.orphan_blobs_removed = report.orphan_blobs_removed.saturating_add(1);
                        report.bytes_reclaimed =
                            report.bytes_reclaimed.saturating_add(blob.size_bytes);
                    }
                    Ok(BlobRemoval::AlreadyMissing) => {}
                    Err(ArtifactStoreError::UnsafePath) => {
                        report.unsafe_paths_skipped = report.unsafe_paths_skipped.saturating_add(1);
                    }
                    Err(error) => return Err(store_error(&error)),
                }
            }
            tx.commit().await.map_err(|error| database_error(&error))?;
        }
        // 5. Orphan temporary upload cleanup (crashed uploads).
        report.temp_files_removed = u64::try_from(
            self.store
                .cleanup_temp_files(policy.temp_max_age)
                .map_err(|error| store_error(&error))?,
        )
        .unwrap_or(0);
        // 6. Audit summary counts only (never paths, keys or hashes).
        let mut audit =
            AuditRecord::custom(actor.audit_actor(), "artifact.cleanup").with_metadata(json!({
                "soft_deleted": report.soft_deleted,
                "purged_artifacts": report.purged_artifacts,
                "blobs_removed": report.blobs_removed,
                "tombstones_deleted": report.tombstones_deleted,
                "orphan_blobs_removed": report.orphan_blobs_removed,
                "temp_files_removed": report.temp_files_removed,
                "unsafe_paths_skipped": report.unsafe_paths_skipped,
                "bytes_reclaimed": report.bytes_reclaimed,
            }));
        if let Some(context) = context {
            audit = with_request_context(audit, context);
        }
        AuditRepository::new(self.pool.clone())
            .record(&audit)
            .await
            .map_err(|error| audit_error(&error))?;
        Ok(report)
    }

    /// Returns the effective quota for a project (config defaults + per-project overrides).
    ///
    /// # Errors
    ///
    /// Returns redacted database errors.
    pub async fn project_quota(&self, project_id: Uuid) -> ApiResult<EffectiveQuota> {
        let mut connection = self
            .pool
            .acquire()
            .await
            .map_err(|error| database_error(&error))?;
        effective_quota_conn(&mut connection, self.store.config(), project_id).await
    }

    /// Sets per-project quota overrides (`None` columns inherit the central config).
    ///
    /// # Errors
    ///
    /// Returns `404 not_found` for an unknown project, validation errors or redacted database
    /// errors.
    pub async fn set_project_quota(
        &self,
        project_id: Uuid,
        max_bytes: Option<u64>,
        max_count: Option<u64>,
        actor: ArtifactActor,
        now: OffsetDateTime,
        context: Option<&RequestContext>,
    ) -> ApiResult<EffectiveQuota> {
        let max_bytes_i64 = max_bytes
            .map(|value| i64::try_from(value).map_err(|_| ApiError::internal_error()))
            .transpose()?;
        let max_count_i64 = max_count
            .map(|value| i64::try_from(value).map_err(|_| ApiError::internal_error()))
            .transpose()?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let project_exists: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM projects WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if project_exists.is_none() {
            return Err(ApiError::not_found());
        }
        sqlx::query(
            "INSERT INTO project_artifact_quotas \
             (project_id, max_bytes, max_count, updated_by, updated_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (project_id) DO UPDATE SET max_bytes = EXCLUDED.max_bytes, \
                max_count = EXCLUDED.max_count, updated_by = EXCLUDED.updated_by, \
                updated_at = EXCLUDED.updated_at",
        )
        .bind(project_id)
        .bind(max_bytes_i64)
        .bind(max_count_i64)
        .bind(actor.account_id())
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let audit = AuditRecord::custom(actor.audit_actor(), "artifact.quota_updated")
            .with_project_id(project_id)
            .with_target_ref("project", project_id)
            .with_metadata(json!({
                "max_bytes": max_bytes,
                "max_count": max_count,
            }));
        write_audit_in_tx(&mut tx, audit, context).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        self.project_quota(project_id).await
    }

    /// Checks whether a project can accept `add_bytes`/`add_count` more non-purged artifacts.
    ///
    /// # Errors
    ///
    /// Returns `409 conflict` with limit details when a project or total quota would be exceeded.
    pub async fn check_quota(
        &self,
        project_id: Uuid,
        add_bytes: u64,
        add_count: u64,
    ) -> ApiResult<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        let add_bytes = i64::try_from(add_bytes).map_err(|_| ApiError::internal_error())?;
        let add_count = i64::try_from(add_count).map_err(|_| ApiError::internal_error())?;
        self.enforce_quota_in_tx(&mut tx, project_id, add_bytes, add_count)
            .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        Ok(())
    }

    async fn promote_under_lock(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        staged: StagedUpload,
        hex: &str,
    ) -> ApiResult<String> {
        acquire_blob_lock(tx, &format!("sha256:{hex}")).await?;
        self.store
            .commit_staged(staged, hex)
            .map_err(|error| store_error(&error))
    }

    async fn enforce_quota_in_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        project_id: Uuid,
        add_bytes: i64,
        add_count: i64,
    ) -> ApiResult<()> {
        let quota = effective_quota_conn(tx.as_mut(), self.store.config(), project_id).await?;
        let (project_bytes, project_count): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(sum(size_bytes), 0)::bigint, count(*)::bigint \
             FROM artifacts WHERE project_id = $1 AND purged_at IS NULL",
        )
        .bind(project_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let new_project_bytes = project_bytes.saturating_add(add_bytes);
        let new_project_count = project_count.saturating_add(add_count);
        if let Some(max_bytes) = quota.max_bytes
            && u64::try_from(new_project_bytes).unwrap_or(u64::MAX) > max_bytes
        {
            return Err(
                ApiError::new(ErrorCode::Conflict, "Artifact quota exceeded.")
                    .with_details(json!({"limit": "project_bytes", "max_bytes": max_bytes})),
            );
        }
        if let Some(max_count) = quota.max_count
            && u64::try_from(new_project_count).unwrap_or(u64::MAX) > max_count
        {
            return Err(
                ApiError::new(ErrorCode::Conflict, "Artifact quota exceeded.")
                    .with_details(json!({"limit": "project_count", "max_count": max_count})),
            );
        }
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('artifact_quota_total', 0::bigint))",
        )
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let (total_bytes, total_count): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(sum(size_bytes), 0)::bigint, count(*)::bigint \
             FROM artifacts WHERE purged_at IS NULL",
        )
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let config = self.store.config();
        if let Some(max_bytes) = config.total_max_bytes
            && u64::try_from(total_bytes.saturating_add(add_bytes)).unwrap_or(u64::MAX) > max_bytes
        {
            return Err(
                ApiError::new(ErrorCode::Conflict, "Artifact quota exceeded.")
                    .with_details(json!({"limit": "total_bytes", "max_bytes": max_bytes})),
            );
        }
        if let Some(max_count) = config.total_max_count
            && u64::try_from(total_count.saturating_add(add_count)).unwrap_or(u64::MAX) > max_count
        {
            return Err(
                ApiError::new(ErrorCode::Conflict, "Artifact quota exceeded.")
                    .with_details(json!({"limit": "total_count", "max_count": max_count})),
            );
        }
        Ok(())
    }
}

async fn effective_quota_conn(
    connection: &mut sqlx::PgConnection,
    config: &ArtifactConfig,
    project_id: Uuid,
) -> ApiResult<EffectiveQuota> {
    let row: Option<(Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT max_bytes, max_count FROM project_artifact_quotas WHERE project_id = $1",
    )
    .bind(project_id)
    .fetch_optional(connection)
    .await
    .map_err(|error| database_error(&error))?;
    let (override_bytes, override_count) = row.unwrap_or((None, None));
    let max_bytes = match override_bytes {
        Some(value) => Some(u64::try_from(value).map_err(|_| ApiError::internal_error())?),
        None => config.project_max_bytes,
    };
    let max_count = match override_count {
        Some(value) => Some(u64::try_from(value).map_err(|_| ApiError::internal_error())?),
        None => config.project_max_count,
    };
    Ok(EffectiveQuota {
        max_bytes,
        max_count,
    })
}

async fn lock_project_status(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<String> {
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM projects WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    match status {
        Some(status) if status == "active" || status == "archived" => Ok(status),
        Some(_) => Err(internal_error(
            "stored project status is malformed",
            &"status enum",
        )),
        None => Err(ApiError::not_found()),
    }
}

async fn validate_links_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Option<Uuid>,
    run_id: Option<Uuid>,
) -> ApiResult<Option<Uuid>> {
    if let Some(task_id) = task_id {
        let found: Option<Uuid> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1 AND deleted_at IS NULL")
                .bind(task_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
        if found != Some(project_id) {
            return Err(ApiError::not_found());
        }
    }
    let mut resolved_task = task_id;
    if let Some(run_id) = run_id {
        let run_row = sqlx::query(
            "SELECT t.project_id, r.task_id FROM runs r JOIN tasks t ON t.id = r.task_id \
             WHERE r.id = $1 AND t.deleted_at IS NULL",
        )
        .bind(run_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        let Some(run_row) = run_row else {
            return Err(ApiError::not_found());
        };
        let run_project: Uuid = run_row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?;
        let run_task: Uuid = run_row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?;
        if run_project != project_id {
            return Err(ApiError::not_found());
        }
        if let Some(task_id) = task_id
            && task_id != run_task
        {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/task_id",
                "mismatch",
                "Task does not match the linked run.",
            )]));
        }
        if resolved_task.is_none() {
            resolved_task = Some(run_task);
        }
    }
    Ok(resolved_task)
}

async fn lock_artifact_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    artifact_id: Uuid,
) -> ApiResult<Option<ArtifactRecord>> {
    let sql = format!("SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(artifact_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_artifact_row).transpose()
}

pub(crate) async fn acquire_blob_lock(
    tx: &mut Transaction<'_, Postgres>,
    hash_key: &str,
) -> ApiResult<()> {
    let key = format!("artifact_blob:{hash_key}");
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0::bigint))")
        .bind(key)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    Ok(())
}

async fn emit_created_event_and_audit(
    tx: &mut Transaction<'_, Postgres>,
    record: &ArtifactRecord,
    actor: ArtifactActor,
    now: OffsetDateTime,
    context: Option<&RequestContext>,
) -> ApiResult<()> {
    let event = NewEvent::new(
        "artifact.created",
        Some(record.project_id),
        actor.queue_actor(),
        json!({
            "artifact_id": record.id.to_string(),
            "kind": record.kind,
            "mime": record.mime,
            "size_bytes": record.size_bytes,
            "sha256": record.sha256,
            "task_id": record.task_id.map(|id| id.to_string()),
            "run_id": record.run_id.map(|id| id.to_string()),
            "source": record.source,
        }),
        now,
    )
    .with_links(record.task_id, record.run_id, record.worker_id)
    .with_resource("artifact", record.id.to_string(), Some(1));
    append_event_in_tx(tx, &event)
        .await
        .map_err(ApiError::from)?;
    let audit = AuditRecord::custom(actor.audit_actor(), "artifact.created")
        .with_project_id(record.project_id)
        .with_target_ref("artifact", record.id)
        .with_metadata(json!({
            "artifact_id": record.id.to_string(),
            "run_id": record.run_id.map(|id| id.to_string()),
            "task_id": record.task_id.map(|id| id.to_string()),
            "mime": record.mime,
            "size_bytes": record.size_bytes,
            "sha256": record.sha256,
            "kind": record.kind,
            "source": record.source,
            "active_content": record.active_content,
        }));
    write_audit_in_tx(tx, audit, context).await
}

#[allow(clippy::too_many_arguments)]
async fn record_mutation_event_and_audit(
    tx: &mut Transaction<'_, Postgres>,
    record: &ArtifactRecord,
    event_type: &'static str,
    actor: ArtifactActor,
    now: OffsetDateTime,
    context: Option<&RequestContext>,
    payload: serde_json::Value,
) -> ApiResult<()> {
    let mut event_payload = json!({
        "artifact_id": record.id.to_string(),
        "project_id": record.project_id.to_string(),
        "task_id": record.task_id.map(|id| id.to_string()),
        "run_id": record.run_id.map(|id| id.to_string()),
        "revision": record.revision,
    });
    if let (Some(target), Some(extra)) = (event_payload.as_object_mut(), payload.as_object()) {
        for (key, value) in extra {
            if let Some(existing) = target.get_mut(key) {
                *existing = value.clone();
            } else {
                target.insert(key.clone(), value.clone());
            }
        }
    }
    let event = NewEvent::new(
        event_type,
        Some(record.project_id),
        actor.queue_actor(),
        event_payload,
        now,
    )
    .with_links(record.task_id, record.run_id, record.worker_id)
    .with_resource(
        "artifact",
        record.id.to_string(),
        u64::try_from(record.revision).ok(),
    );
    append_event_in_tx(tx, &event)
        .await
        .map_err(ApiError::from)?;
    let audit = AuditRecord::custom(actor.audit_actor(), event_type)
        .with_project_id(record.project_id)
        .with_target_ref("artifact", record.id)
        .with_metadata(json!({
            "artifact_id": record.id.to_string(),
            "mime": record.mime,
            "size_bytes": record.size_bytes,
            "revision": record.revision,
            "retention_until": record.retention_until.map(|value| value.to_string()),
            "deleted": record.deleted_at.is_some(),
        }));
    write_audit_in_tx(tx, audit, context).await
}

async fn write_audit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    audit: AuditRecord,
    context: Option<&RequestContext>,
) -> ApiResult<()> {
    let audit = context.map_or(audit.clone(), |ctx| with_request_context(audit, ctx));
    AuditRepository::record_in_tx(tx, &audit)
        .await
        .map(|_| ())
        .map_err(|error: AuditError| audit_error(&error))
}

fn list_cursor_scope(project_id: Uuid, filter: &ArtifactListFilter) -> String {
    format!(
        "artifacts:project:{project_id}:deleted={}:task={}:run={}:kind={}:brief={}",
        filter.include_deleted,
        filter.task_id.map_or_default(|id| id.to_string()),
        filter.run_id.map_or_default(|id| id.to_string()),
        filter.kind.as_deref().unwrap_or_default(),
        filter.include_brief_images,
    )
}

fn lease_lost_error() -> ApiError {
    ApiError::new(ErrorCode::LeaseLost, "Lease is no longer active.")
}

fn store_error(error: &ArtifactStoreError) -> ApiError {
    tracing::error!(
        error = %crate::audit::redact_log_message(&error.to_string()),
        "artifact storage operation failed"
    );
    ApiError::new(
        ErrorCode::DependencyUnavailable,
        "Artifact storage is temporarily unavailable.",
    )
    .with_retry_after_ms(1_000)
}

fn inspection_error(error: ArtifactInspectionError) -> ApiError {
    match error {
        ArtifactInspectionError::TooLarge { max_bytes } => payload_too_large_error(max_bytes),
        ArtifactInspectionError::UnsupportedMediaType => ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Artifact media type is not supported.",
        ),
        ArtifactInspectionError::MalformedMedia(_) => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "invalid_media",
                "Artifact media is malformed.",
            )])
        }
        ArtifactInspectionError::MediaLimit(_) => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "out_of_range",
                "Artifact media exceeds configured limits.",
            )])
        }
        ArtifactInspectionError::SecretDetected => {
            body_validation_failed(vec![ValidationIssue::body(
                "/file",
                "secret_detected",
                "Artifact contains secrets and was rejected.",
            )])
        }
        ArtifactInspectionError::Io => {
            tracing::error!("artifact upload inspection IO failed");
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Artifact storage is temporarily unavailable.",
            )
            .with_retry_after_ms(1_000)
        }
    }
}

/// Validates and normalizes an uploaded kind for handlers/service callers.
///
/// # Errors
///
/// Returns `422 validation_failed` with a body issue at `/kind` when malformed.
pub fn parse_kind_field(raw: Option<&str>) -> ApiResult<Option<String>> {
    match raw {
        None => Ok(None),
        Some(text) => validate_kind(text).map(Some).map_err(|message| {
            body_validation_failed(vec![ValidationIssue::body(
                "/kind",
                "invalid_format",
                message,
            )])
        }),
    }
}
