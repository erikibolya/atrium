//! Human writes can wait for a study, a renderer, a budget or an audit row.
//! Keep the original credential and the earliest evidence expiry through the
//! final receipt write. A scan starts a separate transaction for each variant.

use axum::http::HeaderMap;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::artifacts::Inspection;
use super::model::StudyRecord;
use super::service::load_study;
use crate::AppState;
use crate::api::access::{Actor, MutationCredential, authorize_project, authorize_project_conn};
use crate::api::http::database_error;
use crate::auth::RequestContext;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult};

#[derive(Clone, Copy)]
pub(crate) enum StudyMutation {
    Edit,
    Comment,
    Decide,
    Rebuild,
}

impl StudyMutation {
    const fn policy(self) -> (Capability, &'static str) {
        match self {
            Self::Edit => (Capability::DesignWrite, "design:write"),
            Self::Comment => (Capability::CommentWrite, "design:write"),
            Self::Decide => (Capability::DesignDecide, "design:decide"),
            Self::Rebuild => (Capability::DesignRebuild, "design:write"),
        }
    }

    pub(crate) async fn authorize<'a>(
        self,
        state: &'a AppState,
        actor: &'a Actor<'a>,
        context: &'a RequestContext,
        project_id: Uuid,
        headers: &HeaderMap,
    ) -> ApiResult<DesignWrite<'a>> {
        let (capability, scope) = self.policy();
        authorize_project(state, actor, project_id, capability, &[scope]).await?;
        Ok(DesignWrite {
            state,
            actor,
            context,
            project_id,
            action: self,
            credential: MutationCredential::new(actor.principal, headers)?,
        })
    }
}

pub(crate) struct DesignWrite<'a> {
    pub state: &'a AppState,
    pub actor: &'a Actor<'a>,
    pub context: &'a RequestContext,
    pub project_id: Uuid,
    action: StudyMutation,
    credential: MutationCredential<'a>,
}

impl DesignWrite<'_> {
    /// Only a new implementation inherits the author's current approval policy.
    /// Replaying a handoff must preserve the original submission.
    pub(super) async fn check_submission(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: &crate::queue::TaskRecord,
    ) -> ApiResult<()> {
        self.credential
            .access(
                self.state,
                tx.as_mut(),
                self.project_id,
                self.action.policy().0,
            )
            .await?
            .submission(task)
    }

    pub(crate) async fn begin(
        &self,
    ) -> ApiResult<(Transaction<'static, Postgres>, Inspection<'_>)> {
        let tx = self
            .state
            .pool()
            .begin()
            .await
            .map_err(|error| database_error(&error))?;
        Ok((tx, Inspection::locked(Some(self.state.artifact_store()))))
    }

    pub(super) async fn study(
        &self,
        id: Uuid,
    ) -> ApiResult<(Transaction<'static, Postgres>, Inspection<'_>, StudyRecord)> {
        let (mut tx, inspection) = self.begin().await?;
        let study = self.lock_study(&mut tx, id).await?;
        Ok((tx, inspection, study))
    }

    /// Workers can hold the project first. Yield to a project writer instead
    /// of waiting in the opposite order. Decisions may fund a new task, so
    /// take the budget lock directly to avoid concurrent upgrades.
    pub(crate) async fn lock_study(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        id: Uuid,
    ) -> ApiResult<StudyRecord> {
        sqlx::query("SELECT id FROM design_studies WHERE id=$1 AND project_id=$2 FOR UPDATE")
            .bind(id)
            .bind(self.project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
            .ok_or_else(ApiError::not_found)?;
        let lock = match self.action {
            StudyMutation::Decide => {
                "SELECT id FROM projects WHERE id=$1 AND deleted_at IS NULL FOR NO KEY UPDATE NOWAIT"
            }
            _ => "SELECT id FROM projects WHERE id=$1 AND deleted_at IS NULL FOR SHARE NOWAIT",
        };
        sqlx::query(sqlx::AssertSqlSafe(lock))
            .bind(self.project_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(crate::queue::QueueError::from)?
            .ok_or_else(ApiError::not_found)?;
        // Membership and latest round both need a fresh statement after waiting.
        let (capability, scope) = self.action.policy();
        authorize_project_conn(
            tx.as_mut(),
            self.actor,
            self.project_id,
            capability,
            &[scope],
        )
        .await?;
        load_study(tx.as_mut(), self.project_id, id)
            .await?
            .ok_or_else(ApiError::not_found)
    }

    pub(crate) async fn commit(
        &self,
        mut tx: Transaction<'_, Postgres>,
        inspection: Inspection<'_>,
    ) -> ApiResult<()> {
        inspection.verify_files().await?;
        let now = self
            .credential
            .check(
                self.state,
                tx.as_mut(),
                self.project_id,
                self.action.policy().0,
            )
            .await?;
        inspection.ensure_current(now)?;
        tx.commit().await.map_err(|error| database_error(&error))
    }
}
