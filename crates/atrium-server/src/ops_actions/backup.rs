//! Ops backup verification action and restore-drill orchestration plan (P7-03).
//!
//! Reuses the P4-01 artifact verifier (`verify_backup`, `backup_metadata_digest`) and returns
//! counts/digests only (no filesystem paths, storage keys, secrets or file contents). The live
//! server never restores over its own database/artifact root: restore drills are executed by the
//! CLI against a clean disposable database and temporary artifact directory, and live/host restore
//! requires explicit owner approval (documented in `docs/runbooks/backup-restore.md`).

use atrium_contracts::ops::OpsBackupVerificationView;
use atrium_contracts::ops_actions::{
    OpsBackupDatabaseSummary, OpsBackupTableCounts, OpsBackupVerifyResponse,
    OpsReasonedActionRequest, OpsRestoreDrillPlanResponse, OpsRestoreDrillPlanView,
};
use atrium_contracts::time::Timestamp;
use axum::Router;
use axum::extract::{Request, State};
use axum::response::Response;
use axum::routing::post;
use serde_json::json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::AppState;
use crate::api::http::{database_error, timestamp_from_datetime};
use crate::artifacts::{
    ArtifactStore, BackupVerificationReport, backup_metadata_digest, verify_backup,
};
use crate::auth::{Principal, RequestContext};
use crate::error::{ApiError, ApiResult};
use crate::ops_actions::http::{
    IdempotencyClaim, IdempotencyContext, authorize_ops_or_audit, claim_idempotency,
    complete_idempotency, json_action_response, json_value_replay_response, normalize_note,
    parse_idempotency_key, read_action_body, record_ops_action_in_tx,
};

/// Returns the backup action routes merged by the Ops actions router.
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/ops/actions/backup/verify",
            post(verify_backup_action),
        )
        .route(
            "/api/v1/ops/actions/backup/restore-drill-plan",
            post(restore_drill_plan_action),
        )
}

/// Builds the public counts-only verification view from a P4-01 report.
#[must_use]
pub fn verification_view(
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

/// Loads the safe database metadata summary used by backup manifests and verification.
///
/// Returns table counts, artifact status counts, logical metadata bytes, the deterministic
/// artifact metadata digest and the highest applied migration version. Never returns paths or
/// credentials.
///
/// # Errors
///
/// Returns redacted database errors.
#[allow(clippy::too_many_lines)]
pub async fn load_backup_database_summary(pool: &PgPool) -> ApiResult<OpsBackupDatabaseSummary> {
    let counts_row = sqlx::query(
        "SELECT \
            (SELECT count(*) FROM accounts)::bigint AS accounts, \
            (SELECT count(*) FROM projects)::bigint AS projects, \
            (SELECT count(*) FROM tasks)::bigint AS tasks, \
            (SELECT count(*) FROM runs)::bigint AS runs, \
            (SELECT count(*) FROM workers)::bigint AS workers, \
            (SELECT count(*) FROM artifacts)::bigint AS artifacts, \
            (SELECT count(*) FROM audit_events)::bigint AS audit_events, \
            (SELECT count(*) FROM events)::bigint AS events",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| database_error(&error))?;
    let count = |name: &str| -> ApiResult<u64> {
        let value: i64 = counts_row
            .try_get(name)
            .map_err(|error| database_error(&error))?;
        Ok(u64::try_from(value).unwrap_or(0))
    };
    let table_counts = OpsBackupTableCounts {
        accounts: count("accounts")?,
        projects: count("projects")?,
        tasks: count("tasks")?,
        runs: count("runs")?,
        workers: count("workers")?,
        artifacts: count("artifacts")?,
        audit_events: count("audit_events")?,
        events: count("events")?,
    };
    let artifact_row = sqlx::query(
        "SELECT \
            count(*)::bigint AS total_artifacts, \
            count(*) FILTER (WHERE deleted_at IS NULL AND purged_at IS NULL)::bigint \
                AS active_artifacts, \
            count(*) FILTER (WHERE deleted_at IS NOT NULL AND purged_at IS NULL)::bigint \
                AS soft_deleted_artifacts, \
            count(*) FILTER (WHERE purged_at IS NOT NULL)::bigint AS purged_artifacts, \
            COALESCE(sum(size_bytes) FILTER (WHERE purged_at IS NULL), 0)::bigint \
                AS total_metadata_bytes \
         FROM artifacts",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| database_error(&error))?;
    let artifact_count = |name: &str| -> ApiResult<u64> {
        let value: i64 = artifact_row
            .try_get(name)
            .map_err(|error| database_error(&error))?;
        Ok(u64::try_from(value).unwrap_or(0))
    };
    let metadata_digest = backup_metadata_digest(pool).await?;
    let migration_version = match sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(MAX(version), 0)::bigint FROM _sqlx_migrations",
    )
    .fetch_one(pool)
    .await
    {
        Ok(version) => u64::try_from(version).unwrap_or(0),
        Err(_) => 0,
    };
    Ok(OpsBackupDatabaseSummary {
        table_counts,
        total_artifacts: artifact_count("total_artifacts")?,
        active_artifacts: artifact_count("active_artifacts")?,
        soft_deleted_artifacts: artifact_count("soft_deleted_artifacts")?,
        purged_artifacts: artifact_count("purged_artifacts")?,
        total_metadata_bytes: artifact_count("total_metadata_bytes")?,
        metadata_digest,
        migration_version,
    })
}

/// Runs P4-01 backup verification over the live pool/artifact store and builds the safe response.
///
/// # Errors
///
/// Returns redacted database/storage errors.
pub async fn run_backup_verification(
    pool: &PgPool,
    store: &ArtifactStore,
    verified_at: Timestamp,
) -> ApiResult<OpsBackupVerifyResponse> {
    let report = verify_backup(pool, store).await?;
    let metadata_digest = backup_metadata_digest(pool).await?;
    let view = verification_view(&report, verified_at);
    Ok(OpsBackupVerifyResponse {
        verified_at,
        healthy: view.healthy,
        metadata_digest,
        report: view,
        replayed: false,
    })
}

/// Builds the fixed safe restore-drill orchestration plan.
#[must_use]
pub fn restore_drill_plan() -> OpsRestoreDrillPlanView {
    OpsRestoreDrillPlanView {
        plan_version: 1,
        requires_owner_approval: true,
        uses_disposable_database_and_artifact_root: true,
        steps: vec![
            "Drain worker claims and let active leases finish or time out (deploy drain runbook).".to_owned(),
            "Create a clean disposable PostgreSQL database and empty temporary artifact root; never overwrite live data.".to_owned(),
            "Verify the backup manifest, dump hash and artifact blob hashes/sizes before restoring.".to_owned(),
            "Restore the dump into the disposable database and copy the artifact snapshot into the temporary root.".to_owned(),
            "Verify table counts, artifact metadata digest, blob sha256/size and verify_backup health with zero missing/corrupt/unsafe entries.".to_owned(),
            "Drop the disposable database and remove the temporary root; live or host restores require explicit owner approval.".to_owned(),
        ],
        cli_command_template: "atrium-cli ops backup restore-drill --backup-dir <BACKUP_DIR> --admin-database-url-env <TEMP_DB_ADMIN_URL_ENV>".to_owned(),
        verification_checks: vec![
            "manifest_valid".to_owned(),
            "dump_size_and_sha256".to_owned(),
            "artifact_entries_size_and_sha256".to_owned(),
            "artifact_metadata_digest".to_owned(),
            "core_table_counts".to_owned(),
            "verify_backup_healthy".to_owned(),
        ],
    }
}

fn backup_action_target_id(context: &RequestContext) -> Uuid {
    context.request_id
}

async fn verify_backup_action(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.backup_verified";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = "POST /api/v1/ops/actions/backup/verify".to_owned();
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
    let note = normalize_note(body.note.as_deref());
    let idem = IdempotencyContext::from_request(&actor, &route, idem_key, &raw_body);
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(idem) = &idem {
        match claim_idempotency(&mut tx, idem, now).await? {
            IdempotencyClaim::Replay(value) => {
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }
    let verified_at = timestamp_from_datetime(now)?;
    let response =
        run_backup_verification(state.pool(), state.artifact_store(), verified_at).await?;
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "backup",
        backup_action_target_id(&context),
        None,
        body.reason_code,
        note.as_deref(),
        false,
        json!({
            "operation": "backup_verify",
            "healthy": response.healthy,
            "metadata_digest": response.metadata_digest,
            "total_artifacts": response.report.total_artifacts,
            "referenced_blobs": response.report.referenced_blobs,
            "verified_blobs": response.report.verified_blobs,
            "missing_blobs": response.report.missing_blobs,
            "hash_mismatches": response.report.hash_mismatches,
            "size_mismatches": response.report.size_mismatches,
            "unsafe_blobs": response.report.unsafe_blobs,
        }),
        None,
        now,
    )
    .await?;
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_action_response(&response)
}

async fn restore_drill_plan_action(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let action_key = "ops.restore_drill_planned";
    let actor = authorize_ops_or_audit(&state, &principal, &context, action_key, true).await?;
    let idem_key = parse_idempotency_key(request.headers())?;
    let route = "POST /api/v1/ops/actions/backup/restore-drill-plan".to_owned();
    let (body, raw_body) = read_action_body::<OpsReasonedActionRequest>(request).await?;
    let note = normalize_note(body.note.as_deref());
    let idem = IdempotencyContext::from_request(&actor, &route, idem_key, &raw_body);
    let now = state.auth().now();
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    if let Some(idem) = &idem {
        match claim_idempotency(&mut tx, idem, now).await? {
            IdempotencyClaim::Replay(value) => {
                tx.commit().await.map_err(|error| database_error(&error))?;
                return json_value_replay_response(value);
            }
            IdempotencyClaim::Proceed => {}
        }
    }
    let response = OpsRestoreDrillPlanResponse {
        plan: restore_drill_plan(),
        replayed: false,
    };
    record_ops_action_in_tx(
        &mut tx,
        &actor,
        &context,
        action_key,
        "backup",
        backup_action_target_id(&context),
        None,
        body.reason_code,
        note.as_deref(),
        false,
        json!({
            "operation": "restore_drill_plan",
            "plan_version": response.plan.plan_version,
            "requires_owner_approval": true,
        }),
        None,
        now,
    )
    .await?;
    if let Some(idem) = &idem {
        let value = serde_json::to_value(&response).map_err(|_| ApiError::internal_error())?;
        complete_idempotency(&mut tx, idem, &value).await?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_action_response(&response)
}
