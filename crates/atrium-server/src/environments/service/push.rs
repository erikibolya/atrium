//! Durable observation of already-running CI. This service owns no operation
//! that can dispatch, retry, cancel or roll back a build.

use super::{
    Actor, CoreDeploymentStatus, CoreKind, CorePolicy, DeploymentRecord, EnvironmentError,
    EnvironmentId, EnvironmentReconciliationReport, EnvironmentRecord, EnvironmentView, QueueActor,
    ValidationIssue, append_environment_event_in_tx, insert_deployment_timeline_in_tx,
    record_environment_audit_in_tx, ts,
};
use crate::environments::provider::push::{
    Authorization, Config, Identity, Progress, Request, enabled,
};
use crate::environments::provider::{ProviderSecretBinding, provider_secret_bindings_cover};
use crate::updates::sync_jobs::{CheckoutAction, checkout_permitted_in_tx, observation_bindings};
use atrium_contracts::auth::{GlobalRole, PrincipalKind};
use atrium_contracts::environments::{
    PUSH_OBSERVED_EVENT, PushObservationStage as Stage, PushObservationView,
};
use atrium_contracts::updates::{
    CheckoutSyncMode, gitea_repository_matches_git_url, parse_project_checkout_sync_config,
};
use serde_json::{Value, json};
use sqlx::{Executor, PgPool, Postgres, Row, Transaction, postgres::PgRow};
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) fn owner_session(actor: &Actor<'_>) -> Result<(), EnvironmentError> {
    if actor.global_role == GlobalRole::Owner && actor.principal.kind == PrincipalKind::Session {
        Ok(())
    } else {
        Err(EnvironmentError::Forbidden)
    }
}

pub(super) fn require_owner(actor: &Actor<'_>, config: &Value) -> Result<(), EnvironmentError> {
    if enabled(config) {
        owner_session(actor)?;
    }
    Ok(())
}

pub(super) fn require_dispatch(environment: &EnvironmentRecord) -> Result<(), EnvironmentError> {
    if enabled(&environment.provider_config) {
        return Err(EnvironmentError::Conflict(
            "This environment only observes the existing push workflow.".into(),
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn validate_target(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    raw: &Value,
    kind: CoreKind,
    policy: CorePolicy,
    protected: bool,
    url: Option<&str>,
    branch: Option<&str>,
    tag: Option<&str>,
) -> Result<(), EnvironmentError> {
    if !enabled(raw) {
        return Ok(());
    }
    let invalid = || {
        EnvironmentError::Validation(vec![ValidationIssue::body(
            "/provider_config/observe_push",
            "invalid_value",
            "Choose automatic alpha on dev, its readiness URL and the project's protected Gitea repository. Use separate references for checkout, reads and evidence.",
        )])
    };
    let config = Config::parse(raw).map_err(|_| invalid())?;
    if kind != CoreKind::Alpha
        || policy != CorePolicy::Auto
        || protected
        || tag.is_some()
        || branch != Some("dev")
        || !config.matches_environment(url)
    {
        return Err(invalid());
    }
    let row = sqlx::query(
        "SELECT repository_url,settings FROM projects WHERE id=$1
        AND default_branch='dev' AND deleted_at IS NULL AND status='active' FOR SHARE",
    )
    .bind(project)
    .fetch_optional(tx.as_mut())
    .await?
    .ok_or_else(invalid)?;
    let repo = row
        .try_get::<Option<String>, _>("repository_url")?
        .ok_or_else(invalid)?;
    let settings: Value = row.try_get("settings")?;
    let gitea = settings
        .as_object()
        .and_then(|s| parse_project_checkout_sync_config(s).ok().flatten())
        .filter(|s| s.mode == CheckoutSyncMode::ProtectedIntegration)
        .and_then(|s| s.gitea)
        .ok_or_else(invalid)?;
    if gitea.base_url.trim_end_matches('/') != config.base_url
        || gitea.repository != config.repository
        || !config.separate_from(&gitea.secret_ref)
        || !gitea_repository_matches_git_url(&repo, &config.base_url, &config.repository)
    {
        return Err(invalid());
    }
    Ok(())
}

pub(crate) async fn subscribe(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    job: Uuid,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    // Serialize a new Git tip with the previous observer's final write. A
    // delayed verification that already saw a newer tip is history only.
    let rows = sqlx::query(
        "INSERT INTO environment_push_observations
           (project_id,environment_id,job_id,local_commit,remote_commit,destination,created_at,updated_at,stage,reason)
         SELECT e.project_id,e.id,j.id,j.local_merge_commit,j.remote_merge_commit,push_destination(e),$3,$3,
           CASE WHEN j.remote_head=j.remote_merge_commit THEN 'push_ci' ELSE 'superseded' END,
           CASE WHEN j.remote_head=j.remote_merge_commit THEN NULL ELSE 'newer_build' END
         FROM environments e JOIN verified_push_checkouts j ON j.project_id=e.project_id
         WHERE e.project_id=$1 AND j.id=$2 AND e.kind='alpha' AND e.deploy_policy='auto'
           AND e.status='active' AND NOT e.protected AND e.provider_config ? 'observe_push'
           AND e.target_branch=j.target_branch
         ORDER BY e.id FOR UPDATE OF e
         ON CONFLICT (environment_id,job_id) DO NOTHING RETURNING *")
        .bind(project).bind(job).bind(now).fetch_all(tx.as_mut()).await?;
    for row in rows {
        if row.try_get::<String, _>("stage")? == "push_ci" {
            retire_older(tx, &row, now).await?;
        }
        record(tx, &row, now).await?;
    }
    Ok(())
}

pub(super) async fn supersede_changed_destination(
    tx: &mut Transaction<'_, Postgres>,
    previous: &EnvironmentRecord,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    if !enabled(&previous.provider_config) {
        return Ok(());
    }
    // Discard any result obtained against the pre-edit revision, including
    // a disable/re-enable cycle at the same destination.
    sqlx::query(
        "UPDATE environment_push_observations SET poll_id=NULL,poll_until=NULL
        WHERE environment_id=$1 AND poll_id IS NOT NULL",
    )
    .bind(previous.id)
    .execute(tx.as_mut())
    .await?;
    let rows = sqlx::query(
        "UPDATE environment_push_observations o SET stage='superseded',
        reason='target_changed',updated_at=$2 FROM environments e
        WHERE e.id=$1 AND e.id=o.environment_id AND o.stage NOT IN ('confirmed','superseded')
          AND o.destination<>push_destination(e) RETURNING o.*",
    )
    .bind(previous.id)
    .bind(now)
    .fetch_all(tx.as_mut())
    .await?;
    for row in rows {
        record(tx, &row, now).await?;
    }
    Ok(())
}

fn stage(row: &PgRow) -> Result<Stage, EnvironmentError> {
    serde_json::from_value(row.try_get("stage_json")?)
        .map_err(|_| EnvironmentError::CorruptRow("push_stage"))
}

fn view(row: &PgRow) -> Result<PushObservationView, EnvironmentError> {
    let run_id: Option<i64> = row.try_get("run_id")?;
    let run_attempt: Option<i64> = row.try_get("run_attempt")?;
    let external_run_url = match run_id.zip(run_attempt) {
        Some((run, attempt)) => Config::parse(&row.try_get("provider_config")?)
            .ok()
            .map(|config| config.run_url(run, attempt)),
        None => None,
    };
    Ok(PushObservationView {
        environment_id: EnvironmentId::from_uuid(row.try_get("environment_id")?),
        environment_name: row.try_get("name")?,
        commit_sha: row.try_get("remote_commit")?,
        stage: stage(row)?,
        reason: row.try_get("reason")?,
        run_id,
        run_attempt,
        external_run_url,
        image_digest: row.try_get("image_digest")?,
        updated_at: ts(row.try_get("updated_at")?)?,
    })
}

pub(super) async fn attach<'c>(
    executor: impl Executor<'c, Database = Postgres>,
    mut environment: EnvironmentView,
) -> Result<EnvironmentView, EnvironmentError> {
    if environment.provider_config.contains_key("observe_push") {
        let row = sqlx::query(
            "SELECT o.*,to_jsonb(o.stage) AS stage_json,e.name,e.provider_config
            FROM environments e JOIN environment_push_observations o
              ON o.environment_id=e.id AND o.project_id=e.project_id
            WHERE e.id=$1 AND e.project_id=$2 AND o.destination=push_destination(e)
              AND o.stage<>'superseded' AND (o.stage<>'confirmed' OR o.deployment_id=$3)
            ORDER BY o.observation_seq DESC LIMIT 1",
        )
        .bind(environment.id.as_uuid())
        .bind(environment.project_id.as_uuid())
        .bind(
            environment
                .current_deployment_id
                .map(atrium_contracts::environments::EnvironmentDeploymentId::as_uuid),
        )
        .fetch_optional(executor)
        .await?;
        environment.push_observation = row.as_ref().map(view).transpose()?;
    }
    Ok(environment)
}

pub(super) async fn for_task<'c>(
    executor: impl Executor<'c, Database = Postgres>,
    project: Uuid,
    task: Uuid,
) -> Result<Vec<PushObservationView>, EnvironmentError> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (e.id) o.*,to_jsonb(o.stage) AS stage_json,e.name,e.provider_config
        FROM checkout_sync_jobs j JOIN environment_push_observations o
          ON o.project_id=j.project_id AND o.job_id=j.id
        JOIN environments e ON e.id=o.environment_id AND e.project_id=o.project_id
        WHERE j.project_id=$1 AND j.task_id=$2 AND e.kind='alpha' AND e.status='active'
          AND o.destination=push_destination(e) AND o.stage<>'confirmed'
          AND NOT (o.stage='superseded' AND EXISTS (
              SELECT FROM push_included_commits(e.current_deployment_id) inc
              WHERE inc.task_id=j.task_id AND inc.local_commit=o.local_commit))
        ORDER BY e.id,o.observation_seq DESC",
    )
    .bind(project)
    .bind(task)
    .fetch_all(executor)
    .await?;
    rows.iter().map(view).collect()
}

pub(super) async fn is_current<'c>(
    executor: impl Executor<'c, Database = Postgres>,
    environment: &EnvironmentRecord,
    deployment: &DeploymentRecord,
) -> Result<bool, EnvironmentError> {
    let (Ok(config), Some(run), Some(attempt), Some(job)) = (
        Config::parse(&environment.provider_config),
        deployment.snapshot["run_id"].as_i64(),
        deployment.snapshot["run_attempt"].as_i64(),
        deployment.snapshot["job_id"].as_str(),
    ) else {
        return Ok(false);
    };
    if deployment.idempotency_key != format!("push:{job}")
        || deployment.external_run_url.as_deref() != Some(config.run_url(run, attempt).as_str())
        || deployment.requested_by.is_some()
        || deployment.approved_by.is_some()
        || deployment.error.is_some()
        || deployment.finished_at.is_none()
    {
        return Ok(false);
    }
    Ok(sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM confirmed_push_deployments d
        JOIN environments e ON e.id=d.environment_id
        WHERE d.id=$1 AND d.environment_id=$2 AND d.project_id=$3 AND d.commit_sha=$4
          AND e.provider_config=$5 AND e.url=$6)",
    )
    .bind(deployment.id)
    .bind(environment.id)
    .bind(environment.project_id)
    .bind(&deployment.commit_sha)
    .bind(&environment.provider_config)
    .bind(&environment.url)
    .fetch_one(executor)
    .await?)
}

/// A service report can accept several local changes via one remote merge.
/// Hold every contributing checkout, run and decision until the final check.
/// Task locks also prevent new decisions through the review foreign key.
pub(super) async fn lock_history(
    tx: &mut Transaction<'_, Postgres>,
    deployment: &DeploymentRecord,
) -> Result<(), EnvironmentError> {
    sqlx::query(
        "SELECT o.job_id FROM environment_push_observations o JOIN projects p ON p.id=o.project_id
         WHERE o.deployment_id=$1 AND o.project_id=$2 AND o.environment_id=$3
         FOR SHARE OF o,p NOWAIT",
    )
    .bind(deployment.id)
    .bind(deployment.project_id)
    .bind(deployment.environment_id)
    .execute(tx.as_mut())
    .await?;
    let runs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT r.id FROM push_included_commits($1) inc
         JOIN checkout_sync_jobs j ON j.project_id=$2 AND j.task_id=inc.task_id
             AND j.local_merge_commit=inc.local_commit AND j.sync_mode='protected_integration'
             AND j.status='succeeded'
         JOIN tasks t ON t.id=j.task_id AND t.project_id=j.project_id
         JOIN runs r ON r.id=j.run_id AND r.task_id=j.task_id
         ORDER BY t.id,j.id FOR UPDATE OF t NOWAIT FOR SHARE OF j,r NOWAIT",
    )
    .bind(deployment.id)
    .bind(deployment.project_id)
    .fetch_all(tx.as_mut())
    .await?;
    sqlx::query(
        "SELECT id FROM review_decisions WHERE run_id=ANY($1) ORDER BY id FOR SHARE NOWAIT",
    )
    .bind(runs)
    .execute(tx.as_mut())
    .await?;
    Ok(())
}

async fn record(
    tx: &mut Transaction<'_, Postgres>,
    row: &PgRow,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let project: Uuid = row.try_get("project_id")?;
    let environment: Uuid = row.try_get("environment_id")?;
    let job: Uuid = row.try_get("job_id")?;
    let task: Option<Uuid> =
        sqlx::query_scalar("SELECT task_id FROM checkout_sync_jobs WHERE project_id=$1 AND id=$2")
            .bind(project)
            .bind(job)
            .fetch_one(tx.as_mut())
            .await?;
    let payload = json!({
        "environment_id":environment,"job_id":job,"task_id":task,
        "stage":row.try_get::<String,_>("stage")?,"reason":row.try_get::<Option<String>,_>("reason")?,
        "commit_sha":row.try_get::<String,_>("remote_commit")?,
        "local_commit":row.try_get::<String,_>("local_commit")?,
        "run_id":row.try_get::<Option<i64>,_>("run_id")?,
        "run_attempt":row.try_get::<Option<i64>,_>("run_attempt")?,
        "publish_job_id":row.try_get::<Option<i64>,_>("publish_job_id")?,
        "image_digest":row.try_get::<Option<String>,_>("image_digest")?,
        "deployment_id":row.try_get::<Option<Uuid>,_>("deployment_id")?,
    });
    let revision: i64 = sqlx::query_scalar("SELECT revision FROM environments WHERE id=$1")
        .bind(environment)
        .fetch_one(tx.as_mut())
        .await?;
    append_environment_event_in_tx(
        tx,
        project,
        PUSH_OBSERVED_EVENT,
        environment,
        u64::try_from(revision).map_err(|_| EnvironmentError::CorruptRow("revision"))?,
        QueueActor::System,
        payload.clone(),
        None,
        now,
    )
    .await?;
    record_environment_audit_in_tx(
        tx,
        project,
        PUSH_OBSERVED_EVENT,
        "environment",
        environment,
        QueueActor::System,
        payload,
    )
    .await
}

async fn confirm(
    tx: &mut Transaction<'_, Postgres>,
    observation: &PgRow,
    config: &Config,
    identity: &Identity,
    now: OffsetDateTime,
) -> Result<Uuid, EnvironmentError> {
    let id = Uuid::now_v7();
    let env: Uuid = observation.try_get("environment_id")?;
    let job: Uuid = observation.try_get("job_id")?;
    let remote: String = observation.try_get("remote_commit")?;
    let task: Uuid = observation.try_get("task_id")?;
    let run = identity
        .run_id
        .ok_or(EnvironmentError::CorruptRow("run_id"))?;
    let attempt = identity
        .attempt
        .ok_or(EnvironmentError::CorruptRow("run_attempt"))?;
    let snapshot = json!({
        "environment_kind":"alpha","environment_id":env,"job_id":job,"task_id":task,
        "local_commit":observation.try_get::<String,_>("local_commit")?,
        "commit_sha":remote,"destination":observation.try_get::<String,_>("destination")?,
        "run_id":run,"run_attempt":identity.attempt,"publish_job_id":identity.job,
        "image_digest":identity.digest,"ready":true,
    });
    let row=sqlx::query("INSERT INTO environment_deployments
        (id,project_id,environment_id,task_id,source_type,source_ref,commit_sha,confirmed_commit_sha,
         status,idempotency_key,snapshot,provider_status,external_run_url,started_at,finished_at,created_at,updated_at)
        VALUES ($1,$2,$3,$4,'commit','dev',$5,$5,'succeeded',$6,$7,'push_confirmed',$8,$9,$10,$10,$10)
        RETURNING *").bind(id).bind(observation.try_get::<Uuid,_>("project_id")?).bind(env)
        .bind(task).bind(remote).bind(format!("push:{job}")).bind(&snapshot).bind(config.run_url(run, attempt))
        .bind(observation.try_get::<OffsetDateTime,_>("created_at")?).bind(now)
        .fetch_one(tx.as_mut()).await?;
    let deployment = DeploymentRecord::from_row(&row)?;
    insert_deployment_timeline_in_tx(
        tx,
        &deployment,
        "push_confirmed",
        None,
        Some(CoreDeploymentStatus::Succeeded),
        QueueActor::System,
        snapshot,
        now,
    )
    .await?;
    sqlx::query("UPDATE environments SET current_deployment_id=$2,revision=revision+1,updated_at=$3 WHERE id=$1")
        .bind(env).bind(id).bind(now).execute(tx.as_mut()).await?;
    Ok(id)
}

/// Once Git has proved a newer tip, stop all earlier unfinished reads even
/// if the Actions service still returns a complete response for the old tip.
/// The last confirmed deployment stays current until its replacement is ready.
async fn retire_older(
    tx: &mut Transaction<'_, Postgres>,
    updated: &PgRow,
    now: OffsetDateTime,
) -> Result<(), EnvironmentError> {
    let rows = sqlx::query(
        "UPDATE environment_push_observations SET stage='superseded',
        reason='newer_build',updated_at=$4,poll_id=NULL,poll_until=NULL,retry_at=NULL
        WHERE environment_id=$1 AND destination=$2
          AND stage NOT IN ('confirmed','superseded') AND observation_seq<$3 RETURNING *",
    )
    .bind(updated.try_get::<Uuid, _>("environment_id")?)
    .bind(updated.try_get::<String, _>("destination")?)
    .bind(updated.try_get::<i64, _>("observation_seq")?)
    .bind(now)
    .fetch_all(tx.as_mut())
    .await?;
    for row in rows {
        record(tx, &row, now).await?;
    }
    Ok(())
}

struct Access {
    bindings: Vec<ProviderSecretBinding>,
    newest: Option<i64>,
}

async fn authorize(
    tx: &mut Transaction<'_, Postgres>,
    row: &PgRow,
    config: &Config,
    raw: &Value,
    progress: &mut Progress,
) -> Result<Option<Access>, EnvironmentError> {
    let project: Uuid = row.try_get("project_id")?;
    let env: Uuid = row.try_get("environment_id")?;
    let job: Uuid = row.try_get("job_id")?;
    let remote: String = row.try_get("remote_commit")?;
    if !row.try_get::<bool, _>("target_matches")? {
        progress.stage = Stage::Superseded;
        progress.reason = Some("target_changed");
        return Ok(None);
    }
    if !row.try_get::<bool, _>("valid_proof")? {
        progress.reason = Some("review_evidence_missing");
        return Ok(None);
    }
    if row.try_get::<String, _>("remote_head")? != remote {
        progress.stage = Stage::Superseded;
        progress.reason = Some("newer_build");
        return Ok(None);
    }
    let bindings = observation_bindings(tx, project, job, &config.base_url, &config.repository)
        .await
        .map_err(|error| match error {
            crate::updates::UpdateError::Database(db) => EnvironmentError::Database(db),
            _ => EnvironmentError::CorruptRow("checkout_evidence"),
        })?;
    let bindings = match bindings {
        Ok(bindings) => bindings,
        Err(reason) => {
            progress.reason = Some(reason);
            return Ok(None);
        }
    };
    let checkout: Option<Value> = row.try_get("checkout")?;
    if !provider_secret_bindings_cover(project, raw, &bindings)
        || !checkout
            .as_ref()
            .and_then(|value| value.pointer("/gitea/secret_ref"))
            .and_then(Value::as_str)
            .is_some_and(|reference| config.separate_from(reference))
        || row.try_get::<Vec<Uuid>, _>("grants")?.len() != 3
    {
        progress.reason = Some("access_denied");
        return Ok(None);
    }
    let newest: Option<i64> = sqlx::query_scalar(
        "SELECT max(run_id) FROM environment_push_observations
        WHERE environment_id=$1 AND job_id<>$2 AND destination=$3",
    )
    .bind(env)
    .bind(job)
    .bind(row.try_get::<String, _>("destination")?)
    .fetch_one(tx.as_mut())
    .await?;
    if newest.is_some() && progress.identity.run_id.is_some() && newest >= progress.identity.run_id
    {
        progress.stage = Stage::Superseded;
        progress.reason = Some("newer_build");
        return Ok(None);
    }
    Ok(Some(Access { bindings, newest }))
}

#[derive(Clone, Copy)]
struct Key {
    project: Uuid,
    environment: Uuid,
    job: Uuid,
}

struct Permit<'a> {
    pool: &'a PgPool,
    key: Key,
    id: Uuid,
    until: OffsetDateTime,
    grants: Vec<Uuid>,
    checkout: Value,
}

impl Permit<'_> {
    // Saving a result clears the poll fields. While still holding the row
    // lock, compare the exact row returned by UPDATE and the live deployment
    // proof. Check the original deadline after the evidence checks, including
    // any time spent writing timeline, event and audit rows.
    async fn valid<'c>(
        &self,
        executor: impl Executor<'c, Database = Postgres>,
        saved: Option<&Value>,
    ) -> Result<bool, sqlx::Error> {
        let Key {
            project,
            environment,
            job,
        } = self.key;
        sqlx::query_scalar(
            "SELECT CASE WHEN EXISTS(
            SELECT FROM environment_push_observations o
            JOIN environments e ON e.id=o.environment_id AND e.project_id=o.project_id
            JOIN projects p ON p.id=o.project_id
            JOIN verified_push_checkouts j ON j.id=o.job_id AND j.project_id=o.project_id
              AND j.local_merge_commit=o.local_commit AND j.remote_merge_commit=o.remote_commit
              AND j.remote_head=o.remote_commit AND j.target_branch=e.target_branch
            JOIN tasks t ON t.id=j.task_id AND t.project_id=j.project_id
            JOIN project_loops l ON l.project_id=o.project_id
            WHERE o.environment_id=$1 AND o.project_id=$2 AND o.job_id=$3
              AND CASE WHEN $8::jsonb IS NULL THEN o.poll_id=$4 AND o.poll_until=$7
                  ELSE o.poll_id IS NULL AND to_jsonb(o)=$8 AND (
                      o.deployment_id IS NULL OR EXISTS(
                          SELECT FROM confirmed_push_deployments d WHERE d.id=o.deployment_id
                            AND d.environment_id=$1 AND d.project_id=$2 AND d.job_id=$3))
                  END
              AND o.destination=push_destination(e)
              AND p.status='active' AND p.deleted_at IS NULL AND e.status='active'
              AND (t.status='done' OR (t.status='blocked' AND EXISTS (
                  SELECT FROM goal_acceptance_plans a WHERE a.task_id=t.id AND a.accepted_at IS NULL
                  AND a.build_commit=o.local_commit AND a.requested_at IS NOT NULL)))
              AND l.only_generation_job_id IS NULL AND p.settings->'checkout_sync'=$5
              AND push_grants(o.project_id,e.provider_config,j.sync_config)=$6)
            THEN clock_timestamp()<$7 ELSE false END",
        )
        .bind(environment)
        .bind(project)
        .bind(job)
        .bind(self.id)
        .bind(&self.checkout)
        .bind(&self.grants)
        .bind(self.until)
        .bind(saved)
        .fetch_one(executor)
        .await
    }
}

#[async_trait::async_trait]
impl Authorization for Permit<'_> {
    async fn active(&self) -> bool {
        self.valid(self.pool, None).await.unwrap_or(false)
    }
}

async fn load(
    tx: &mut Transaction<'_, Postgres>,
    key: Key,
    poll: Option<&Permit<'_>>,
    now: OffsetDateTime,
) -> Result<Option<PgRow>, EnvironmentError> {
    let Key {
        project,
        environment,
        job,
    } = key;
    let action = if poll.is_some() {
        CheckoutAction::FinishPoll
    } else {
        CheckoutAction::NewLease
    };
    if !checkout_permitted_in_tx(tx, project, action).await? {
        return Ok(None);
    }
    Ok(sqlx::query(
        "SELECT o.*,e.provider_config,j.task_id,j.remote_head,$4::uuid AS expected_poll,
        p.settings->'checkout_sync' AS checkout,
        push_grants(o.project_id,e.provider_config,j.sync_config) AS grants,
        o.destination=push_destination(e) AS target_matches,
        EXISTS(SELECT FROM verified_push_checkouts v WHERE v.id=j.id AND v.project_id=e.project_id
            AND v.local_merge_commit=o.local_commit AND v.remote_merge_commit=o.remote_commit
            AND v.target_branch=e.target_branch) AS valid_proof
        FROM environments e JOIN environment_push_observations o
            ON o.environment_id=e.id AND o.project_id=e.project_id
        JOIN checkout_sync_jobs j ON j.id=o.job_id AND j.project_id=e.project_id
        JOIN projects p ON p.id=e.project_id
        WHERE e.id=$1 AND e.project_id=$2 AND o.job_id=$3 AND e.status='active'
          AND e.kind='alpha' AND e.deploy_policy='auto' AND NOT e.protected
          AND e.provider_config ? 'observe_push' AND o.stage NOT IN ('confirmed','superseded')
          AND (($4::uuid IS NULL AND (o.retry_at IS NULL OR o.retry_at<=$5)
               AND (o.poll_id IS NULL OR o.poll_until<=clock_timestamp()))
              OR (o.poll_id=$4 AND o.poll_until=$6 AND o.poll_until>clock_timestamp()))
         FOR UPDATE OF e,o SKIP LOCKED",
    )
    .bind(environment)
    .bind(project)
    .bind(job)
    .bind(poll.map(|p| p.id))
    .bind(now)
    .bind(poll.map(|p| p.until))
    .fetch_optional(tx.as_mut())
    .await?)
}

fn identity(row: &PgRow) -> Result<Identity, EnvironmentError> {
    Ok(Identity {
        run_id: row.try_get("run_id")?,
        attempt: row.try_get("run_attempt")?,
        job: row.try_get("publish_job_id")?,
        digest: row.try_get("image_digest")?,
    })
}

type Outcome = (bool, Stage, Option<&'static str>);

async fn save(
    mut tx: Transaction<'_, Postgres>,
    row: &PgRow,
    config: &Config,
    progress: &Progress,
    provider_permit: Option<&Permit<'_>>,
    now: OffsetDateTime,
) -> Result<Option<Outcome>, EnvironmentError> {
    let confirmed = if progress.stage == Stage::Confirmed && progress.reason.is_none() {
        Some(confirm(&mut tx, row, config, &progress.identity, now).await?)
    } else {
        None
    };
    let changed = identity(row)? != progress.identity
        || json!(progress.stage) != row.try_get::<String, _>("stage")?
        || progress.reason != row.try_get::<Option<String>, _>("reason")?.as_deref();
    let outages = if progress.reason == Some("provider_unavailable") {
        (row.try_get::<i16, _>("outage_count")? + 1).min(7)
    } else {
        0
    };
    let retry =
        (outages >= 3).then(|| now + time::Duration::seconds((30_i64 << (outages - 3)).min(300)));
    let expected_poll: Option<Uuid> = row.try_get("expected_poll")?;
    let deadline = expected_poll
        .map(|_| row.try_get::<OffsetDateTime, _>("poll_until"))
        .transpose()?;
    let Some(updated) = sqlx::query(
        "UPDATE environment_push_observations AS o SET stage=$3,reason=$4,
        run_id=$5,run_attempt=$6,publish_job_id=$7,image_digest=$8,deployment_id=$9,
        checked_at=$10,updated_at=CASE WHEN $11 THEN $10 ELSE updated_at END,
        poll_id=NULL,poll_until=NULL,outage_count=$12,retry_at=$13
        WHERE environment_id=$1 AND job_id=$2
          AND ($14::uuid IS NULL OR (poll_id=$14 AND poll_until=$15 AND poll_until>clock_timestamp()))
         RETURNING o.*,to_jsonb(o) AS receipt",
    )
    .bind(row.try_get::<Uuid, _>("environment_id")?)
    .bind(row.try_get::<Uuid, _>("job_id")?)
    .bind(json!(progress.stage).as_str())
    .bind(progress.reason)
    .bind(progress.identity.run_id)
    .bind(progress.identity.attempt)
    .bind(progress.identity.job)
    .bind(&progress.identity.digest)
    .bind(confirmed)
    .bind(now)
    .bind(changed)
    .bind(outages)
    .bind(retry)
    .bind(expected_poll)
    .bind(deadline)
    .fetch_optional(tx.as_mut())
    .await?
    else {
        tx.rollback().await?;
        return Ok(None);
    };
    if changed {
        record(&mut tx, &updated, now).await?;
    }
    let valid = if let Some(permit) = provider_permit {
        let receipt = updated.try_get("receipt")?;
        permit.valid(tx.as_mut(), Some(&receipt)).await?
    } else if let Some(until) = deadline {
        // A local denial (for example a withdrawn grant) may explain why a
        // poll stopped. It still cannot be published by an expired observer.
        sqlx::query_scalar("SELECT clock_timestamp()<$1")
            .bind(until)
            .fetch_one(tx.as_mut())
            .await?
    } else {
        // A denial discovered before issuing a lease races a maintenance drain.
        crate::queue::claim::deploy_permits_dispatch(&mut tx).await?
    };
    if !valid {
        tx.rollback().await?;
        return Ok(None);
    }
    tx.commit().await?;
    Ok(Some((changed, progress.stage, progress.reason)))
}

/// Claim briefly, poll with the transaction closed, then recheck the complete
/// checkout and all grants under lock. Only the current poll may write evidence.
async fn reconcile_one(
    state: &crate::AppState,
    key: Key,
) -> Result<Option<Outcome>, EnvironmentError> {
    let mut tx = state.pool().begin().await?;
    let Some(row) = load(&mut tx, key, None, state.auth().now()).await? else {
        return Ok(None);
    };
    let raw: Value = row.try_get("provider_config")?;
    let config = Config::parse(&raw).map_err(|_| EnvironmentError::CorruptRow("observe_push"))?;
    let mut progress = Progress::new(identity(&row)?);
    let Some(access) = authorize(&mut tx, &row, &config, &raw, &mut progress).await? else {
        return save(tx, &row, &config, &progress, None, state.auth().now()).await;
    };
    let id = Uuid::now_v7();
    let until = sqlx::query_scalar(
        "UPDATE environment_push_observations SET poll_id=$3,poll_until=clock_timestamp()+interval '20 seconds'
         WHERE environment_id=$1 AND job_id=$2 RETURNING poll_until",
    )
    .bind(key.environment)
    .bind(key.job)
    .bind(id)
    .fetch_one(tx.as_mut())
    .await?;
    let permit = Permit {
        pool: state.pool(),
        key,
        id,
        until,
        grants: row.try_get("grants")?,
        checkout: row.try_get("checkout")?,
    };
    if !crate::queue::claim::deploy_permits_dispatch(&mut tx).await? {
        return Ok(None);
    }
    tx.commit().await?;
    let request = Request {
        config: &config,
        raw: &raw,
        bindings: &access.bindings,
        project: key.project,
        environment: key.environment,
        commit: row.try_get("remote_commit")?,
        now: state.auth().now(),
        newest: access.newest,
        authorization: &permit,
    };
    state
        .environment_providers()
        .observe_push(request, &mut progress)
        .await;

    let mut tx = state.pool().begin().await?;
    let Some(current) = load(&mut tx, key, Some(&permit), state.auth().now()).await? else {
        return Ok(None);
    };
    let mut guard = Progress::new(identity(&current)?);
    if let Some(rechecked) = authorize(&mut tx, &current, &config, &raw, &mut guard).await? {
        if current.try_get::<Vec<Uuid>, _>("grants")? != permit.grants {
            guard.reason = Some("access_denied");
        } else if rechecked.newest.is_some()
            && rechecked.newest >= progress.identity.run_id
            && progress.identity.run_id.is_some()
        {
            guard.stage = Stage::Superseded;
            guard.reason = Some("newer_build");
        } else {
            return save(
                tx,
                &current,
                &config,
                &progress,
                Some(&permit),
                state.auth().now(),
            )
            .await;
        }
    }
    save(tx, &current, &config, &guard, None, state.auth().now()).await
}

pub(super) async fn reconcile(
    state: &crate::AppState,
    report: &mut EnvironmentReconciliationReport,
) -> Result<(), EnvironmentError> {
    let jobs:Vec<(Uuid,Uuid,Uuid)>=sqlx::query_as("SELECT project_id,environment_id,job_id FROM (
        SELECT DISTINCT ON(o.environment_id) o.project_id,o.environment_id,o.job_id,
            o.checked_at,o.observation_seq,o.retry_at,o.poll_until
        FROM environment_push_observations o JOIN environments e ON e.id=o.environment_id
        JOIN projects p ON p.id=o.project_id
        JOIN project_loops l ON l.project_id=p.id
        WHERE e.project_id=p.id AND p.status='active' AND p.deleted_at IS NULL
          AND e.status='active' AND e.kind='alpha' AND e.deploy_policy='auto' AND NOT e.protected
          AND e.provider_config ? 'observe_push' AND l.only_generation_job_id IS NULL AND l.state<>'draining'
          AND EXISTS (SELECT FROM supervisor_state WHERE id=1 AND NOT deploy_draining)
          AND o.stage NOT IN ('confirmed','superseded')
        ORDER BY o.environment_id,o.observation_seq DESC
        ) latest WHERE (retry_at IS NULL OR retry_at<=$1) AND (poll_until IS NULL OR poll_until<=clock_timestamp())
        ORDER BY checked_at NULLS FIRST,observation_seq DESC LIMIT 32")
        .bind(state.auth().now()).fetch_all(state.pool()).await?;
    let mut jobs = jobs.into_iter();
    let mut active = tokio::task::JoinSet::new();
    loop {
        while active.len() < 4 {
            let Some((project, environment, job)) = jobs.next() else {
                break;
            };
            let state = state.clone();
            active.spawn(async move {
                let key = Key {
                    project,
                    environment,
                    job,
                };
                (key, Box::pin(reconcile_one(&state, key)).await)
            });
        }
        let Some(result) = active.join_next().await else {
            break;
        };
        let Ok((key, outcome)) = result else {
            report.failed_environments += 1;
            tracing::warn!("push observation interrupted");
            continue;
        };
        match outcome {
            Ok(Some((changed, stage, reason))) => {
                report.polled_deployments += 1;
                report.updated_deployments += usize::from(changed);
                report.confirmed_deployments += usize::from(stage == Stage::Confirmed);
                report.terminal_deployments +=
                    usize::from(matches!(stage, Stage::Confirmed | Stage::Superseded));
                report.transient_failures += usize::from(reason == Some("provider_unavailable"));
            }
            Ok(None) => {}
            Err(error) if error.is_busy() => {}
            Err(error) => {
                report.failed_environments += 1;
                tracing::warn!(project_id=%key.project,environment_id=%key.environment,job_id=%key.job,
                    error=%crate::audit::redact_log_message(&error.to_string()),"push observation failed");
            }
        }
    }
    Ok(())
}
