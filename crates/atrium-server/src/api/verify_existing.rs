//! Owner/manager admission of a local task head. No user-supplied Git refs,
//! commands, paths or prompts cross this boundary.
use atrium_contracts::auth::GlobalRole;
use atrium_contracts::projects::ProjectRole;
use atrium_contracts::tasks::{VerifyExistingRequest, VerifyExistingResponse};
use atrium_core::TaskStatus;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use serde_json::json;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::access::{
    Actor, MutationCredential, apply_policy, check_pat_project, lock_project_access,
    map_queue_error, record_audit_in_tx, require_actor,
};
use super::http::{
    check_expected_revision, conflict_error, database_error, forbidden_error, json_ok, lock_error,
    parse_if_match, parse_path_uuid, read_json_body, validate_body,
};
use crate::AppState;
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::design::artifacts::Inspection;
use crate::error::{ApiError, ApiResult};
use crate::queue::tx::enqueue_admitted_run_task_in_tx;
use crate::queue::{
    EnqueueRunTaskRequest, TaskRecord, TaskTransitionInput, load_task_in_tx, transition_task_in_tx,
};

/// Authorize before touching the queue. A concurrent claim or supervisor tick
/// may already hold a command or task and need our project lock. Never wait
/// in reverse order, and re-check the team after taking the task lock.
pub(super) async fn lock_target(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    task_id: Uuid,
    expected_project: Option<Uuid>,
) -> ApiResult<TaskRecord> {
    let (project_id, team_id): (Uuid, Option<Uuid>) =
        sqlx::query_as("SELECT project_id, team_id FROM tasks WHERE id=$1 AND deleted_at IS NULL")
            .bind(task_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|e| database_error(&e))?
            .ok_or_else(ApiError::not_found)?;
    if expected_project.is_some_and(|id| id != project_id) || !actor.allows_team(team_id) {
        return Err(ApiError::not_found());
    }
    check_pat_project(actor.principal, project_id, &["project:write"], true)?;
    let (status, role) = lock_project_access(tx.as_mut(), project_id, actor.account_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    apply_policy(actor, role, status, Capability::ProjectUpdate)?;
    for (capability, scope) in [
        (Capability::TaskWrite, "task:write"),
        (Capability::TaskQueue, "task:queue"),
        (Capability::TaskReview, "task:review"),
    ] {
        check_pat_project(actor.principal, project_id, &[scope], true)?;
        apply_policy(actor, role, status, capability)?;
    }
    if actor.global_role != GlobalRole::Owner && role != Some(ProjectRole::Manager) {
        return Err(forbidden_error());
    }
    sqlx::query(
        "SELECT id FROM worker_commands WHERE task_id=$1 AND status IN ('queued','claimed','running')
         ORDER BY id FOR UPDATE NOWAIT",
    )
    .bind(task_id)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| lock_error(&error))?;
    sqlx::query("SELECT id FROM tasks WHERE id=$1 FOR UPDATE NOWAIT")
        .bind(task_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| lock_error(&error))?;
    load_task_in_tx(tx, task_id)
        .await
        .map_err(map_queue_error)?
        .filter(|task| task.project_id == project_id && actor.allows_team(task.team_id))
        .ok_or_else(ApiError::not_found)
}

pub(super) async fn verify_existing(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(task_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let task_id = parse_path_uuid(&task_id)?;
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: VerifyExistingRequest = read_json_body(request).await?;
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let task = lock_target(&mut tx, &actor, task_id, None).await?;
    let now = state.auth().now();
    let project = task.project_id;
    let mut inspection = Inspection::locked(Some(state.artifact_store()));
    let admission = admit(
        &mut tx,
        &actor,
        &context,
        task,
        &body,
        if_match,
        &mut inspection,
        now,
    )
    .await?;
    let checked = credential
        .check(&state, tx.as_mut(), project, Capability::ProjectUpdate)
        .await?;
    inspection.ensure_current(checked)?;
    admission.check_window(&mut tx, checked).await?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(&admission.response, Some(admission.revision))
}

// Even replay must respect current project configuration, prerequisites,
// loop selection and schedule before returning the original command.
async fn eligible_settings(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    now: time::OffsetDateTime,
) -> ApiResult<String> {
    let task_id = task.id;
    let settings = crate::queue::tx::eligible_existing_settings(tx, task, now)
        .await
        .map_err(map_queue_error)?
        .ok_or_else(|| conflict_error(
            "Verification requires an eligible implementation, a configured check and no pending escalation.",
        ))?;
    if !crate::queue::dependencies::task_dependencies_satisfied(tx.as_mut(), task_id)
        .await
        .map_err(map_queue_error)?
    {
        return Err(conflict_error(
            "Verification requires completed dependencies.",
        ));
    }
    crate::queue::tx::ensure_project_loop_in_tx(tx, task.project_id, now)
        .await
        .map_err(map_queue_error)?;
    if !crate::queue::tx::loop_permits_claim_in_tx(tx, task.project_id, Some(task_id), now)
        .await
        .map_err(map_queue_error)?
    {
        return Err(conflict_error(
            "Loop or schedule does not allow this verification.",
        ));
    }
    Ok(settings)
}

async fn queued_replay(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    body: &VerifyExistingRequest,
    settings: &str,
    if_match: Option<u64>,
) -> ApiResult<Option<Uuid>> {
    let id = sqlx::query_scalar(
        "SELECT id FROM worker_commands WHERE task_id=$1 AND kind='run_task' AND status='queued'
         AND payload->>'verify_existing_sha'=$2 AND payload->>'evidence_ref'=$3
         AND payload->>'requested_revision'=$4 AND payload->>'ready_revision'=$5
         AND payload->>'verification_settings'=$6",
    )
    .bind(task.id)
    .bind(&body.commit_sha)
    .bind(&body.evidence_ref)
    .bind(body.expected_revision.to_string())
    .bind(task.revision.to_string())
    .bind(settings)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    if id.is_some() {
        check_expected_revision(None, if_match, body.expected_revision)?;
    }
    Ok(id)
}

/// Both callers must recheck the original hold after their final authorization.
#[must_use]
pub(super) struct Admission {
    response: VerifyExistingResponse,
    revision: u64,
    project: Uuid,
    task: Uuid,
    started: time::OffsetDateTime,
    expires_at: Option<time::OffsetDateTime>,
}

impl Admission {
    fn new(
        task: &TaskRecord,
        command: Uuid,
        replayed: bool,
        started: time::OffsetDateTime,
        hold: Option<crate::budgets::ai::ClaimHold>,
    ) -> ApiResult<Self> {
        let hold = hold
            .filter(|_| task.status == TaskStatus::Ready)
            .ok_or_else(missing_reservation)?;
        Ok(Self {
            response: VerifyExistingResponse {
                command_id: command.into(),
                replayed,
            },
            revision: task.revision,
            project: task.project_id,
            task: task.id,
            started,
            expires_at: hold.expires_at,
        })
    }

    pub(super) async fn check_window(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        now: time::OffsetDateTime,
    ) -> ApiResult<()> {
        if now.date() != self.started.date() || self.expires_at.is_some_and(|end| end <= now) {
            return Err(missing_reservation());
        }
        if !crate::queue::tx::loop_permits_claim_in_tx(tx, self.project, Some(self.task), now)
            .await
            .map_err(map_queue_error)?
        {
            return Err(conflict_error(
                "Loop or schedule does not allow this verification.",
            ));
        }
        Ok(())
    }
}

fn missing_reservation() -> ApiError {
    conflict_error("The queued verification requires a current budget reservation.")
}

/// Both HTTP paths use this transaction, including approval checks, the model
/// budget, the active loop selection and the single durable audit event.
#[allow(clippy::too_many_arguments)]
pub(super) async fn admit(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    context: &RequestContext,
    task: TaskRecord,
    body: &VerifyExistingRequest,
    if_match: Option<u64>,
    inspection: &mut Inspection<'_>,
    now: time::OffsetDateTime,
) -> ApiResult<Admission> {
    validate_body(body)?;
    let task_id = task.id;
    let settings = eligible_settings(tx, &task, now).await?;
    let evidence =
        crate::design::handoff::check(tx, Some(inspection.require_store()?), &task, None, now)
            .await
            .map_err(map_queue_error)?;
    if let Some(reason) = evidence.reason() {
        return Err(conflict_error(reason));
    }
    inspection.include_deadline(evidence.expires_at());
    if let Some(id) = queued_replay(tx, &task, body, &settings, if_match).await? {
        let hold = crate::queue::tx::recheck_run_admission_in_tx(tx, &task, now)
            .await
            .map_err(map_queue_error)?;
        return Admission::new(&task, id, true, now, hold);
    }
    check_expected_revision(Some(body.expected_revision), if_match, task.revision)?;
    let ready = if task.status == TaskStatus::Backlog {
        transition_task_in_tx(
            tx,
            &TaskTransitionInput {
                task_id,
                expected_status: Some(task.status),
                expected_revision: Some(task.revision),
                to: TaskStatus::Ready,
                reason: Some("verify_existing".to_owned()),
                attempt_budget: None,
                actor: actor.queue_actor(),
                now,
            },
        )
        .await
        .map_err(map_queue_error)?
    } else {
        task
    };
    let pin = json!({"verify_existing_sha":body.commit_sha,"evidence_ref":body.evidence_ref,
        "verification_settings":settings,
        "requested_revision":body.expected_revision,"ready_revision":ready.revision});
    let outcome = enqueue_admitted_run_task_in_tx(
        tx,
        &EnqueueRunTaskRequest {
            task_id,
            idempotency_key: None,
            payload: pin.clone(),
            priority: None,
            actor: actor.queue_actor(),
            now,
        },
    )
    .await
    .map_err(map_queue_error)?;
    let id = outcome.command.id;
    if outcome.replayed {
        let changed = sqlx::query(
            "UPDATE worker_commands SET payload=$2, updated_at=$3 WHERE id=$1 AND status='queued'
            AND (payload='{}'::jsonb OR (payload->>'inherited'='true' AND payload ? 'verify_existing_sha'))
            AND attempt=0 AND run_id IS NULL AND worker_id IS NULL
            AND lease_id IS NULL AND claimed_at IS NULL AND started_at IS NULL",
        )
        .bind(id)
        .bind(&pin)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|e| database_error(&e))?;
        if changed.rows_affected() != 1 {
            return Err(conflict_error(
                "Only an unclaimed ordinary or recovered command can be replaced.",
            ));
        }
    } else if outcome.command.payload != pin {
        return Err(conflict_error(
            "Commit reference cannot be safely persisted.",
        ));
    }
    let audit = AuditRecord::custom(actor.audit_actor(), "task.verify_existing")
        .with_project_id(ready.project_id)
        .with_target_ref("task", task_id)
        .with_metadata(json!({"command_id":id,"replaced":outcome.replayed,"request":pin}));
    record_audit_in_tx(tx, context, audit).await?;
    let hold = crate::budgets::ai::run_claim_hold_in_tx(tx, ready.project_id, task_id, now)
        .await
        .map_err(crate::queue::QueueError::from)
        .map_err(map_queue_error)?;
    Admission::new(&ready, id, false, now, hold)
}
