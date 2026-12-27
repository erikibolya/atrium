//! Authorization at the last reversible step. User actions keep the exact
//! request credential, including its CSRF check. Only the automatic alpha
//! path can dispatch without a user.

use super::{
    Actor, CoreKind, CorePolicy, EnvironmentError, EnvironmentRecord, MutationCredential,
    QueueActor,
};
use crate::AppState;
use crate::api::access::{LockedCredential, check_pat_project};
use crate::authz::Capability;
use atrium_contracts::auth::PrincipalKind;
use axum::http::HeaderMap;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

/// Neither a waiting checkout nor an autonomous claim necessarily has a
/// deployment row yet. Read both on the same snapshot as the directory entry,
/// or after locking the destination for a destructive change.
pub(super) struct Outstanding {
    pub pending_alpha: bool,
    pub unresolved_dispatch: bool,
}

pub(super) async fn outstanding(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
) -> Result<Outstanding, EnvironmentError> {
    // On recovery the failed record can have a new UUID. Match the durable
    // request identity, including its source, rather than just the new ID.
    let (pending_alpha, unresolved_dispatch) = sqlx::query_as(
        "SELECT EXISTS(SELECT FROM environment_pending_alpha_deployments WHERE environment_id=$1),
                EXISTS(SELECT FROM environment_dispatch_claims c
                       WHERE c.environment_id=$1 AND NOT EXISTS (
                           SELECT FROM environment_deployments d
                           WHERE d.project_id=$2 AND d.environment_id=c.environment_id
                             AND d.idempotency_key=c.idempotency_key AND d.status<>'queued'
                             AND d.source_type=c.source_type AND d.commit_sha=c.commit_sha
                             AND d.version_tag IS NOT DISTINCT FROM c.version_tag
                             AND (d.id=c.deployment_id OR
                                  (d.status='failed' AND d.error='provider_dispatch_outcome_unknown'))))",
    )
    .bind(env.id)
    .bind(env.project_id)
    .fetch_one(tx.as_mut())
    .await?;
    Ok(Outstanding {
        pending_alpha,
        unresolved_dispatch,
    })
}

/// Manual replay is resolved first. A new request must not jump the FIFO
/// between a checkout commit and its wakeup, or while its proof is locked.
pub(super) async fn require_manual_slot(
    tx: &mut Transaction<'_, Postgres>,
    env: &EnvironmentRecord,
) -> Result<(), EnvironmentError> {
    if super::current_active_deployment_count(tx, env.id, None).await?
        || (env.kind == CoreKind::Alpha
            && env.deploy_policy == CorePolicy::Auto
            && !env.protected
            && sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM environment_pending_alpha_deployments WHERE environment_id=$1)",
            )
            .bind(env.id)
            .fetch_one(tx.as_mut())
            .await?)
    {
        return Err(EnvironmentError::Rule(
            super::rules::EnvironmentRuleError::ConcurrentDeploymentActive,
        ));
    }
    Ok(())
}

pub(super) enum Dispatch<'a> {
    AutoAlpha,
    Operator {
        state: &'a AppState,
        account: Uuid,
        project: Uuid,
        environment: Uuid,
        capability: Capability,
        credential: MutationCredential<'a>,
    },
}

pub(super) struct Permit<'a>(Option<(&'a AppState, LockedCredential)>);

impl Permit<'_> {
    // The operator's rows stay locked by the outer transaction. The clock
    // can still cross a session or PAT deadline during a second DB write.
    pub(super) fn current(&self) -> Result<(), EnvironmentError> {
        if let Some((state, identity)) = &self.0 {
            identity
                .current(state)
                .map_err(EnvironmentError::Authorization)?;
        }
        Ok(())
    }
}

impl<'a> Dispatch<'a> {
    pub(super) fn manual(
        state: &'a AppState,
        actor: &Actor<'a>,
        headers: &HeaderMap,
        env: &EnvironmentRecord,
    ) -> Result<Self, EnvironmentError> {
        if !actor.allows_team(None) {
            return Err(EnvironmentError::NotFound);
        }
        let capability = if env.kind == CoreKind::Production {
            if actor.principal.kind != PrincipalKind::Session {
                return Err(EnvironmentError::Forbidden);
            }
            Capability::EnvironmentApprove
        } else {
            check_pat_project(
                actor.principal,
                env.project_id,
                &["environment:deploy"],
                true,
            )
            .map_err(EnvironmentError::Authorization)?;
            Capability::EnvironmentDeploy
        };
        Ok(Self::Operator {
            state,
            account: actor.account_id,
            project: env.project_id,
            environment: env.id,
            capability,
            credential: MutationCredential::new(actor.principal, headers)
                .map_err(EnvironmentError::Authorization)?,
        })
    }

    pub(super) fn actor(&self) -> QueueActor {
        match self {
            Self::AutoAlpha => QueueActor::System,
            Self::Operator { account, .. } => QueueActor::User(*account),
        }
    }

    pub(super) async fn check(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        env: &EnvironmentRecord,
    ) -> Result<Permit<'a>, EnvironmentError> {
        match self {
            Self::AutoAlpha
                if env.kind == CoreKind::Alpha
                    && env.deploy_policy == CorePolicy::Auto
                    && !env.protected =>
            {
                Ok(Permit(None))
            }
            Self::Operator {
                state,
                project,
                environment,
                capability,
                credential,
                ..
            } if *project == env.project_id
                && *environment == env.id
                && (*capability == Capability::EnvironmentApprove)
                    == (env.kind == CoreKind::Production) =>
            {
                let access = credential
                    .access(state, tx.as_mut(), *project, *capability)
                    .await
                    .map_err(EnvironmentError::Authorization)?;
                Ok(Permit(Some((state, access.credential))))
            }
            _ => Err(EnvironmentError::Forbidden),
        }
    }

    pub(super) async fn commit(
        &self,
        mut tx: Transaction<'_, Postgres>,
        env: &EnvironmentRecord,
    ) -> Result<(), EnvironmentError> {
        self.check(&mut tx, env).await?;
        tx.commit().await?;
        Ok(())
    }
}

pub(super) async fn manage<'a>(
    tx: &mut Transaction<'_, Postgres>,
    state: &'a AppState,
    credential: &MutationCredential<'_>,
    project: Uuid,
) -> Result<Permit<'a>, EnvironmentError> {
    let access = credential
        .access(state, tx.as_mut(), project, Capability::EnvironmentManage)
        .await
        .map_err(EnvironmentError::Authorization)?;
    Ok(Permit(Some((state, access.credential))))
}
