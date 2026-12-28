//! Evidence for the direct checkout path. Protected checkouts have their own
//! push observation and never submit a provider request through this queue.

use super::{
    CoreDeploymentStatus, CoreSourceType, DeploymentRecord, EnvironmentError as Error,
    EnvironmentRecord, QueueActor, deployment_idempotency_key, json_digest, merge_approval, proof,
    record_environment_audit_in_tx, selection,
};
use atrium_contracts::ids::{ProjectId, RunId};
use atrium_contracts::updates::{
    CheckoutSyncMode, checkout_sync_idempotency_key, parse_project_checkout_sync_config,
};
use atrium_contracts::validation::is_valid_repository_url;
use serde_json::{Value, json};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

const MISMATCH: &str = "checkout_evidence_mismatch";

pub(super) async fn record_dispatch(
    tx: &mut Transaction<'_, Postgres>,
    d: &DeploymentRecord,
) -> Result<Option<Uuid>, Error> {
    let mut metadata = json!({
        "environment_id": d.environment_id,
        "deployment_id": d.id,
        "commit_sha": d.commit_sha,
        "task_id": d.task_id,
        "synchronized_branch": d.source_ref,
        "checkout_sync_confirmed": true,
        "reviewed_commit": true,
        "deferred": d.snapshot["deferred"].as_bool().unwrap_or(true),
    });
    let (action, target, id, dispatched) = match d.status {
        CoreDeploymentStatus::Building => (
            "environment.alpha_auto_deploy_triggered",
            "environment_deployment",
            d.id,
            Some(d.id),
        ),
        CoreDeploymentStatus::Failed => {
            let code = match d.provider_status.as_deref() {
                Some("secret_binding_denied") => "provider_secret_binding_denied",
                Some("dispatch_outcome_unknown") => "provider_dispatch_outcome_unknown",
                Some("dispatch_persistence_failed") => "provider_dispatch_persistence_failed",
                _ => "provider_dispatch_failed",
            };
            metadata["error_code"] = json!(code);
            metadata["deployment_error"] = json!(code);
            (
                "environment.alpha_auto_deploy_failed",
                "environment",
                d.environment_id,
                None,
            )
        }
        _ => return Err(Error::EvidenceMismatch),
    };
    record_environment_audit_in_tx(
        tx,
        d.project_id,
        action,
        target,
        id,
        QueueActor::System,
        metadata,
    )
    .await?;
    Ok(dispatched)
}

pub(super) struct Source<'a> {
    pub env: &'a EnvironmentRecord,
    pub task: Option<Uuid>,
    pub branch: &'a str,
    pub commit: &'a str,
    pub key: &'a str,
    pub snapshot: &'a Value,
}

impl Source<'_> {
    /// Old FIFO entries used a deferred audit without a pending ID. They
    /// still need an independent receipt and an unchanged destination.
    async fn queued(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        id: Uuid,
        slug: &str,
    ) -> Result<bool, Error> {
        let rows: Vec<(Value, bool)> = sqlx::query_as(
            "SELECT a.metadata, CASE WHEN a.metadata ? 'pending_id' THEN false ELSE EXISTS (
               SELECT FROM audit_events u WHERE u.project_id=a.project_id
                 AND u.target_id=a.target_id AND u.action='environment.updated' AND u.seq>a.seq
                 AND u.metadata->'changed_fields' ?| ARRAY['provider_config','target_branch','target_tag','kind']
             ) END FROM audit_events a
             WHERE a.project_id=$1 AND a.target_type='environment' AND a.target_id=$2
               AND a.actor_type='system' AND a.outcome='success'
               AND a.action IN ('environment.alpha_auto_deploy_deferred','environment.alpha_auto_deploy_queued')
               AND (a.metadata->>'pending_id'=$3 OR
                    (NOT (a.metadata ? 'pending_id') AND a.metadata->>'commit_sha'=$4))
             LIMIT 2",
        )
        .bind(self.env.project_id).bind(self.env.id).bind(id.to_string()).bind(self.commit)
        .fetch_all(tx.as_mut()).await?;
        let [(receipt, false)] = rows.as_slice() else {
            return Ok(false);
        };
        if receipt["environment_id"] != self.env.id.to_string()
            || receipt["commit_sha"] != self.commit
            || receipt["task_id"] != self.snapshot["task_id"]
            || receipt["synchronized_branch"] != self.branch
            || receipt["checkout_sync_confirmed"] != true
            || receipt["reviewed_commit"] != true
        {
            return Ok(false);
        }
        if receipt.get("pending_id").is_none() {
            return Ok(self.snapshot.get("checkout_sync_job_id").is_none()
                && self.snapshot.get("review_decision_id").is_none()
                && self.snapshot.get("deferred").is_none());
        }
        Ok(
            receipt["snapshot_sha256"] == json_digest(self.snapshot.clone())?
                && receipt["destination_sha256"] == selection::destination_sha256(self.env, slug)?,
        )
    }

    pub(super) async fn pending_error(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        pending: Uuid,
        slug: &str,
        settings: &Value,
        repository: Option<&str>,
    ) -> Result<Option<&'static str>, Error> {
        let direct = settings.as_object().is_some_and(|map| {
            parse_project_checkout_sync_config(map)
                .is_ok_and(|config| config.is_none_or(|c| c.mode == CheckoutSyncMode::Direct))
        });
        if !direct
            || !repository.is_some_and(is_valid_repository_url)
            || !self.queued(tx, pending, slug).await?
        {
            return Ok(Some(MISMATCH));
        }
        self.verify(tx, proof::Mode::Decision, repository).await
    }

    async fn verify(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        mode: proof::Mode<'_>,
        repository: Option<&str>,
    ) -> Result<Option<&'static str>, Error> {
        let snapshot = self.snapshot;
        let run = snapshot["run_id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok());
        let (Some(task), Some(run)) = (self.task, run) else {
            return Ok(Some(MISMATCH));
        };
        let project = self.env.project_id;
        if snapshot["environment_id"] != self.env.id.to_string()
            || snapshot["commit_sha"] != self.commit
            || snapshot["source_type"] != "commit"
            || snapshot["source_ref"] != self.branch
            || snapshot["task_id"] != task.to_string()
            || snapshot["reviewed"] != true
            || snapshot["on_default_branch"] != true
            || snapshot["checkout_sync_confirmed"] != true
            || snapshot["synchronized_branch"] != self.branch
            || snapshot["synchronized_ref"] != format!("refs/heads/{}", self.branch)
            || self.key
                != deployment_idempotency_key(
                    &self.env.id.to_string(),
                    CoreSourceType::Commit,
                    self.commit,
                    None,
                )
        {
            return Ok(Some(MISMATCH));
        }
        let key = checkout_sync_idempotency_key(
            ProjectId::from_uuid(project),
            RunId::from_uuid(run),
            self.commit,
        );
        let lock = if matches!(mode, proof::Mode::Decision) {
            "FOR SHARE NOWAIT"
        } else {
            ""
        };
        // A pending push also needs the recorded repository to remain current.
        // Historical deployments never grant a new checkout lease.
        let sql = format!(
            "SELECT j.id FROM checkout_sync_jobs j WHERE j.project_id=$1 AND j.task_id=$2
               AND j.run_id=$3 AND j.idempotency_key=$4 AND j.target_branch=$5
               AND j.target_commit=$6 AND j.remote_head=$6 AND j.sync_mode='direct'
               AND j.status='succeeded' AND ($7::text IS NULL OR j.source_repository_url=$7)
               AND checkout_receipts_match(j) {lock}"
        );
        let Some(job) = sqlx::query_scalar::<_, Uuid>(sqlx::AssertSqlSafe(sql))
            .bind(project)
            .bind(task)
            .bind(run)
            .bind(key)
            .bind(self.branch)
            .bind(self.commit)
            .bind(repository)
            .fetch_optional(tx.as_mut())
            .await?
        else {
            return Ok(Some(MISMATCH));
        };
        if snapshot
            .get("checkout_sync_job_id")
            .is_some_and(|id| *id != job.to_string())
        {
            return Ok(Some(MISMATCH));
        }
        if matches!(mode, proof::Mode::Decision) {
            lock_review(tx, project, task, run).await?;
        }
        let approval = merge_approval(tx, project, task, run, self.commit).await?;
        if !approval.is_some_and(|id| {
            snapshot
                .get("review_decision_id")
                .is_none_or(|v| *v == id.to_string())
        }) {
            return Ok(Some("review_evidence_missing"));
        }
        Ok(None)
    }
}

// Exclude a new decision through its FK, then lock existing rows on a
// fresh statement snapshot. Both the direct FIFO and protected PR operations
// must defer a busy review without recording an adverse decision.
pub(super) async fn lock_review(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    task: Uuid,
    run: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT id FROM tasks WHERE project_id=$1 AND id=$2 FOR UPDATE NOWAIT")
        .bind(project)
        .bind(task)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("SELECT id FROM runs WHERE task_id=$1 AND id=$2 FOR SHARE NOWAIT")
        .bind(task)
        .bind(run)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("SELECT id FROM review_decisions WHERE task_id=$1 AND run_id=$2 ORDER BY id FOR SHARE NOWAIT")
        .bind(task).bind(run).execute(tx.as_mut()).await?;
    sqlx::query("SELECT task_id FROM goal_acceptance_plans WHERE task_id=$1 AND project_id=$2 FOR SHARE NOWAIT")
        .bind(task).bind(project).execute(tx.as_mut()).await?;
    Ok(())
}

pub(super) async fn check_original(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
    original: &DeploymentRecord,
    mode: proof::Mode<'_>,
) -> Result<(), Error> {
    if original.requested_by.is_some() {
        return Ok(());
    }
    let source = Source {
        env,
        task: original.task_id,
        branch: original.source_ref.as_deref().unwrap_or_default(),
        commit: &original.commit_sha,
        key: &original.idempotency_key,
        snapshot: &original.snapshot,
    };
    if original.source_type != CoreSourceType::Commit
        || original.snapshot["environment_kind"] != "alpha"
        || source.verify(tx, mode, None).await?.is_some()
    {
        return Err(Error::EvidenceMismatch);
    }
    Ok(())
}
