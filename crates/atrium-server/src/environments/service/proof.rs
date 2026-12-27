//! Check delivery against the original request, approval and provider records.
//! Mutations take row locks; projections use the same checks on one read-only
//! snapshot. Never treat a busy input or an unavailable database as a verdict.

use super::{
    CoreDeploymentStatus as Status, CoreKind as Kind, CoreSourceType as Source, CoreStatus,
    DEPLOYMENT_COLUMNS, DeploymentRecord, ENV_COLUMNS, EnvironmentError as Error,
    EnvironmentRecord, VerifiedCandidateIdentity, candidate_identity_from_snapshot,
    deployment_dispatch_bound_in_tx, frozen_production_target_matches, json_digest,
    load_candidate_in_tx, recorded_dispatch_in_tx, recorded_identity_error, selection,
};
use crate::authz::{AccessPolicy, Capability};
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(super) enum Mode<'a> {
    Decision,
    Projection(&'a selection::Projection),
}

impl Mode<'_> {
    fn lock(self) -> &'static str {
        match self {
            Self::Decision => " FOR SHARE NOWAIT",
            Self::Projection(_) => "",
        }
    }
}

fn invalid() -> Error {
    Error::EvidenceMismatch
}

/// Only these two counters change on a production request. The original
/// approver stays in the snapshot; the latest one is on the deployment row.
pub(super) fn request_digest(d: &DeploymentRecord) -> Result<String, Error> {
    let mut snapshot = d.snapshot.clone();
    if snapshot.get("approval").is_some()
        && let Some(map) = snapshot.as_object_mut()
    {
        map.remove("approval_count");
        map.remove("approval_pending");
    }
    json_digest(json!({
        "id":d.id,"project":d.project_id,"environment":d.environment_id,
        "candidate":d.candidate_id,"task":d.task_id,"source":d.source_type.as_str(),
        "reference":d.source_ref,"commit":d.commit_sha,"tag":d.version_tag,
        "requester":d.requested_by,"reason":d.reason,"key":d.idempotency_key,
        "rollback":d.rollback_of_deployment_id,"snapshot":snapshot,
    }))
}

pub(super) async fn request(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
) -> Result<(), Error> {
    let receipts: Vec<(Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT actor_account_id, metadata FROM audit_events
         WHERE project_id=$1 AND target_id=$2 AND target_type='environment_deployment'
         AND action='environment.deployment_requested' AND outcome='success' LIMIT 2",
    )
    .bind(d.project_id)
    .bind(d.id)
    .fetch_all(tx.as_mut())
    .await?;
    let [(actor, metadata)] = receipts.as_slice() else {
        return Err(invalid());
    };
    if *actor != d.requested_by
        || metadata["environment_id"] != d.environment_id.to_string()
        || metadata["source_type"] != d.source_type.as_str()
        || metadata["commit_sha"] != d.commit_sha
    {
        return Err(invalid());
    }
    if let Some(recorded) = metadata.get("request_sha256") {
        if *recorded != request_digest(d)? {
            return Err(invalid());
        }
    } else if d.snapshot["manifest"]["verification"]
        .get("environment_revision")
        .is_some()
        || metadata["version_tag"] != json!(d.version_tag)
        || metadata["idempotency_key"] != d.idempotency_key
    {
        // Historical requests have no whole-request digest. Retain all of
        // their original identity checks, including the independent manifest.
        return Err(invalid());
    }
    Ok(())
}

/// The mutable status alone cannot authorize a fresh external side effect.
/// Check the latest durable transition, and use its error classification
/// when deciding whether a new attempt is safe.
async fn attempt(tx: &mut Transaction<'_, Postgres>, d: &DeploymentRecord) -> Result<bool, Error> {
    let transition: Option<(String, Option<String>, Option<String>, i64)> = sqlx::query_as(
        "SELECT to_status,from_status,payload->>'error_code',
                count(*) FILTER (WHERE to_status='succeeded') OVER ()
         FROM environment_deployment_events
         WHERE project_id=$1 AND environment_id=$2 AND deployment_id=$3
           AND event_type IN ('deployment_requested','status_changed')
         ORDER BY id DESC LIMIT 1",
    )
    .bind(d.project_id)
    .bind(d.environment_id)
    .bind(d.id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some((status, from, error, successes)) = transition else {
        return Err(invalid());
    };
    let confirmed = matches!(d.status, Status::Succeeded | Status::RolledBack);
    if status != d.status.as_str()
        || successes != i64::from(confirmed)
        || (confirmed
            && (d.confirmed_commit_sha.as_deref() != Some(&d.commit_sha)
                || (d.version_tag.is_some() && d.confirmed_version_tag != d.version_tag)
                || d.finished_at.is_none()
                || d.provider_status.as_deref() != Some("confirmed_success")))
    {
        return Err(invalid());
    }
    if confirmed || matches!(d.status, Status::Building | Status::Deploying) {
        let recorded = recorded_dispatch_in_tx(tx, d.id).await?;
        if recorded_identity_error(d, recorded.as_ref()).is_some() {
            return Err(invalid());
        }
    }
    Ok(match d.status {
        Status::RolledBack | Status::Cancelled => true,
        // A missing binding was rejected before the claim. Any other failure
        // before a handle was persisted can leave the external outcome unknown.
        Status::Failed if from.as_deref() == Some("queued") => {
            error.as_deref() == Some("provider_secret_binding_denied")
        }
        Status::Failed => error.as_deref() != Some("deployment_evidence_mismatch"),
        _ => false,
    })
}

/// Reusing the predecessor id makes a lost outer commit replay the very same
/// autonomous claim. A new random suffix on each HTTP request would bypass it.
pub(super) async fn retry_key(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
    base: &str,
    explicit: bool,
) -> Result<Option<String>, Error> {
    Ok((attempt(tx, d).await? && !explicit).then(|| format!("{base}:fresh:{}", d.id)))
}

pub(super) async fn replay(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
) -> Result<(), Error> {
    attempt(tx, d).await?;
    Ok(())
}

/// A historical success may since have been rolled back, but it can no
/// longer be the latest beta.
pub(super) async fn success(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
) -> Result<(), Error> {
    if !matches!(d.status, Status::Succeeded | Status::RolledBack) {
        return Err(invalid());
    }
    replay(tx, d).await
}

async fn deployment(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    id: Uuid,
    mode: Mode<'_>,
) -> Result<DeploymentRecord, Error> {
    let sql = format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM environment_deployments WHERE project_id=$1 AND id=$2{}",
        mode.lock()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(Error::NotFound)?;
    DeploymentRecord::from_row(&row)
}

async fn environment(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    id: Uuid,
    mode: Mode<'_>,
) -> Result<EnvironmentRecord, Error> {
    let sql = format!(
        "SELECT {ENV_COLUMNS} FROM environments WHERE project_id=$1 AND id=$2{}",
        mode.lock()
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await?
        .ok_or(Error::NotFound)?;
    EnvironmentRecord::from_row(&row)
}

/// Choose the newest current beta by append-only confirmation order *before*
/// validating the mutable row. Filtering on its snapshot or status here would
/// silently offer a different, older release when evidence is damaged.
pub(super) async fn latest(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    mode: Mode<'_>,
) -> Result<Option<Uuid>, Error> {
    if matches!(mode, Mode::Decision) {
        // A confirmation on any existing beta changes the choice, even
        // when the approval dialog refers to a different beta environment.
        sqlx::query(
            "SELECT id FROM environments WHERE project_id=$1 AND kind='beta'
                     ORDER BY id FOR SHARE NOWAIT",
        )
        .bind(project)
        .execute(tx.as_mut())
        .await?;
    }
    Ok(sqlx::query_scalar(
        "SELECT ev.deployment_id FROM environment_deployment_events ev
         JOIN environments e ON e.id=ev.environment_id AND e.project_id=ev.project_id
         WHERE e.project_id=$1 AND e.kind='beta' AND ev.event_type='status_changed'
           AND ev.to_status='succeeded'
         ORDER BY ev.id DESC LIMIT 1",
    )
    .bind(project)
    .fetch_optional(tx.as_mut())
    .await?)
}

pub(super) struct Beta {
    pub deployment: DeploymentRecord,
    pub identity: VerifiedCandidateIdentity,
    pub eligible: bool,
}

pub(super) async fn beta(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    id: Uuid,
    mode: Mode<'_>,
) -> Result<Beta, Error> {
    let d = deployment(tx, project, id, mode).await?;
    let env = environment(tx, project, d.environment_id, mode).await?;
    success(tx, &d).await?;
    let identity = beta_identity(tx, &env, &d, mode).await?;
    let eligible = env.status == CoreStatus::Active
        && env.current_deployment_id == Some(d.id)
        && deployment_dispatch_bound_in_tx(tx, &env, &d).await?;
    Ok(Beta {
        deployment: d,
        identity,
        eligible,
    })
}

async fn beta_identity(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
    beta: &DeploymentRecord,
    mode: Mode<'_>,
) -> Result<VerifiedCandidateIdentity, Error> {
    let id = beta.candidate_id.ok_or_else(invalid)?;
    if env.kind != Kind::Beta
        || env.id != beta.environment_id
        || env.project_id != beta.project_id
        || beta.snapshot["environment_kind"] != "beta"
        || beta.source_type != Source::Candidate
        || beta.source_ref != Some(format!("candidate:{id}"))
        || beta.snapshot.get("approval").is_some()
    {
        return Err(invalid());
    }
    let candidate = match mode {
        Mode::Decision => {
            let stored = load_candidate_in_tx(tx, env.project_id, id).await?;
            selection::verify_dispatch(tx, env, &stored).await?;
            stored
        }
        Mode::Projection(projection) => selection::read_candidate(tx, projection, env, id).await?,
    };
    let original = origin(tx, beta, mode).await?;
    super::verify_beta_replay(
        &original,
        id,
        beta.version_tag.as_deref(),
        &candidate.manifest,
    )?;
    candidate_identity_from_snapshot(beta)
}

pub(super) const ROLLBACK_FIELDS: [&str; 11] = [
    "manifest",
    "candidate_digest",
    "candidate_identity",
    "artifact_digest",
    "composition_tree_sha",
    "beta_deployment_id",
    "beta_environment_id",
    "beta_commit_sha",
    "beta_version_tag",
    "beta_confirmed_commit_sha",
    "beta_status",
];

pub(super) fn check_rollback(
    restored: &DeploymentRecord,
    target: &DeploymentRecord,
) -> Result<(), Error> {
    let s = &restored.snapshot;
    if restored.rollback_of_deployment_id != Some(target.id)
        || s["rollback_of_deployment_id"] != target.id.to_string()
        || restored.id == target.id
        || restored.project_id != target.project_id
        || restored.environment_id != target.environment_id
        || restored.candidate_id != target.candidate_id
        || restored.task_id != target.task_id
        || restored.source_type != target.source_type
        || restored.source_ref != target.source_ref
        || restored.commit_sha != target.commit_sha
        || restored.version_tag != target.version_tag
        || s["environment_kind"] != target.snapshot["environment_kind"]
        || s["environment_id"] != restored.environment_id.to_string()
        || s["commit_sha"] != target.commit_sha
        || s["source_type"] != target.source_type.as_str()
        || s["source_ref"] != json!(target.source_ref)
        || s["version_tag"] != json!(target.version_tag)
        || s.get("approval").is_some()
        || restored.approved_by.is_some()
        || ROLLBACK_FIELDS
            .iter()
            .any(|key| s.get(*key) != target.snapshot.get(*key))
    {
        return Err(invalid());
    }
    Ok(())
}

/// Follow a rollback of a rollback to the original approved deployment.
/// A cycle or a broken/mismatched link is never an independent approval.
async fn origin(
    tx: &mut Transaction<'_, Postgres>,
    record: &DeploymentRecord,
    mode: Mode<'_>,
) -> Result<DeploymentRecord, Error> {
    let mut visited = BTreeSet::new();
    let mut current = record.clone();
    loop {
        if !visited.insert(current.id) {
            return Err(invalid());
        }
        request(tx, &current).await?;
        let Some(id) = current.rollback_of_deployment_id else {
            if current.snapshot.get("rollback_of_deployment_id").is_some() {
                return Err(invalid());
            }
            return Ok(current);
        };
        let target = deployment(tx, record.project_id, id, mode).await?;
        check_rollback(&current, &target)?;
        success(tx, &target).await?;
        current = target;
    }
}

/// The snapshot stores the first human's decision, while `approved_by`
/// tracks the most recent vote. Neither is sufficient to count a vote.
#[derive(sqlx::FromRow)]
struct Approval {
    project_id: Uuid,
    environment_id: Uuid,
    approver_id: Uuid,
    reason: String,
    event: Option<Value>,
    audit: Option<Value>,
}

async fn approvals(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
    beta: Uuid,
    dispatching: bool,
) -> Result<Vec<Approval>, Error> {
    // The deployment FK is independent of the project and environment FKs.
    // Read every vote, then reject stray rows instead of counting or hiding them.
    let rows: Vec<Approval> = sqlx::query_as(
        "SELECT p.project_id,p.environment_id,p.approver_id,p.reason,e.payload AS event,a.metadata AS audit
         FROM environment_production_approvals p
         LEFT JOIN environment_deployment_events e ON e.deployment_id=p.deployment_id
           AND e.environment_id=p.environment_id AND e.project_id=p.project_id
           AND e.event_type='approval_recorded' AND e.actor_id=p.approver_id::text
         LEFT JOIN audit_events a ON a.target_id=p.deployment_id AND a.project_id=p.project_id
           AND a.action='environment.production_approval_recorded' AND a.actor_type='user'
           AND a.target_type='environment_deployment' AND a.actor_account_id=p.approver_id
           AND a.outcome='success'
         WHERE p.deployment_id=$1 ORDER BY e.id",
    )
    .bind(d.id)
    .fetch_all(tx.as_mut())
    .await?;
    let s = &d.snapshot;
    let required = s["required_approvals"].as_u64().ok_or_else(invalid)?;
    let count = u64::try_from(rows.len()).map_err(|_| invalid())?;
    let first = rows.first().ok_or_else(invalid)?;
    let awaiting = count < required;
    if count > required
        || s["approval_count"] != count
        || s["approval_pending"] != awaiting
        || (awaiting && !matches!(d.status, Status::Queued | Status::Cancelled))
        || (!awaiting && d.status == Status::Queued) != dispatching
        || d.requested_by != Some(first.approver_id)
        || d.reason.as_ref() != Some(&first.reason)
        || d.approved_by != rows.last().map(|vote| vote.approver_id)
        || s["approval"]["approved_by"] != first.approver_id.to_string()
        || s["approval"]["reason"] != first.reason
        || s["approval"]["confirmed"] != true
    {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    for (index, vote) in rows.iter().enumerate() {
        let audit = vote.audit.as_ref().ok_or_else(invalid)?;
        let event = vote.event.as_ref().ok_or_else(invalid)?;
        if vote.project_id != d.project_id
            || vote.environment_id != d.environment_id
            || !seen.insert(vote.approver_id)
            || event["reason"] != vote.reason
            || audit["environment_id"] != d.environment_id.to_string()
            || audit["beta_deployment_id"] != beta.to_string()
            || [event, audit].iter().any(|e| {
                e["approver_id"] != vote.approver_id.to_string()
                    || e["approvals_collected"] != index + 1
                    || e["approvals_required"] != required
            })
        {
            return Err(invalid());
        }
    }
    let authorization: Vec<(Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT actor_account_id, metadata FROM audit_events
         WHERE target_id=$1 AND project_id=$2 AND target_type='environment_deployment'
           AND action='environment.production_approved' AND actor_type='user' AND outcome='success'
         LIMIT 2",
    )
    .bind(d.id)
    .bind(d.project_id)
    .fetch_all(tx.as_mut())
    .await?;
    match authorization.as_slice() {
        [] if awaiting => {}
        [(Some(operator), audit)]
            if !awaiting
                && Some(*operator) == d.approved_by
                && audit["approved_by"] == operator.to_string()
                && audit["beta_deployment_id"] == beta.to_string()
                && audit["environment_id"] == d.environment_id.to_string()
                && audit["commit_sha"] == d.commit_sha
                && audit["version_tag"] == json!(d.version_tag)
                && audit["approvals_collected"] == count
                && audit["approvals_required"] == required => {}
        _ => return Err(invalid()),
    }
    Ok(rows)
}

async fn current_approvers(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    votes: &[Approval],
) -> Result<(), Error> {
    let accounts: Vec<_> = votes.iter().map(|v| v.approver_id).collect();
    let active: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id,global_role FROM accounts WHERE id=ANY($1) AND status='active'
         ORDER BY id FOR SHARE NOWAIT",
    )
    .bind(&accounts)
    .fetch_all(tx.as_mut())
    .await?;
    let memberships: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT account_id,role FROM project_memberships WHERE project_id=$1 AND account_id=ANY($2)
         ORDER BY account_id FOR SHARE NOWAIT",
    )
    .bind(project)
    .bind(&accounts)
    .fetch_all(tx.as_mut())
    .await?;
    let members: BTreeMap<_, _> = memberships.into_iter().collect();
    if active.len() != votes.len()
        || active.iter().any(|(id, role)| {
            let project_role = members
                .get(id)
                .and_then(|r| crate::projects::parse_project_role(r));
            !crate::projects::parse_global_role(role).is_some_and(|global| {
                AccessPolicy::can(global, project_role, Capability::EnvironmentApprove)
            })
        })
    {
        return Err(Error::Conflict("A previous approver no longer has access. Cancel this request and collect new approvals.".into()));
    }
    Ok(())
}

pub(super) async fn production(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
    source: &DeploymentRecord,
    continuing: bool,
) -> Result<BTreeSet<Uuid>, Error> {
    let s = &d.snapshot;
    if !frozen_production_target_matches(d, source)
        || d.project_id != source.project_id
        || d.source_ref != Some(format!("beta:{}", source.id))
        || s["environment_kind"] != "production"
        || s["environment_id"] != d.environment_id.to_string()
        || s["source_type"] != "tag"
        || d.candidate_id != source.candidate_id
        || s["candidate_id"] != json!(source.candidate_id)
        || d.rollback_of_deployment_id.is_some()
        || s.get("rollback_of_deployment_id").is_some()
        || s["beta_status"] != "succeeded"
        || s["manifest"] != source.snapshot["manifest"]
        || s["candidate_digest"] != source.snapshot["candidate_digest"]
        || s["artifact_digest"] != source.snapshot["artifact_digest"]
        || s["composition_tree_sha"] != source.snapshot["composition_tree_sha"]
        || candidate_identity_from_snapshot(d)? != candidate_identity_from_snapshot(source)?
    {
        return Err(invalid());
    }
    request(tx, d).await?;
    let votes = approvals(tx, d, source.id, false).await?;
    if continuing {
        current_approvers(tx, d.project_id, &votes).await?;
    }
    Ok(votes.into_iter().map(|vote| vote.approver_id).collect())
}

/// This is the one point at which a queued production approval legitimately
/// has every vote. Read back the votes and final audit before the durable claim.
pub(super) async fn ready_to_dispatch(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
    beta: Uuid,
) -> Result<(), Error> {
    request(tx, d).await?;
    let votes = approvals(tx, d, beta, true).await?;
    current_approvers(tx, d.project_id, &votes).await
}

/// A pending approval may be withdrawn locally even if the source is no
/// longer available. A dispatched run requires a real provider cancellation.
pub(super) async fn undispatched(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
) -> Result<(), Error> {
    let submitted: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM environment_deployment_events
             WHERE deployment_id=$1 AND event_type IN ('provider_dispatched','status_changed'))
          OR EXISTS(SELECT FROM environment_dispatch_claims
             WHERE deployment_id=$1 OR (environment_id=$2 AND idempotency_key=$3))",
    )
    .bind(d.id)
    .bind(d.environment_id)
    .bind(&d.idempotency_key)
    .fetch_one(tx.as_mut())
    .await?;
    if submitted || d.status != Status::Queued || d.provider_handle != json!({}) {
        return Err(invalid());
    }
    Ok(())
}

/// Check the exact source for confirmation and rollback. A completed
/// production release retains its approval history even after a role change.
pub(super) async fn evidence(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
    d: &DeploymentRecord,
    mode: Mode<'_>,
) -> Result<(), Error> {
    if env.id != d.environment_id || env.project_id != d.project_id {
        return Err(invalid());
    }
    if d.snapshot["environment_kind"] == "production" || env.kind == Kind::Production {
        let original = origin(tx, d, mode).await?;
        let id = original.snapshot["beta_deployment_id"]
            .as_str()
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or_else(invalid)?;
        let source = beta(tx, env.project_id, id, mode).await?;
        production(tx, &original, &source.deployment, false).await?;
    } else if d.source_type == Source::Candidate
        || d.candidate_id.is_some()
        || d.snapshot["environment_kind"] == "beta"
    {
        beta_identity(tx, env, d, mode).await?;
    } else if d.rollback_of_deployment_id.is_some() {
        let original = origin(tx, d, mode).await?;
        super::alpha::check_original(tx, env, &original, mode).await?;
    } else {
        request(tx, d).await?;
        super::alpha::check_original(tx, env, d, mode).await?;
    }
    Ok(())
}

pub(super) async fn confirmed(
    tx: &mut Transaction<'_, Postgres>,
    mode: Mode<'_>,
    env: &EnvironmentRecord,
    d: &DeploymentRecord,
) -> Result<bool, Error> {
    if env.id != d.environment_id
        || env.project_id != d.project_id
        || !deployment_dispatch_bound_in_tx(tx, env, d).await?
    {
        return Ok(false);
    }
    if crate::environments::provider::push::enabled(&env.provider_config) {
        // confirmed_push_deployments checks the signed push observation.
        return Ok(true);
    }
    Ok(checked(success(tx, d).await)?.is_some()
        && checked(evidence(tx, env, d, mode).await)?.is_some())
}

/// A pointer can reference a valid historical success. Only the latest
/// confirmation for the same project and environment can still be live.
pub(super) async fn latest_confirmation(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    environment: Uuid,
) -> Result<Option<Uuid>, Error> {
    Ok(sqlx::query_scalar(
        "SELECT deployment_id FROM environment_deployment_events
         WHERE project_id=$1 AND environment_id=$2 AND to_status='succeeded'
           AND event_type IN ('status_changed','push_confirmed')
         ORDER BY id DESC LIMIT 1",
    )
    .bind(project)
    .bind(environment)
    .fetch_optional(tx.as_mut())
    .await?)
}

pub(super) async fn is_current(
    tx: &mut Transaction<'_, Postgres>,
    mode: Mode<'_>,
    env: &EnvironmentRecord,
    d: &DeploymentRecord,
) -> Result<bool, Error> {
    Ok(env.current_deployment_id == Some(d.id)
        && latest_confirmation(tx, env.project_id, env.id).await? == Some(d.id)
        && confirmed(tx, mode, env, d).await?)
}

/// A task badge describes the actual deployed Git tree. Its membership is
/// already established from merge history, independently of the mutable
/// task label. Restore that label from the original audit for this view only;
/// the complete request must then match the original digest. Never use this
/// reconstruction for acceptance, dispatch, replay or rollback.
pub(super) async fn attributed(
    tx: &mut Transaction<'_, Postgres>,
    projection: &selection::Projection,
    env: &EnvironmentRecord,
    d: &DeploymentRecord,
) -> Result<bool, Error> {
    let mode = Mode::Projection(projection);
    if d.source_type == Source::Task
        && d.rollback_of_deployment_id.is_none()
        && d.candidate_id.is_none()
        && d.snapshot["task_merge_commit"] == d.commit_sha
    {
        let task: Option<String> = sqlx::query_scalar(
            "SELECT metadata->>'task_id' FROM audit_events
             WHERE project_id=$1 AND target_id=$2 AND target_type='environment_deployment'
               AND action='environment.deployment_requested' AND outcome='success'
               AND metadata->>'request_sha256' IS NOT NULL AND metadata->>'task_id' IS NOT NULL",
        )
        .bind(d.project_id)
        .bind(d.id)
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some(task) = task.and_then(|id| Uuid::parse_str(&id).ok())
            && (Some(task) != d.task_id || d.snapshot["task_id"] != task.to_string())
        {
            let mut original = d.clone();
            original.task_id = Some(task);
            original.snapshot["task_id"] = json!(task);
            return is_current(tx, mode, env, &original).await;
        }
    }
    is_current(tx, mode, env, d).await
}

/// Missing/altered evidence is different from a failed database read.
pub(super) fn checked<T>(result: Result<T, Error>) -> Result<Option<T>, Error> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(
            Error::Rule(_)
            | Error::Validation(_)
            | Error::IdempotencyConflict
            | Error::NotFound
            | Error::EvidenceMismatch,
        ) => Ok(None),
        Err(other) => Err(other),
    }
}
