//! A project-scoped, pull-based interface for independent verifiers. No task text is executed.
use super::access::{
    MutationCredential, authorize_project, lock_task_authorized, map_queue_error, require_actor,
};
use super::http::{
    conflict_error, database_error, forbidden_error, json_ok, parse_path_uuid, read_json_body,
    revision_conflict_error,
};
use crate::queue::{
    NewEvent, QueueActor, TaskRecord, append_event_in_tx, lock_task_in_tx, record_audit_in_tx,
    tx::reconcile_parent_in_tx,
};
use crate::{
    AppState,
    acceptance::{EXTERNAL, FAILED, MISSING},
    auth::Principal,
    authz::Capability,
    environments::service::acceptance_deployments,
    error::{ApiError, ApiResult},
};
use atrium_contracts::acceptance::{Observation, ObservationReport, RepeatAcceptance};
use atrium_contracts::auth::{GlobalRole, PrincipalKind};
use atrium_contracts::orchestrator::GoalCheck;
use atrium_core::TaskStatus;
use axum::{
    Router,
    extract::{Path, Request, State},
    response::Response,
    routing::{get, post},
};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction, types::Json};
use time::OffsetDateTime;
use uuid::Uuid;

const VERIFY: &str = "acceptance:verify";
const FRESH_MS: i64 = 900_000;

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/projects/{project_id}/acceptance", get(list))
        .route("/api/v1/tasks/{task_id}/acceptance", post(report))
        .route("/api/v1/tasks/{task_id}/acceptance/recheck", post(recheck))
}

async fn list(
    State(state): State<AppState>,
    principal: Principal,
    Path(project): Path<String>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project = parse_path_uuid(&project)?;
    authorize_project(
        &state,
        &actor,
        project,
        Capability::TaskRead,
        &["task:read", VERIFY],
    )
    .await?;
    let verifier = principal
        .scopes
        .iter()
        .any(|scope| scope.as_str() == VERIFY);
    if verifier {
        require_verifier(&principal, actor.global_role, project)?;
    }
    let now = state.auth().now();
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(tx.as_mut())
        .await
        .map_err(|e| database_error(&e))?;
    let deployments = acceptance_deployments(&mut tx, project, None)
        .await
        .map_err(crate::environments::EnvironmentError::into_api_error)?;
    let items: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('task_id',t.id,'title',CASE WHEN NOT $5 THEN t.title END,'status',t.status,'revision',t.revision,
         'version',a.version,'original',CASE WHEN NOT $5 THEN a.original END,'build_commit',a.build_commit,
         'required_commits',a.required_commits,'requested_at',a.requested_at,
         'accepted_at',a.accepted_at,'reason',t.needs_attention_reason,'duplicate_of',a.duplicate_of,
         'checks',(SELECT jsonb_agg((CASE WHEN $5 THEN r.definition - ARRAY['source','test','expected','initial'] ELSE r.definition END)
           || jsonb_build_object('outcome',r.outcome,'reported_at',r.reported_at,
           'observed_at_ms',r.observed_at_ms,'data_at_ms',r.data_at_ms,
           'environment_id',r.environment_id,'deployment_id',
              CASE WHEN r.deployment_id=ANY($6) THEN r.deployment_id END,
           'deployment_commit',CASE WHEN r.deployment_id=ANY($6) THEN r.deployment_commit END,
           'current',r.current_request,
           'last_success', (SELECT max(h.reported_at) FROM goal_acceptance_reports h
              WHERE h.version=a.version AND h.check_key=r.definition->>'key' AND h.outcome='passed'),
           'fresh',r.applicable AND r.observed_at_ms >= $3 AND (r.expires_at IS NULL OR r.expires_at>$4)
              AND (NOT (r.definition ? 'service') OR
                   COALESCE(r.data_at_ms >= $3 AND r.deployment_id=ANY($6),false)))
           ORDER BY r.pos) FROM goal_check_state r WHERE r.version=a.version))
         FROM goal_acceptance_plans a JOIN tasks t ON t.id=a.task_id AND t.project_id=a.project_id
         WHERE a.project_id=$1 AND t.deleted_at IS NULL AND ($2::uuid[] IS NULL OR t.team_id=ANY($2))
         AND (NOT $5 OR (a.accepted_at IS NULL AND t.status='blocked'))
         ORDER BY a.accepted_at NULLS FIRST, a.created_at DESC,t.id")
    .bind(project)
    .bind(actor.allowed_team_ids())
    .bind(millis(now) - FRESH_MS)
    .bind(now)
    .bind(verifier)
    .bind(deployments)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(&json!({"items":items}), None)
}

fn millis(t: OffsetDateTime) -> i64 {
    t.unix_timestamp() * 1000 + i64::from(t.millisecond())
}

async fn report(
    State(state): State<AppState>,
    principal: Principal,
    Path(task): Path<String>,
    req: Request,
) -> ApiResult<Response> {
    let credential = MutationCredential::new(&principal, req.headers())?;
    let input: ObservationReport = read_json_body(req).await?;
    apply(
        &state,
        &principal,
        &credential,
        parse_path_uuid(&task)?,
        input.expected_revision,
        Some(&input),
    )
    .await
}

async fn recheck(
    State(state): State<AppState>,
    principal: Principal,
    Path(task): Path<String>,
    req: Request,
) -> ApiResult<Response> {
    let credential = MutationCredential::new(&principal, req.headers())?;
    let input: RepeatAcceptance = read_json_body(req).await?;
    apply(
        &state,
        &principal,
        &credential,
        parse_path_uuid(&task)?,
        input.expected_revision,
        None,
    )
    .await
}

fn require_verifier(principal: &Principal, role: GlobalRole, project: Uuid) -> ApiResult<()> {
    if principal.kind != PrincipalKind::Pat
        || principal.read_only
        || role != GlobalRole::Owner
        || principal.project_ids.len() != 1
        || principal.project_ids[0].as_uuid() != project
        || principal.scopes.len() != 1
        || principal.scopes[0].as_str() != VERIFY
    {
        return Err(forbidden_error());
    }
    Ok(())
}

async fn apply(
    state: &AppState,
    principal: &Principal,
    credential: &MutationCredential<'_>,
    id: Uuid,
    expected: u64,
    input: Option<&ObservationReport>,
) -> ApiResult<Response> {
    let actor = require_actor(principal)?;
    let scope = if input.is_some() {
        VERIFY
    } else {
        "task:review"
    };
    let mut tx = state.pool().begin().await.map_err(|e| database_error(&e))?;
    let task = lock_task_authorized(&mut tx, &actor, id, Capability::TaskReview, &[scope]).await?;
    let project = task.project_id;
    if input.is_some() {
        require_verifier(principal, actor.global_role, project)?;
    }
    if task.revision != expected {
        return Err(revision_conflict_error(task.revision));
    }
    if task.status != TaskStatus::Blocked
        || !matches!(
            task.needs_attention_reason.as_deref(),
            Some(EXTERNAL | MISSING | FAILED | "goal_duplicate_pending")
        )
    {
        return Err(conflict_error("Task is not awaiting acceptance."));
    }
    let now = state.auth().now();
    let evidence =
        crate::queue::evidence::check(&mut tx, Some(state.artifact_store()), &task, None, now)
            .await
            .map_err(map_queue_error)?;
    if let Some(reason) = evidence.reason() {
        credential
            .check(state, tx.as_mut(), project, Capability::TaskReview)
            .await?;
        tx.commit().await.map_err(|e| database_error(&e))?;
        return Err(conflict_error(reason));
    }
    // A verifier can be the first observer of an exact restore while the
    // supervisor is paused. Commit the new request independently of its stale
    // report, or every retry would roll the restore back again.
    let task = if evidence.restored() {
        let current = lock_task_in_tx(&mut tx, id)
            .await
            .map_err(map_queue_error)?
            .ok_or_else(ApiError::not_found)?;
        if input.is_some() {
            evidence.verify_files().await?;
            let checked = credential
                .check(state, tx.as_mut(), project, Capability::TaskReview)
                .await?;
            evidence.ensure_current(checked).map_err(map_queue_error)?;
            tx.commit().await.map_err(|e| database_error(&e))?;
            return Err(revision_conflict_error(current.revision));
        }
        current
    } else {
        task
    };
    let (reason, deployments) = if let Some(report) = input {
        let token = principal.token_id.ok_or_else(forbidden_error)?.as_uuid();
        observe(&mut tx, &task, token, report, now).await?
    } else {
        let reason = crate::acceptance::request(&mut tx, &task, now)
            .await
            .map_err(map_queue_error)?;
        (Some(reason), vec![])
    };
    let status = if reason.is_none() { "done" } else { "blocked" };
    let revision: i64 = sqlx::query_scalar(
        "UPDATE tasks SET revision=revision+1,status=$2,needs_attention_reason=$3,updated_at=$4,updated_by=$5
         WHERE id=$1 RETURNING revision",
    )
    .bind(id)
    .bind(status)
    .bind(reason)
    .bind(now)
    .bind(actor.account_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    record_decision(&mut tx, &task, &actor, input, status, reason, now).await?;
    let accepted = if let Some(report) = input.filter(|_| reason.is_none()) {
        accept_parent(&mut tx, &task, actor.queue_actor(), now).await?;
        let version = report.version.as_uuid();
        lock_reporters(&mut tx, version).await?;
        Some(evaluate_plan(&mut tx, version, now, &deployments).await?)
    } else {
        None
    };
    evidence.verify_files().await?;
    let checked = credential
        .check(state, tx.as_mut(), project, Capability::TaskReview)
        .await?;
    evidence.ensure_current(checked).map_err(map_queue_error)?;
    ensure_fresh(input, accepted.as_ref(), checked)?;
    tx.commit().await.map_err(|e| database_error(&e))?;
    json_ok(
        &json!({"status":status,"revision":revision,"reason":reason}),
        Some(task.revision + 1),
    )
}

fn ensure_fresh(
    input: Option<&ObservationReport>,
    accepted: Option<&PlanState>,
    checked: OffsetDateTime,
) -> ApiResult<()> {
    let earliest = millis(checked) - FRESH_MS;
    if input.is_some_and(|report| report.observed_at_ms < earliest)
        || accepted.is_some_and(|plan| {
            plan.reason.is_some()
                || plan.oldest_ms.is_none_or(|t| t < earliest)
                || plan.expires_at.is_some_and(|end| end <= checked)
        })
    {
        return Err(conflict_error(
            "Acceptance evidence changed or expired. Refresh the checks.",
        ));
    }
    Ok(())
}

async fn record_decision(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    actor: &super::access::Actor<'_>,
    input: Option<&ObservationReport>,
    status: &str,
    reason: Option<&str>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let action = if reason.is_none() {
        "task.status_changed"
    } else if input.is_some() {
        "task.acceptance_observed"
    } else {
        "task.acceptance_requested"
    };
    let metadata = json!({
        "reason": reason.unwrap_or("goal_accepted"),
        "from_status": "blocked",
        "to_status": status,
        "version": input.map(|i| i.version),
        "check_key": input.map(|i| &i.check_key),
        "result": input.map(|i| i.result),
        "token_id": actor.principal.token_id,
    });
    let event = NewEvent::new(
        action,
        Some(task.project_id),
        actor.queue_actor(),
        metadata.clone(),
        now,
    )
    .with_links(Some(task.id), None, None)
    .with_resource("task", task.id.to_string(), Some(task.revision + 1));
    append_event_in_tx(tx, &event)
        .await
        .map_err(map_queue_error)?;
    record_audit_in_tx(
        tx,
        actor.queue_actor(),
        action,
        Some(task.project_id),
        "task",
        task.id,
        metadata,
    )
    .await
    .map_err(map_queue_error)
}

async fn accept_parent(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    actor: QueueActor,
    now: OffsetDateTime,
) -> ApiResult<()> {
    crate::acceptance::wake_duplicates(tx, task.id, now)
        .await
        .map_err(map_queue_error)?;
    reconcile_parent_in_tx(
        tx,
        task.parent_id,
        task.id,
        Some(TaskStatus::Done),
        actor,
        now,
    )
    .await
    .map_err(map_queue_error)
}

fn outcome(check: &GoalCheck, input: &ObservationReport, earliest: i64) -> &'static str {
    match input.result {
        Observation::Offline => "offline",
        Observation::Denied => "denied",
        Observation::Stale => "stale",
        Observation::Skipped => "skipped",
        Observation::Connected => "connected",
        Observation::Failed => "failed",
        Observation::Passed => {
            if input.assertions == 0 || input.evidence.is_none() {
                return "missing";
            }
            if let Some(service) = &check.service {
                if !input
                    .data_at_ms
                    .is_some_and(|t| (earliest..=input.observed_at_ms).contains(&t))
                {
                    return "stale";
                }
                if service.import
                    && (input.assertions < 2
                        || input.source_count.unwrap_or(0) == 0
                        || input.initial_count != Some(0)
                        || input.source_count != input.matched_count)
                {
                    return "failed";
                }
            }
            "passed"
        }
    }
}

async fn observe(
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskRecord,
    token: Uuid,
    input: &ObservationReport,
    now: OffsetDateTime,
) -> ApiResult<(Option<&'static str>, Vec<Uuid>)> {
    let version = input.version.as_uuid();
    let deployments = acceptance_deployments(tx, task.project_id, Some(version))
        .await
        .map_err(crate::environments::EnvironmentError::into_api_error)?;
    let mismatch =
        || conflict_error("Observation does not match the current request, build or check.");
    let (Json(check), requested, deployment) = sqlx::query_as::<_, (Json<GoalCheck>, OffsetDateTime, Option<Uuid>)>(
        "SELECT s.definition,a.requested_at,s.deployment_id
         FROM goal_acceptance_plans a JOIN goal_check_state s ON s.version=a.version
         WHERE a.version=$1 AND a.task_id=$2 AND a.build_commit IS NOT NULL
          AND COALESCE(s.deployment_commit,a.build_commit)=$3
          AND s.definition->>'key'=$4 AND a.requested_at IS NOT NULL
          AND CASE WHEN s.deployment_commit<>a.build_commit THEN array_append(a.required_commits,a.build_commit)
                   ELSE a.required_commits END=$5
          AND a.accepted_at IS NULL AND NOT EXISTS(
              SELECT FROM tasks t WHERE t.parent_id=a.task_id AND (t.status<>'done' OR t.deleted_at IS NOT NULL))
         AND a.children <@ ARRAY(SELECT id FROM tasks WHERE parent_id=a.task_id)
         AND a.children @> ARRAY(SELECT id FROM tasks WHERE parent_id=a.task_id)
         AND (a.duplicate_of IS NULL OR EXISTS (SELECT FROM tasks orig WHERE orig.id=a.duplicate_of AND orig.status='done'
               AND orig.project_id=a.project_id AND orig.team_id IS NOT DISTINCT FROM $6 AND orig.deleted_at IS NULL))",
    )
    .bind(version)
    .bind(task.id)
    .bind(&input.build_commit)
    .bind(&input.check_key)
    .bind(&input.included_commits)
    .bind(task.team_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?
    .ok_or_else(mismatch)?;
    let deployment = deployment.filter(|id| deployments.contains(id));
    let earliest = millis(requested).max(millis(now) - FRESH_MS);
    if !(earliest..=millis(now)).contains(&input.observed_at_ms)
        || input
            .data_at_ms
            .is_some_and(|t| t < 0 || t > input.observed_at_ms)
        || input.service != check.service
        || input
            .deployment_id
            .map(atrium_contracts::environments::EnvironmentDeploymentId::as_uuid)
            != deployment
        || !matches!(input.build_commit.len(), 40 | 64)
        || !input.build_commit.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(mismatch());
    }
    let mut result = outcome(&check, input, earliest);
    if check.service.is_some() && deployment.is_none() && result == "passed" {
        result = "unconfirmed_build";
    }
    sqlx::query(
        "INSERT INTO goal_acceptance_reports
            (version,check_key,task_revision,reported_at,token_id,outcome,observation,deployment_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(version)
    .bind(&input.check_key)
    .bind(i64::try_from(task.revision).map_err(|_| mismatch())?)
    .bind(now)
    .bind(token)
    .bind(result)
    .bind(Json(input))
    .bind(deployment)
    .execute(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    let plan = evaluate_plan(tx, version, now, &deployments).await?;
    if plan.reason.is_none() {
        sqlx::query("UPDATE goal_acceptance_plans SET accepted_at=$2 WHERE version=$1")
            .bind(version)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|e| database_error(&e))?;
    }
    Ok((plan.reason, deployments))
}

/// The task lock serializes reports. Lock the authors of all latest checks,
/// including older passes, after the audit and before the final evaluation.
/// A separate statement sees grant edits committed before those locks.
async fn lock_reporters(tx: &mut Transaction<'_, Postgres>, version: Uuid) -> ApiResult<()> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM personal_access_tokens p JOIN accounts a ON a.id=p.account_id
         WHERE p.id IN (SELECT DISTINCT ON (check_key) token_id FROM goal_acceptance_reports
                        WHERE version=$1 ORDER BY check_key,id DESC)
         ORDER BY p.id FOR UPDATE OF p NOWAIT FOR SHARE OF a NOWAIT",
    )
    .bind(version)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|e| super::http::lock_error(&e))?;
    sqlx::query(
        "SELECT ARRAY(SELECT project_id FROM personal_access_token_projects WHERE token_id=ANY($1) FOR SHARE NOWAIT),
                ARRAY(SELECT team_id FROM personal_access_token_teams WHERE token_id=ANY($1) FOR SHARE NOWAIT)"
    ).bind(ids).execute(tx.as_mut()).await.map_err(|e|super::http::lock_error(&e))?;
    Ok(())
}

struct PlanState {
    reason: Option<&'static str>,
    oldest_ms: Option<i64>,
    expires_at: Option<OffsetDateTime>,
}

/// Re-evaluate the latest observation of every check after inserting this report.
/// A previous pass can expire or lose its authorization or deployment between reports.
async fn evaluate_plan(
    tx: &mut Transaction<'_, Postgres>,
    version: Uuid,
    now: OffsetDateTime,
    deployments: &[Uuid],
) -> ApiResult<PlanState> {
    let (passed, external, failed,oldest_ms,expires_at): (bool, bool, bool,Option<i64>,Option<OffsetDateTime>) = sqlx::query_as(
        "WITH cutoff AS (
           SELECT GREATEST($2,floor(extract(epoch FROM requested_at)*1000)::bigint) AS earliest
           FROM goal_acceptance_plans WHERE version=$1
         ), checks AS (
           SELECT definition ? 'service' AS external, outcome, observed_at_ms,data_at_ms,expires_at,
             applicable AND observed_at_ms >= earliest
             AND (expires_at IS NULL OR expires_at>$3)
             AND (NOT (definition ? 'service') OR COALESCE(deployment_id=ANY($4),false)) AS valid,
             COALESCE(data_at_ms >= earliest,false) AS fresh
           FROM goal_check_state CROSS JOIN cutoff WHERE version=$1)
         SELECT bool_and(COALESCE(valid AND outcome='passed' AND (NOT external OR fresh),false)),
           bool_or(COALESCE(outcome IN ('offline','denied','stale','unconfirmed_build'),external)
                   OR (external AND (NOT valid OR (outcome='passed' AND NOT fresh)))),
            bool_or(COALESCE(valid AND outcome='failed',false)),
            min(CASE WHEN external THEN LEAST(observed_at_ms,data_at_ms) ELSE observed_at_ms END),min(expires_at)
         FROM checks",
    )
    .bind(version)
    .bind(millis(now)-FRESH_MS)
    .bind(now)
    .bind(deployments)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|e| database_error(&e))?;
    let reason = if passed {
        None
    } else if failed {
        Some(FAILED)
    } else if external {
        Some(EXTERNAL)
    } else {
        Some(MISSING)
    };
    Ok(PlanState {
        reason,
        oldest_ms,
        expires_at,
    })
}
