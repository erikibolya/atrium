//! Permanent delete lifecycle and worker cleanup job contract (P9-08).
//!
//! Soft delete (`DELETE /api/v1/projects/{id}`, `DELETE /api/v1/tasks/{id}`) is preserved
//! unchanged. Permanent delete is only reachable through the explicit typed-confirmation routes:
//!
//! - `POST /api/v1/projects/{project_id}/permanent-delete`
//! - `POST /api/v1/tasks/{task_id}/permanent-delete`
//! - `POST /api/v1/worker/delete-cleanup/claim`
//! - `POST /api/v1/worker/delete-cleanup/{job_id}/result`
//!
//! Permanent delete tombstones the target (`deleted_at` + `permanently_deleted_at`), removes
//! mutable owned links/budget rows and marks artifact metadata deleted. Immutable append-only
//! audit/events/evidence rows stay referenceable through the retained tombstone row; the schema's
//! append-only triggers forbid hard-deleting those rows. The repository checkout is never a
//! target. Recorded task/branch/evidence/intake inventory is queued in `delete_cleanup_jobs` for
//! worker-owned cleanup.

use std::collections::BTreeSet;

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::ids::{LeaseId, ProjectId, RunId, TaskId, WorkerId};
use atrium_contracts::lifecycle::{
    DeleteCleanupInventory, DeleteCleanupJobStatus, DeleteCleanupJobView,
    DeleteCleanupResultStatus, PermanentDeleteProjectRequest, PermanentDeleteProjectResponse,
    PermanentDeleteSummary, PermanentDeleteTargetType, PermanentDeleteTaskRequest,
    PermanentDeleteTaskResponse, WorkerDeleteCleanupClaimRequest, WorkerDeleteCleanupClaimResponse,
    WorkerDeleteCleanupJobDispatch, WorkerDeleteCleanupResultRequest,
    WorkerDeleteCleanupResultResponse,
};
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    Actor, MutationCredential, check_pat_project, record_audit_in_tx, require_actor,
};
use crate::api::http::{
    check_expected_revision, conflict_error, database_error, json_ok, lock_error, parse_if_match,
    parse_path_uuid, read_json_body, timestamp_from_datetime, validate_body,
};
use crate::audit::AuditRecord;
use crate::auth::{
    Principal, RequestContext, generate_session_token, hash_secret, verify_hashed_secret,
};
use crate::authz::{AccessPolicy, Capability};
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::QueueActor;
use crate::queue::tx::{
    NewEvent, append_event_in_tx, record_audit_in_tx as record_queue_audit_in_tx,
};
use crate::tokens::principal_has_scope;

/// Default worker cleanup lease TTL.
const CLEANUP_LEASE_TTL: Duration = Duration::seconds(120);
/// SQL columns returned for cleanup job views.
const CLEANUP_JOB_COLUMNS: &str = concat!(
    "id, receipt_id, target_type, target_id, project_id, kind, status, payload, attempts, ",
    "worker_id, lease_id, lease_token_hash, lease_expires_at, result, last_error_code, ",
    "last_error_message, started_at, finished_at, created_at, updated_at"
);

/// Returns the permanent delete router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/permanent-delete",
            post(permanently_delete_project),
        )
        .route(
            "/api/v1/tasks/{task_id}/permanent-delete",
            post(permanently_delete_task),
        )
        .route(
            "/api/v1/worker/delete-cleanup/claim",
            post(worker_claim_delete_cleanup),
        )
        .route(
            "/api/v1/worker/delete-cleanup/{job_id}/result",
            post(worker_submit_delete_cleanup_result),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

#[derive(Debug, Clone)]
struct LockedProject {
    name: String,
    status: String,
    revision: u64,
    deleted_at: Option<OffsetDateTime>,
    permanently_deleted_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone)]
struct LockedTask {
    id: Uuid,
    project_id: Uuid,
    parent_id: Option<Uuid>,
    title: String,
    status: String,
    branch_name: Option<String>,
    revision: u64,
    permanently_deleted_at: Option<OffsetDateTime>,
}

fn conflict_with_reason(message: &'static str, reason: &'static str, extra: Value) -> ApiError {
    let mut details = match extra {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    details.insert("reason".to_owned(), Value::String(reason.to_owned()));
    ApiError::new(ErrorCode::Conflict, message).with_details(Value::Object(details))
}

fn parse_i64_revision(raw: i64) -> u64 {
    u64::try_from(raw).unwrap_or(0)
}

async fn lock_project_row(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<Option<LockedProject>> {
    let row = sqlx::query(
        "SELECT name, status, revision, deleted_at, permanently_deleted_at \
         FROM projects WHERE id = $1 FOR UPDATE",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(LockedProject {
        revision: parse_i64_revision(
            row.try_get("revision")
                .map_err(|_| ApiError::internal_error())?,
        ),
        name: row
            .try_get("name")
            .map_err(|_| ApiError::internal_error())?,
        status: row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?,
        deleted_at: row
            .try_get("deleted_at")
            .map_err(|_| ApiError::internal_error())?,
        permanently_deleted_at: row
            .try_get("permanently_deleted_at")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

async fn lock_task_row(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
) -> ApiResult<Option<LockedTask>> {
    let row = sqlx::query(
        "SELECT id, project_id, parent_id, title, status, branch_name, revision, permanently_deleted_at \
         FROM tasks WHERE id = $1 FOR UPDATE",
    )
    .bind(task_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(Some(LockedTask {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        parent_id: row
            .try_get("parent_id")
            .map_err(|_| ApiError::internal_error())?,
        project_id: row
            .try_get("project_id")
            .map_err(|_| ApiError::internal_error())?,
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        status: row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?,
        branch_name: row
            .try_get("branch_name")
            .map_err(|_| ApiError::internal_error())?,
        revision: parse_i64_revision(revision),
        permanently_deleted_at: row
            .try_get("permanently_deleted_at")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

async fn project_role_in_tx(
    connection: &mut PgConnection,
    project_id: Uuid,
    account_id: Uuid,
) -> ApiResult<Option<atrium_contracts::projects::ProjectRole>> {
    let row = sqlx::query(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(account_id)
    .fetch_optional(connection)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let role: String = row
        .try_get("role")
        .map_err(|_| ApiError::internal_error())?;
    match role.as_str() {
        "manager" => Ok(Some(atrium_contracts::projects::ProjectRole::Manager)),
        "member" => Ok(Some(atrium_contracts::projects::ProjectRole::Member)),
        "viewer" => Ok(Some(atrium_contracts::projects::ProjectRole::Viewer)),
        "tester" => Ok(Some(atrium_contracts::projects::ProjectRole::Tester)),
        _ => Err(ApiError::internal_error()),
    }
}

async fn is_receipt_actor_or_admin(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    actor: &Actor<'_>,
) -> ApiResult<bool> {
    if AccessPolicy::is_global_admin(actor.global_role) {
        return Ok(true);
    }
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM delete_receipts \
         WHERE target_type = 'project' AND target_id = $1 AND actor_account_id = $2)",
    )
    .bind(project_id)
    .bind(actor.account_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(exists)
}

/// Locks and authorizes a project for permanent delete/task delete.
///
/// Soft-deleted rows stay reachable by id for the explicit permanent delete and idempotent
/// replay; ordinary reads still hide them through `deleted_at IS NULL` filters. When a project
/// was already permanently deleted and its memberships were cleaned, the original receipt actor
/// (or a global admin) keeps idempotent replay access while outsiders still receive 404.
async fn lock_and_authorize_lifecycle_project(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    actor: &Actor<'_>,
    allow_permanently_deleted_replay: bool,
) -> ApiResult<LockedProject> {
    // The task route carries no project id. Hide projects outside the
    // token's allowlist before looking up roles, confirmations or receipts.
    let scope = if allow_permanently_deleted_replay {
        "project:write"
    } else {
        "task:write"
    };
    check_pat_project(actor.principal, project_id, &[scope], true)?;
    let Some(project) = lock_project_row(tx, project_id).await? else {
        return Err(ApiError::not_found());
    };
    if project.permanently_deleted_at.is_some() {
        return if allow_permanently_deleted_replay
            && actor.principal.kind == PrincipalKind::Session
            && is_receipt_actor_or_admin(tx, project_id, actor).await?
        {
            Ok(project)
        } else {
            Err(ApiError::not_found())
        };
    }
    let role = project_role_in_tx(tx.as_mut(), project_id, actor.account_id).await?;
    if !AccessPolicy::can_view_project(actor.global_role, role) {
        return Err(ApiError::not_found());
    }
    if !AccessPolicy::can(actor.global_role, role, Capability::ProjectArchive) {
        return Err(crate::api::http::forbidden_error());
    }
    Ok(project)
}

fn safe_branch_candidate(task_id: Uuid, candidate: &str) -> Option<String> {
    let trimmed = candidate.trim();
    if trimmed.is_empty() || trimmed.len() > 200 || trimmed.contains(char::is_control) {
        return None;
    }
    let id = task_id.to_string();
    let canonical = format!("atrium/task-{id}");
    if trimmed == canonical
        || trimmed == format!("atrium/{id}")
        || (trimmed.starts_with("atrium/task-") && trimmed.contains(&id))
    {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

async fn build_task_cleanup_inventory(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    task_branch: Option<&str>,
) -> ApiResult<(DeleteCleanupInventory, Vec<Uuid>)> {
    let rows = sqlx::query(
        "SELECT id, branch_name FROM runs WHERE task_id = $1 ORDER BY created_at ASC, id ASC",
    )
    .bind(task_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut run_ids = Vec::with_capacity(rows.len());
    let mut branches = BTreeSet::new();
    branches.insert(format!("atrium/task-{task_id}"));
    if let Some(branch) = task_branch.and_then(|value| safe_branch_candidate(task_id, value)) {
        branches.insert(branch);
    }
    let mut evidence_directories = Vec::with_capacity(rows.len());
    for row in rows {
        let run_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        run_ids.push(run_id);
        if let Some(branch) = row
            .try_get::<Option<String>, _>("branch_name")
            .map_err(|_| ApiError::internal_error())?
            .as_deref()
            .and_then(|value| safe_branch_candidate(task_id, value))
        {
            branches.insert(branch);
        }
        evidence_directories.push(format!(".atrium/evidence/{run_id}"));
    }
    let inventory = DeleteCleanupInventory {
        task_ids: vec![TaskId::from_uuid(task_id)],
        run_ids: run_ids.iter().copied().map(RunId::from_uuid).collect(),
        branches: branches.into_iter().collect(),
        evidence_directories,
        intake_directories: vec![format!(".atrium/intake/{task_id}")],
        repository_untouched: true,
    };
    Ok((inventory, run_ids))
}

async fn build_project_cleanup_inventory(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
) -> ApiResult<(DeleteCleanupInventory, Vec<(Uuid, Option<String>)>)> {
    let rows = sqlx::query(
        "SELECT id, branch_name FROM tasks \
         WHERE project_id = $1 AND permanently_deleted_at IS NULL \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut tasks = Vec::with_capacity(rows.len());
    let mut task_ids = Vec::with_capacity(rows.len());
    let mut run_ids = Vec::new();
    let mut branches = BTreeSet::new();
    let mut evidence_directories = Vec::new();
    let mut intake_directories = Vec::with_capacity(rows.len());
    for row in rows {
        let task_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let branch: Option<String> = row
            .try_get("branch_name")
            .map_err(|_| ApiError::internal_error())?;
        task_ids.push(task_id);
        intake_directories.push(format!(".atrium/intake/{task_id}"));
        let (task_inventory, _task_runs) =
            build_task_cleanup_inventory(tx, task_id, branch.as_deref()).await?;
        run_ids.extend(task_inventory.run_ids.iter().map(|id| id.as_uuid()));
        branches.extend(task_inventory.branches);
        evidence_directories.extend(task_inventory.evidence_directories);
        tasks.push((task_id, branch));
    }
    let inventory = DeleteCleanupInventory {
        task_ids: task_ids.iter().copied().map(TaskId::from_uuid).collect(),
        run_ids: run_ids.iter().copied().map(RunId::from_uuid).collect(),
        branches: branches.into_iter().collect(),
        evidence_directories,
        intake_directories,
        repository_untouched: true,
    };
    Ok((inventory, tasks))
}

#[allow(clippy::too_many_lines)]
async fn check_project_active_work(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let active_run = sqlx::query(
        "SELECT r.id, r.status FROM runs r JOIN tasks t ON t.id = r.task_id \
         WHERE t.project_id = $1 \
           AND r.status IN ('starting', 'running', 'waiting_for_approval') \
         ORDER BY r.created_at ASC, r.id ASC LIMIT 1 FOR UPDATE OF r",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(row) = active_run {
        let run_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        return Err(conflict_with_reason(
            "Project has an active run and cannot be permanently deleted.",
            "active_run",
            json!({ "run_id": run_id, "status": status }),
        ));
    }

    let active_task = sqlx::query(
        "SELECT id, status FROM tasks \
         WHERE project_id = $1 AND deleted_at IS NULL \
           AND status IN ('running', 'review') \
         ORDER BY created_at ASC, id ASC LIMIT 1",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(row) = active_task {
        let task_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        return Err(conflict_with_reason(
            "Project has a running or in-review task and cannot be permanently deleted.",
            "active_task",
            json!({ "task_id": task_id, "status": status }),
        ));
    }

    let command_rows = sqlx::query(
        "SELECT id, status, command_lease_deadline(lease_expires_at, lease_renewed_at, $2) AS lease_expires_at FROM worker_commands \
         WHERE project_id = $1 AND status IN ('queued', 'claimed', 'running') \
         ORDER BY created_at ASC, id ASC FOR UPDATE",
    )
    .bind(project_id)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut pending_command: Option<Uuid> = None;
    for row in &command_rows {
        let command_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let lease_expires_at: Option<OffsetDateTime> = row
            .try_get("lease_expires_at")
            .map_err(|_| ApiError::internal_error())?;
        if matches!(status.as_str(), "claimed" | "running")
            && lease_expires_at.is_some_and(|expires| expires > now)
        {
            return Err(conflict_with_reason(
                "Project has a live worker lease and cannot be permanently deleted.",
                "live_lease",
                json!({ "command_id": command_id }),
            ));
        }
        if pending_command.is_none() {
            pending_command = Some(command_id);
        }
    }
    if let Some(command_id) = pending_command {
        return Err(conflict_with_reason(
            "Project has pending worker commands and cannot be permanently deleted.",
            "pending_commands",
            json!({ "command_id": command_id }),
        ));
    }

    let pending_sync: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM checkout_sync_jobs \
         WHERE project_id = $1 AND status IN ('queued', 'running', 'awaiting_merge') \
         ORDER BY created_at ASC, id ASC LIMIT 1 FOR UPDATE",
    )
    .bind(project_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(job_id) = pending_sync {
        return Err(conflict_with_reason(
            "Project has pending worker jobs and cannot be permanently deleted.",
            "pending_commands",
            json!({ "job_id": job_id, "source": "checkout_sync" }),
        ));
    }

    if let Some((job_id, source)) =
        crate::projects::pending_preview_job(tx.as_mut(), project_id).await?
    {
        return Err(conflict_with_reason(
            "Project has pending worker jobs and cannot be permanently deleted.",
            "pending_commands",
            json!({ "job_id": job_id, "source": source }),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn check_task_active_work(
    tx: &mut Transaction<'_, Postgres>,
    task: &LockedTask,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let active_run = sqlx::query(
        "SELECT id, status FROM runs \
         WHERE task_id = $1 AND status IN ('starting', 'running', 'waiting_for_approval') \
         ORDER BY created_at ASC, id ASC LIMIT 1 FOR UPDATE",
    )
    .bind(task.id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(row) = active_run {
        let run_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        return Err(conflict_with_reason(
            "Task has an active run and cannot be permanently deleted.",
            "active_run",
            json!({ "run_id": run_id, "status": status }),
        ));
    }

    let command_rows = sqlx::query(
        "SELECT id, status, command_lease_deadline(lease_expires_at, lease_renewed_at, $2) AS lease_expires_at FROM worker_commands \
         WHERE task_id = $1 AND status IN ('queued', 'claimed', 'running') \
         ORDER BY created_at ASC, id ASC FOR UPDATE",
    )
    .bind(task.id)
    .bind(crate::queue::DEFAULT_LEASE_TTL)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut pending_command: Option<Uuid> = None;
    for row in &command_rows {
        let command_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
        let status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let lease_expires_at: Option<OffsetDateTime> = row
            .try_get("lease_expires_at")
            .map_err(|_| ApiError::internal_error())?;
        if matches!(status.as_str(), "claimed" | "running")
            && lease_expires_at.is_some_and(|expires| expires > now)
        {
            return Err(conflict_with_reason(
                "Task has a live worker lease and cannot be permanently deleted.",
                "live_lease",
                json!({ "command_id": command_id }),
            ));
        }
        if pending_command.is_none() {
            pending_command = Some(command_id);
        }
    }
    if let Some(command_id) = pending_command {
        return Err(conflict_with_reason(
            "Task has pending worker commands and cannot be permanently deleted.",
            "pending_commands",
            json!({ "command_id": command_id }),
        ));
    }

    let pending_sync: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM checkout_sync_jobs \
         WHERE task_id = $1 AND status IN ('queued', 'running', 'awaiting_merge') \
         ORDER BY created_at ASC, id ASC LIMIT 1 FOR UPDATE",
    )
    .bind(task.id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(job_id) = pending_sync {
        return Err(conflict_with_reason(
            "Task has pending worker jobs and cannot be permanently deleted.",
            "pending_commands",
            json!({ "job_id": job_id, "source": "checkout_sync" }),
        ));
    }

    let pending_render: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM design_render_jobs \
         WHERE task_id = $1 AND state IN ('queued', 'running') \
         ORDER BY created_at ASC, id ASC LIMIT 1 FOR UPDATE",
    )
    .bind(task.id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(job_id) = pending_render {
        return Err(conflict_with_reason(
            "Task has pending worker jobs and cannot be permanently deleted.",
            "pending_commands",
            json!({ "job_id": job_id, "source": "design_render" }),
        ));
    }

    let pending_preview: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM preview_rebuild_jobs p \
         JOIN design_studies s ON s.id = p.study_id \
         WHERE s.task_id = $1 AND p.state IN ('queued', 'running') \
         ORDER BY p.created_at ASC, p.id ASC LIMIT 1 FOR UPDATE OF p",
    )
    .bind(task.id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if let Some(job_id) = pending_preview {
        return Err(conflict_with_reason(
            "Task has pending worker jobs and cannot be permanently deleted.",
            "pending_commands",
            json!({ "job_id": job_id, "source": "preview_rebuild" }),
        ));
    }

    if task.status == "running" {
        return Err(conflict_with_reason(
            "Task is Running and cannot be permanently deleted.",
            "task_running",
            json!({ "status": task.status }),
        ));
    }
    if task.status == "review" {
        return Err(conflict_with_reason(
            "Task is in Review and cannot be permanently deleted.",
            "task_in_review",
            json!({ "status": task.status }),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn purge_task_owned_rows(
    tx: &mut Transaction<'_, Postgres>,
    task_id: Uuid,
    project_id: Uuid,
    actor_account_id: Uuid,
    now: OffsetDateTime,
    summary: &mut PermanentDeleteSummary,
) -> ApiResult<()> {
    let edges =
        sqlx::query("DELETE FROM task_dependencies WHERE task_id = $1 OR depends_on_task_id = $1")
            .bind(task_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .rows_affected();
    summary.dependency_edges_removed = summary.dependency_edges_removed.saturating_add(edges);

    let brief_links =
        sqlx::query("DELETE FROM brief_node_links WHERE task_id = $1 OR parent_task_id = $1")
            .bind(task_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .rows_affected();
    summary.brief_links_removed = summary.brief_links_removed.saturating_add(brief_links);

    let visual_links = sqlx::query("DELETE FROM visual_task_links WHERE task_id = $1")
        .bind(task_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.visual_links_removed = summary.visual_links_removed.saturating_add(visual_links);

    let proposals = sqlx::query(
        "DELETE FROM mcp_capture_proposals \
         WHERE task_id = $1 OR run_id IN (SELECT id FROM runs WHERE task_id = $1)",
    )
    .bind(task_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.proposals_removed = summary.proposals_removed.saturating_add(proposals);

    sqlx::query(
        "UPDATE checkout_sync_jobs SET task_id = NULL, run_id = NULL, updated_at = $2 \
         WHERE task_id = $1 OR run_id IN (SELECT id FROM runs WHERE task_id = $1)",
    )
    .bind(task_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    let notifications = sqlx::query(
        "DELETE FROM notifications \
         WHERE task_id = $1 OR run_id IN (SELECT id FROM runs WHERE task_id = $1)",
    )
    .bind(task_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.notifications_removed = summary.notifications_removed.saturating_add(notifications);

    let comments = sqlx::query(
        "UPDATE visual_comments SET body = '', deleted = true, deleted_at = $3, \
             deleted_by = $4, revision = revision + 1, updated_at = $3 \
         WHERE project_id = $2 AND NOT deleted \
           AND ((target_kind = 'task' AND target_id = $1) \
                OR (target_kind = 'run' AND target_id IN (SELECT id FROM runs WHERE task_id = $1)))",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(now)
    .bind(actor_account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.comments_scrubbed = summary.comments_scrubbed.saturating_add(comments);

    let reservations = sqlx::query("DELETE FROM budget_reservations WHERE task_id = $1")
        .bind(task_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    let waits = sqlx::query("DELETE FROM budget_waits WHERE task_id = $1")
        .bind(task_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    let limits = sqlx::query("DELETE FROM budget_limits WHERE task_id = $1")
        .bind(task_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.budgets_removed = summary
        .budgets_removed
        .saturating_add(reservations)
        .saturating_add(waits)
        .saturating_add(limits);

    let artifacts = sqlx::query(
        "UPDATE artifacts SET deleted_at = $3, \
             deleted_by = COALESCE(deleted_by, $4), updated_at = $3, revision = revision + 1 \
         WHERE project_id = $2 AND purged_at IS NULL AND deleted_at IS NULL \
           AND (task_id = $1 OR run_id IN (SELECT id FROM runs WHERE task_id = $1))",
    )
    .bind(task_id)
    .bind(project_id)
    .bind(now)
    .bind(actor_account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.artifacts_marked_deleted = summary.artifacts_marked_deleted.saturating_add(artifacts);

    let tombstoned = sqlx::query(
        "UPDATE tasks SET deleted_at = COALESCE(deleted_at, $2), permanently_deleted_at = $2, \
             updated_at = $2, updated_by = COALESCE($3, updated_by), revision = revision + 1 \
         WHERE id = $1 AND permanently_deleted_at IS NULL",
    )
    .bind(task_id)
    .bind(now)
    .bind(actor_account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.tasks_tombstoned = summary.tasks_tombstoned.saturating_add(tombstoned);
    Ok(())
}

fn map_cleanup_job_row(row: &sqlx::postgres::PgRow) -> ApiResult<DeleteCleanupJobView> {
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let receipt_id: Uuid = row
        .try_get("receipt_id")
        .map_err(|_| ApiError::internal_error())?;
    let target_id: Uuid = row
        .try_get("target_id")
        .map_err(|_| ApiError::internal_error())?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let target_type_raw: String = row
        .try_get("target_type")
        .map_err(|_| ApiError::internal_error())?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let payload: Json<Value> = row
        .try_get("payload")
        .map_err(|_| ApiError::internal_error())?;
    let inventory: DeleteCleanupInventory =
        serde_json::from_value(payload.0).map_err(|_| ApiError::internal_error())?;
    let attempts: i32 = row
        .try_get("attempts")
        .map_err(|_| ApiError::internal_error())?;
    let started_at: Option<OffsetDateTime> = row
        .try_get("started_at")
        .map_err(|_| ApiError::internal_error())?;
    let finished_at: Option<OffsetDateTime> = row
        .try_get("finished_at")
        .map_err(|_| ApiError::internal_error())?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|_| ApiError::internal_error())?;
    let updated_at: OffsetDateTime = row
        .try_get("updated_at")
        .map_err(|_| ApiError::internal_error())?;
    let last_error_code: Option<String> = row
        .try_get("last_error_code")
        .map_err(|_| ApiError::internal_error())?;
    Ok(DeleteCleanupJobView {
        id: id.to_string(),
        receipt_id: receipt_id.to_string(),
        target_type: PermanentDeleteTargetType::parse(&target_type_raw)
            .ok_or_else(ApiError::internal_error)?,
        target_id: target_id.to_string(),
        project_id: ProjectId::from_uuid(project_id),
        kind: row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?,
        status: DeleteCleanupJobStatus::parse(&status_raw).ok_or_else(ApiError::internal_error)?,
        inventory,
        attempts: u32::try_from(attempts).unwrap_or(0),
        created_at: timestamp_from_datetime(created_at)?,
        updated_at: timestamp_from_datetime(updated_at)?,
        started_at: started_at.map(timestamp_from_datetime).transpose()?,
        finished_at: finished_at.map(timestamp_from_datetime).transpose()?,
        last_error_code,
    })
}

#[allow(clippy::too_many_arguments)]
async fn insert_receipt_and_cleanup_job(
    tx: &mut Transaction<'_, Postgres>,
    target_type: PermanentDeleteTargetType,
    target_id: Uuid,
    project_id: Uuid,
    target_name: &str,
    target_revision: u64,
    actor_account_id: Uuid,
    replacement: Option<(Uuid, i64)>,
    summary: &PermanentDeleteSummary,
    inventory: &DeleteCleanupInventory,
    now: OffsetDateTime,
) -> ApiResult<(Uuid, DeleteCleanupJobView)> {
    let receipt_id = Uuid::now_v7();
    let summary_json = serde_json::to_value(summary).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO delete_receipts \
         (id, target_type, target_id, project_id, target_name, actor_account_id, \
          replacement_project_id, summary, created_at, target_revision, replacement_revision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(receipt_id)
    .bind(target_type.as_str())
    .bind(target_id)
    .bind(project_id)
    .bind(target_name)
    .bind(actor_account_id)
    .bind(replacement.map(|(id, _)| id))
    .bind(Json(summary_json))
    .bind(now)
    .bind(i64::try_from(target_revision).map_err(|_| ApiError::internal_error())?)
    .bind(replacement.map(|(_, revision)| revision))
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    let job_id = Uuid::now_v7();
    let inventory_json = serde_json::to_value(inventory).map_err(|_| ApiError::internal_error())?;
    let sql = format!(
        "INSERT INTO delete_cleanup_jobs \
         (id, receipt_id, target_type, target_id, project_id, kind, status, payload, \
          created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'workspace_artifacts', 'queued', $6, $7, $7) \
         RETURNING {CLEANUP_JOB_COLUMNS}"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .bind(receipt_id)
        .bind(target_type.as_str())
        .bind(target_id)
        .bind(project_id)
        .bind(Json(inventory_json))
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let job = map_cleanup_job_row(&row)?;
    Ok((receipt_id, job))
}

async fn load_receipt_replay(
    tx: &mut Transaction<'_, Postgres>,
    target_type: PermanentDeleteTargetType,
    target_id: Uuid,
    expected: Option<u64>,
    if_match: Option<u64>,
    legacy_revision: u64,
    expected_replacement: Option<u64>,
) -> ApiResult<(
    Uuid,
    Option<Uuid>,
    PermanentDeleteSummary,
    DeleteCleanupJobView,
)> {
    let row = sqlx::query(
        "SELECT id, replacement_project_id, summary, target_revision, replacement_revision FROM delete_receipts \
         WHERE target_type = $1 AND target_id = $2",
    )
    .bind(target_type.as_str())
    .bind(target_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::internal_error)?;
    let revision: Option<i64> = row
        .try_get("target_revision")
        .map_err(|_| ApiError::internal_error())?;
    check_expected_revision(
        expected,
        if_match,
        revision.map_or(legacy_revision, parse_i64_revision),
    )?;
    if let Some(expected) = expected_replacement {
        let revision: Option<i64> = row
            .try_get("replacement_revision")
            .map_err(|_| ApiError::internal_error())?;
        let revision = revision
            .ok_or_else(|| conflict_error("The receipt has no recorded replacement revision."))?;
        check_expected_revision(Some(expected), None, parse_i64_revision(revision))?;
    }
    let receipt_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let replacement_project_id: Option<Uuid> = row
        .try_get("replacement_project_id")
        .map_err(|_| ApiError::internal_error())?;
    let summary_json: Json<Value> = row
        .try_get("summary")
        .map_err(|_| ApiError::internal_error())?;
    let summary: PermanentDeleteSummary =
        serde_json::from_value(summary_json.0).map_err(|_| ApiError::internal_error())?;
    let job_sql =
        format!("SELECT {CLEANUP_JOB_COLUMNS} FROM delete_cleanup_jobs WHERE receipt_id = $1");
    let job_row = sqlx::query(sqlx::AssertSqlSafe(job_sql))
        .bind(receipt_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::internal_error)?;
    let job = map_cleanup_job_row(&job_row)?;
    Ok((receipt_id, replacement_project_id, summary, job))
}

/// `POST /api/v1/projects/{project_id}/permanent-delete`.
#[allow(clippy::too_many_lines)]
async fn permanently_delete_project(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let body: PermanentDeleteProjectRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let confirmation = body.confirmation.trim();
    let now = state.auth().now();

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let project = lock_and_authorize_lifecycle_project(&mut tx, project_id, &actor, true).await?;
    if project.permanently_deleted_at.is_none() {
        check_expected_revision(body.expected_revision, if_match, project.revision)?;
    }

    if confirmation != project.name {
        return Err(conflict_with_reason(
            "Project name confirmation does not match.",
            "confirmation_mismatch",
            json!({ "target_type": "project" }),
        ));
    }

    if project.permanently_deleted_at.is_some() {
        let (receipt_id, replacement_project_id, summary, cleanup_job) = load_receipt_replay(
            &mut tx,
            PermanentDeleteTargetType::Project,
            project_id,
            body.expected_revision,
            if_match,
            project.revision,
            body.expected_replacement_revision,
        )
        .await?;
        if body
            .replacement_project_id
            .is_some_and(|id| Some(id.as_uuid()) != replacement_project_id)
        {
            return Err(conflict_with_reason(
                "Replacement project does not match the deletion receipt.",
                "replacement_invalid",
                json!({}),
            ));
        }
        // Only the original receipt actor or an administrator can reach
        // this branch. Permanent deletion already removed the membership.
        credential.check_global(&state, tx.as_mut()).await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        let response = PermanentDeleteProjectResponse {
            deleted: true,
            already_deleted: true,
            target_type: PermanentDeleteTargetType::Project,
            project_id: ProjectId::from_uuid(project_id),
            receipt_id: receipt_id.to_string(),
            replacement_project_id: replacement_project_id.map(ProjectId::from_uuid),
            repository_untouched: true,
            summary,
            cleanup_job,
        };
        return json_ok(&response, None);
    }

    // Keep one other active project stable until commit. Two deletions must
    // never both count the other's uncommitted tombstone as their survivor.
    // Don't wait in the opposite order if both already own their target.
    let target_is_active = project.status == "active" && project.deleted_at.is_none();
    let last_active = target_is_active
        && sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM projects WHERE id <> $1 AND status = 'active' AND deleted_at IS NULL \
           AND permanently_deleted_at IS NULL ORDER BY id LIMIT 1 FOR SHARE NOWAIT",
        )
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| lock_error(&error))?
        .is_none();

    let mut selected_replacement = None;
    if last_active {
        let Some(raw_replacement) = body.replacement_project_id else {
            let other_exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM projects \
                 WHERE id <> $1 AND deleted_at IS NULL AND permanently_deleted_at IS NULL)",
            )
            .bind(project_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            return Err(if other_exists {
                conflict_with_reason(
                    "The last active project cannot be deleted without a replacement project.",
                    "replacement_required",
                    json!({ "last_active_project": true }),
                )
            } else {
                conflict_with_reason(
                    "The last active project cannot be deleted because no replacement project exists.",
                    "last_active_project",
                    json!({ "last_active_project": true }),
                )
            });
        };
        let replacement = raw_replacement.as_uuid();
        check_pat_project(&principal, replacement, &["project:write"], true)?;
        if replacement == project_id {
            return Err(conflict_with_reason(
                "Replacement project is invalid.",
                "replacement_invalid",
                json!({ "replacement_project_id": replacement }),
            ));
        }
        let row = sqlx::query(
            "SELECT status, archived_at, revision FROM projects \
             WHERE id = $1 AND deleted_at IS NULL AND permanently_deleted_at IS NULL FOR UPDATE NOWAIT",
        )
        .bind(replacement)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| lock_error(&error))?;
        let role = project_role_in_tx(tx.as_mut(), replacement, actor.account_id).await?;
        let Some(row) = row.filter(|_| AccessPolicy::can_view_project(actor.global_role, role))
        else {
            return Err(conflict_with_reason(
                "Replacement project is invalid.",
                "replacement_invalid",
                json!({ "replacement_project_id": replacement }),
            ));
        };
        if !AccessPolicy::can(actor.global_role, role, Capability::ProjectArchive) {
            return Err(crate::api::http::forbidden_error());
        }
        let revision: i64 = row
            .try_get("revision")
            .map_err(|_| ApiError::internal_error())?;
        check_expected_revision(
            body.expected_replacement_revision,
            None,
            parse_i64_revision(revision),
        )?;
        let replacement_status: String = row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?;
        let replacement_archived_at: Option<OffsetDateTime> = row
            .try_get("archived_at")
            .map_err(|_| ApiError::internal_error())?;
        if replacement_status == "archived" || replacement_archived_at.is_some() {
            let activated: i64 = sqlx::query_scalar(
                "UPDATE projects SET status = 'active', archived_at = NULL, updated_at = $2 \
                 WHERE id = $1 RETURNING revision",
            )
            .bind(replacement)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            crate::projects::ProjectChange::Restored
                .record(
                    &mut tx,
                    actor.account_id,
                    replacement,
                    parse_i64_revision(activated),
                    now,
                )
                .await?;
        }
        selected_replacement = Some((replacement, revision));
    } else if body.replacement_project_id.is_some() {
        return Err(conflict_with_reason(
            "Replacement project is only valid when deleting the last active project.",
            "replacement_invalid",
            json!({}),
        ));
    }

    // Lock every task row before the authoritative active-work check so a concurrent queue or
    // claim cannot slip a new command/run in between the check and the purge.
    let _locked_tasks: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE project_id = $1 ORDER BY created_at ASC, id ASC FOR UPDATE",
    )
    .bind(project_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;

    check_project_active_work(&mut tx, project_id, now).await?;

    let (inventory, tasks) = build_project_cleanup_inventory(&mut tx, project_id).await?;
    let mut summary = PermanentDeleteSummary::default();

    for (task_id, _branch) in &tasks {
        purge_task_owned_rows(
            &mut tx,
            *task_id,
            project_id,
            actor.account_id,
            now,
            &mut summary,
        )
        .await?;
    }

    // Project-level residue beyond the per-task pass (useful when tasks were already tombstoned).
    let remaining_edges = sqlx::query("DELETE FROM task_dependencies WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.dependency_edges_removed = summary
        .dependency_edges_removed
        .saturating_add(remaining_edges);
    let remaining_brief = sqlx::query("DELETE FROM brief_node_links WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.brief_links_removed = summary.brief_links_removed.saturating_add(remaining_brief);
    let remaining_visual = sqlx::query("DELETE FROM visual_task_links WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.visual_links_removed = summary
        .visual_links_removed
        .saturating_add(remaining_visual);
    let remaining_proposals =
        sqlx::query("DELETE FROM mcp_capture_proposals WHERE project_id = $1")
            .bind(project_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .rows_affected();
    summary.proposals_removed = summary
        .proposals_removed
        .saturating_add(remaining_proposals);
    let remaining_notifications = sqlx::query("DELETE FROM notifications WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.notifications_removed = summary
        .notifications_removed
        .saturating_add(remaining_notifications);
    let remaining_comments = sqlx::query(
        "UPDATE visual_comments SET body = '', deleted = true, deleted_at = $2, \
             deleted_by = $3, revision = revision + 1, updated_at = $2 \
         WHERE project_id = $1 AND NOT deleted",
    )
    .bind(project_id)
    .bind(now)
    .bind(actor.account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.comments_scrubbed = summary.comments_scrubbed.saturating_add(remaining_comments);
    let remaining_artifacts = sqlx::query(
        "UPDATE artifacts SET deleted_at = $2, \
             deleted_by = COALESCE(deleted_by, $3), updated_at = $2, revision = revision + 1 \
         WHERE project_id = $1 AND purged_at IS NULL AND deleted_at IS NULL",
    )
    .bind(project_id)
    .bind(now)
    .bind(actor.account_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .rows_affected();
    summary.artifacts_marked_deleted = summary
        .artifacts_marked_deleted
        .saturating_add(remaining_artifacts);
    let project_budgets =
        sqlx::query("DELETE FROM budget_limits WHERE project_id = $1 AND task_id IS NULL")
            .bind(project_id)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .rows_affected();
    summary.budgets_removed = summary.budgets_removed.saturating_add(project_budgets);

    // These are also authorization inputs. Retain them until after the
    // receipt and audit, then require the actual cleanup to match the receipt.
    let grants: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM project_memberships WHERE project_id=$1)
              + (SELECT count(*) FROM personal_access_token_projects WHERE project_id=$1)",
    )
    .bind(project_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    let grants = u64::try_from(grants).map_err(|_| ApiError::internal_error())?;
    let agent_links = sqlx::query("DELETE FROM agent_token_projects WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    let quotas = sqlx::query("DELETE FROM project_artifact_quotas WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    let roster = sqlx::query("DELETE FROM project_roster_bootstraps WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    summary.membership_links_removed = grants
        .saturating_add(agent_links)
        .saturating_add(quotas)
        .saturating_add(roster);

    let updated: Option<i64> = sqlx::query_scalar(
        "UPDATE projects SET deleted_at = COALESCE(deleted_at, $2), \
             permanently_deleted_at = $2, updated_at = $2 \
         WHERE id = $1 AND permanently_deleted_at IS NULL RETURNING revision",
    )
    .bind(project_id)
    .bind(now)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(deleted_revision) = updated else {
        return Err(conflict_error(
            "The project changed while it was being permanently deleted.",
        ));
    };

    let replacement_project_id = selected_replacement.map(|(id, _)| id);
    let (receipt_id, cleanup_job) = insert_receipt_and_cleanup_job(
        &mut tx,
        PermanentDeleteTargetType::Project,
        project_id,
        project_id,
        &project.name,
        project.revision,
        actor.account_id,
        selected_replacement,
        &summary,
        &inventory,
        now,
    )
    .await?;

    let payload = json!({
        "project_id": project_id,
        "receipt_id": receipt_id,
        "cleanup_job_id": cleanup_job.id,
        "replacement_project_id": replacement_project_id,
        "repository_untouched": true,
        "summary": summary,
    });
    crate::projects::ProjectChange::PermanentlyDeleted
        .record(
            &mut tx,
            actor.account_id,
            project_id,
            parse_i64_revision(deleted_revision),
            now,
        )
        .await?;

    let audit = AuditRecord::custom(actor.audit_actor(), "project.permanently_deleted")
        .with_project_id(project_id)
        .with_target_ref("project", project_id)
        .with_metadata(payload);
    record_audit_in_tx(&mut tx, &context, audit).await?;
    if let Some(replacement) = replacement_project_id {
        credential
            .check(&state, tx.as_mut(), replacement, Capability::ProjectArchive)
            .await?;
    }
    let locked = credential
        .lifecycle(&state, tx.as_mut(), project_id)
        .await?;
    let memberships = sqlx::query("DELETE FROM project_memberships WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    let pat_links = sqlx::query("DELETE FROM personal_access_token_projects WHERE project_id = $1")
        .bind(project_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .rows_affected();
    if memberships.saturating_add(pat_links) != grants {
        return Err(conflict_error(
            "Project grants changed during deletion. Refresh before retrying.",
        ));
    }
    locked.current(&state)?;
    tx.commit().await.map_err(|error| database_error(&error))?;

    let response = PermanentDeleteProjectResponse {
        deleted: true,
        already_deleted: false,
        target_type: PermanentDeleteTargetType::Project,
        project_id: ProjectId::from_uuid(project_id),
        receipt_id: receipt_id.to_string(),
        replacement_project_id: replacement_project_id.map(ProjectId::from_uuid),
        repository_untouched: true,
        summary,
        cleanup_job,
    };
    json_ok(&response, None)
}

/// `POST /api/v1/tasks/{task_id}/permanent-delete`.
#[allow(clippy::too_many_lines)]
async fn permanently_delete_task(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let body: PermanentDeleteTaskRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let confirmation = body.confirmation.trim();
    let now = state.auth().now();

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;

    // Find the owning project without locking, then lock project -> task in the same order used
    // by project permanent delete to avoid lock-order deadlocks.
    let project_id: Option<Uuid> = sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
        .bind(task_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(project_id) = project_id else {
        return Err(ApiError::not_found());
    };
    let project = lock_and_authorize_lifecycle_project(&mut tx, project_id, &actor, false).await?;
    if project.permanently_deleted_at.is_some() {
        return Err(ApiError::not_found());
    }
    let Some(task) = lock_task_row(&mut tx, task_id).await? else {
        return Err(ApiError::not_found());
    };
    if task.project_id != project_id {
        return Err(ApiError::not_found());
    }
    if task.permanently_deleted_at.is_none() {
        check_expected_revision(body.expected_revision, if_match, task.revision)?;
    }

    if confirmation != task.title {
        return Err(conflict_with_reason(
            "Task title confirmation does not match.",
            "confirmation_mismatch",
            json!({ "target_type": "task" }),
        ));
    }

    if task.permanently_deleted_at.is_some() {
        let (receipt_id, _replacement, summary, cleanup_job) = load_receipt_replay(
            &mut tx,
            PermanentDeleteTargetType::Task,
            task_id,
            body.expected_revision,
            if_match,
            task.revision,
            None,
        )
        .await?;
        credential
            .check(&state, tx.as_mut(), project_id, Capability::ProjectArchive)
            .await?;
        tx.commit().await.map_err(|error| database_error(&error))?;
        let response = PermanentDeleteTaskResponse {
            deleted: true,
            already_deleted: true,
            target_type: PermanentDeleteTargetType::Task,
            task_id: TaskId::from_uuid(task_id),
            project_id: ProjectId::from_uuid(project_id),
            receipt_id: receipt_id.to_string(),
            repository_untouched: true,
            summary,
            cleanup_job,
        };
        return json_ok(&response, None);
    }

    check_task_active_work(&mut tx, &task, now).await?;

    let has_children: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM tasks \
         WHERE parent_id = $1 AND id <> $1 AND deleted_at IS NULL)",
    )
    .bind(task_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    if has_children {
        return Err(conflict_with_reason(
            "Tasks with child tasks cannot be permanently deleted.",
            "goal_has_children",
            json!({}),
        ));
    }

    let (inventory, _run_ids) =
        build_task_cleanup_inventory(&mut tx, task_id, task.branch_name.as_deref()).await?;
    let mut summary = PermanentDeleteSummary::default();
    purge_task_owned_rows(
        &mut tx,
        task_id,
        project_id,
        actor.account_id,
        now,
        &mut summary,
    )
    .await?;
    // Keep the original child in the obligation set, including when it was the last child.
    // Receipt replays and whole-project deletion do not request new checks.
    crate::queue::tx::reconcile_parent_in_tx(
        &mut tx,
        task.parent_id,
        task_id,
        None,
        actor.queue_actor(),
        now,
    )
    .await
    .map_err(crate::api::access::map_queue_error)?;

    let (receipt_id, cleanup_job) = insert_receipt_and_cleanup_job(
        &mut tx,
        PermanentDeleteTargetType::Task,
        task_id,
        project_id,
        &task.title,
        task.revision,
        actor.account_id,
        None,
        &summary,
        &inventory,
        now,
    )
    .await?;

    let payload = json!({
        "task_id": task_id,
        "project_id": project_id,
        "receipt_id": receipt_id,
        "cleanup_job_id": cleanup_job.id,
        "repository_untouched": true,
        "summary": summary,
    });
    let event = NewEvent::new(
        "task.permanently_deleted",
        Some(project_id),
        QueueActor::User(actor.account_id),
        payload.clone(),
        now,
    )
    .with_links(Some(task_id), None, None)
    .with_resource("task", task_id.to_string(), None);
    append_event_in_tx(&mut tx, &event)
        .await
        .map_err(ApiError::from)?;
    let audit = AuditRecord::custom(actor.audit_actor(), "task.permanently_deleted")
        .with_project_id(project_id)
        .with_target_ref("task", task_id)
        .with_metadata(payload);
    record_audit_in_tx(&mut tx, &context, audit).await?;
    credential
        .check(&state, tx.as_mut(), project_id, Capability::ProjectArchive)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;

    let response = PermanentDeleteTaskResponse {
        deleted: true,
        already_deleted: false,
        target_type: PermanentDeleteTargetType::Task,
        task_id: TaskId::from_uuid(task_id),
        project_id: ProjectId::from_uuid(project_id),
        receipt_id: receipt_id.to_string(),
        repository_untouched: true,
        summary,
        cleanup_job,
    };
    json_ok(&response, None)
}

fn require_worker_cleanup(principal: &Principal, requested_worker_id: WorkerId) -> ApiResult<Uuid> {
    if principal.kind != PrincipalKind::AgentToken {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Worker routes require an agent token.",
        ));
    }
    let Some(bound_worker) = principal.worker_id else {
        return Err(ApiError::not_found());
    };
    if bound_worker.as_uuid() != requested_worker_id.as_uuid() {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Worker identity does not match the bound agent token.",
        ));
    }
    if !principal_has_scope(principal, "worker:execute") {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Token lacks the required worker scope.",
        ));
    }
    Ok(bound_worker.as_uuid())
}

async fn ensure_worker_not_revoked(state: &AppState, worker_id: Uuid) -> ApiResult<()> {
    let revoked: Option<Option<OffsetDateTime>> =
        sqlx::query_scalar("SELECT revoked_at FROM workers WHERE id = $1")
            .bind(worker_id)
            .fetch_optional(state.pool())
            .await
            .map_err(|error| database_error(&error))?;
    match revoked {
        None => Err(ApiError::not_found()),
        Some(Some(_)) => Err(ApiError::new(
            ErrorCode::Forbidden,
            "Worker registration is revoked.",
        )),
        Some(None) => Ok(()),
    }
}

async fn worker_claim_delete_cleanup(
    State(state): State<AppState>,
    principal: Principal,
    request: Request,
) -> ApiResult<Response> {
    let body: WorkerDeleteCleanupClaimRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let worker_id = require_worker_cleanup(&principal, body.worker_id)?;
    ensure_worker_not_revoked(&state, worker_id).await?;
    let now = state.auth().now();
    let allowed_projects: Vec<Uuid> = principal
        .project_ids
        .iter()
        .map(|project_id| project_id.as_uuid())
        .collect();
    // Cleanup inventories include deleted tasks and branches whose former
    // team can no longer be established. Only a project worker may claim one.
    if allowed_projects.is_empty() || !principal.team_ids.is_empty() {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    // Requeue jobs whose worker lease expired without a result so cleanup is not stranded.
    sqlx::query(
        "UPDATE delete_cleanup_jobs SET status = 'queued', worker_id = NULL, lease_id = NULL, \
             lease_token_hash = NULL, lease_expires_at = NULL, updated_at = $1 \
          WHERE status = 'running' AND lease_expires_at IS NOT NULL AND lease_expires_at <= $1
            AND project_id=ANY($2)",
    )
    .bind(now)
    .bind(&allowed_projects)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let row = sqlx::query(
        "SELECT id, project_id, target_type, payload FROM delete_cleanup_jobs \
         WHERE status = 'queued' AND project_id = ANY($1) \
         ORDER BY created_at ASC, id ASC LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .bind(&allowed_projects)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        tx.commit().await.map_err(|error| database_error(&error))?;
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let job_id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let target_type_raw: String = row
        .try_get("target_type")
        .map_err(|_| ApiError::internal_error())?;
    let target_type =
        PermanentDeleteTargetType::parse(&target_type_raw).ok_or_else(ApiError::internal_error)?;
    let payload: Json<Value> = row
        .try_get("payload")
        .map_err(|_| ApiError::internal_error())?;
    let inventory: DeleteCleanupInventory =
        serde_json::from_value(payload.0).map_err(|_| ApiError::internal_error())?;
    let lease_id = Uuid::now_v7();
    let lease_token = generate_session_token().map_err(|_| ApiError::internal_error())?;
    let lease_token_hash = hash_secret(&lease_token);
    let lease_expires_at = now + CLEANUP_LEASE_TTL;
    sqlx::query(
        "UPDATE delete_cleanup_jobs SET status = 'running', worker_id = $2, lease_id = $3, \
             lease_token_hash = $4, lease_expires_at = $5, attempts = attempts + 1, \
             started_at = COALESCE(started_at, $6), updated_at = $6 \
         WHERE id = $1 AND status = 'queued'",
    )
    .bind(job_id)
    .bind(worker_id)
    .bind(lease_id)
    .bind(&lease_token_hash)
    .bind(lease_expires_at)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    tx.commit().await.map_err(|error| database_error(&error))?;

    let response = WorkerDeleteCleanupClaimResponse {
        job: WorkerDeleteCleanupJobDispatch {
            job_id: job_id.to_string(),
            project_id: ProjectId::from_uuid(project_id),
            target_type,
            lease_id: LeaseId::from_uuid(lease_id),
            lease_token,
            lease_expires_at: timestamp_from_datetime(lease_expires_at)?,
            inventory,
        },
    };
    json_ok(&response, None)
}

#[allow(clippy::too_many_lines)]
async fn worker_submit_delete_cleanup_result(
    State(state): State<AppState>,
    principal: Principal,
    Path(job_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let job_id = parse_path_uuid(&job_id)?;
    let body: WorkerDeleteCleanupResultRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let worker_id = require_worker_cleanup(&principal, body.worker_id)?;
    ensure_worker_not_revoked(&state, worker_id).await?;
    let now = state.auth().now();

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let sql =
        format!("SELECT {CLEANUP_JOB_COLUMNS} FROM delete_cleanup_jobs WHERE id = $1 FOR UPDATE");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(job_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let current = map_cleanup_job_row(&row)?;
    if !principal.team_ids.is_empty() || !principal.project_ids.contains(&current.project_id) {
        return Err(ApiError::not_found());
    }
    let stored_worker_id: Option<Uuid> = row
        .try_get("worker_id")
        .map_err(|_| ApiError::internal_error())?;
    let stored_lease_id: Option<Uuid> = row
        .try_get("lease_id")
        .map_err(|_| ApiError::internal_error())?;
    if current.status == DeleteCleanupJobStatus::Queued
        || stored_worker_id != Some(worker_id)
        || stored_lease_id != Some(body.lease_id.as_uuid())
    {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Cleanup job lease is not active for this worker.",
        ));
    }
    let stored_hash: Option<String> = row
        .try_get("lease_token_hash")
        .map_err(|_| ApiError::internal_error())?;
    if stored_hash
        .as_deref()
        .is_none_or(|stored| !verify_hashed_secret(&body.lease_token, stored))
    {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Cleanup job lease token is invalid.",
        ));
    }
    let (status, status_db): (DeleteCleanupJobStatus, &str) = match body.status {
        DeleteCleanupResultStatus::Succeeded => (DeleteCleanupJobStatus::Succeeded, "succeeded"),
        DeleteCleanupResultStatus::Partial => (DeleteCleanupJobStatus::Partial, "partial"),
        DeleteCleanupResultStatus::Failed => (DeleteCleanupJobStatus::Failed, "failed"),
        DeleteCleanupResultStatus::Skipped => (DeleteCleanupJobStatus::Cancelled, "cancelled"),
    };
    let result_json = json!({
        "status": status_db,
        "removed_task_ids": body.removed_task_ids,
        "removed_branches": body.removed_branches,
        "preserved": body.preserved,
        "error_code": body.error_code,
        "error_message": body.error_message,
    });
    // Keep only the token hash for authenticating a lost response. A terminal
    // job never gets its lease back and cannot accept a different result.
    if current.status != DeleteCleanupJobStatus::Running {
        let stored: Option<Value> = row
            .try_get("result")
            .map_err(|_| ApiError::internal_error())?;
        if current.status != status || stored.as_ref() != Some(&result_json) {
            return Err(conflict_error(
                "Cleanup result differs from the completed job.",
            ));
        }
        tx.commit().await.map_err(|error| database_error(&error))?;
        let response = WorkerDeleteCleanupResultResponse {
            job_id: job_id.to_string(),
            status,
            replayed: true,
            job: current,
        };
        return json_ok(&response, None);
    }
    let lease_expires_at: Option<OffsetDateTime> = row
        .try_get("lease_expires_at")
        .map_err(|_| ApiError::internal_error())?;
    if lease_expires_at.is_none_or(|expires| expires <= now) {
        return Err(ApiError::new(
            ErrorCode::LeaseLost,
            "Cleanup job lease has expired.",
        ));
    }
    let update_sql = format!(
        "UPDATE delete_cleanup_jobs SET status = $2, result = $3, last_error_code = $4, \
             last_error_message = $5, finished_at = $6, updated_at = $6, \
             lease_expires_at = NULL \
         WHERE id = $1 AND status = 'running' RETURNING {CLEANUP_JOB_COLUMNS}"
    );
    let updated_row = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(job_id)
        .bind(status_db)
        .bind(Json(result_json))
        .bind(body.error_code.as_deref())
        .bind(body.error_message.as_deref())
        .bind(now)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(|| ApiError::new(ErrorCode::LeaseLost, "Cleanup job lease was lost."))?;
    let updated = map_cleanup_job_row(&updated_row)?;
    let target_id = Uuid::parse_str(&current.target_id).map_err(|_| ApiError::internal_error())?;
    record_queue_audit_in_tx(
        &mut tx,
        QueueActor::Worker(worker_id),
        match status {
            DeleteCleanupJobStatus::Succeeded => "delete.cleanup_succeeded",
            DeleteCleanupJobStatus::Partial => "delete.cleanup_partial",
            DeleteCleanupJobStatus::Failed => "delete.cleanup_failed",
            _ => "delete.cleanup_cancelled",
        },
        Some(current.project_id.as_uuid()),
        current.target_type.as_str(),
        target_id,
        json!({
            "job_id": job_id,
            "status": status_db,
            "removed_task_ids": body.removed_task_ids.len(),
            "removed_branches": body.removed_branches.len(),
            "preserved": body.preserved.len(),
            "repository_untouched": true,
        }),
    )
    .await
    .map_err(|_| ApiError::internal_error())?;
    tx.commit().await.map_err(|error| database_error(&error))?;

    let response = WorkerDeleteCleanupResultResponse {
        job_id: job_id.to_string(),
        status,
        replayed: false,
        job: updated,
    };
    json_ok(&response, None)
}
