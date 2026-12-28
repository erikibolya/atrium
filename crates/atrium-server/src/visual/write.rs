//! Human uploads, links and task submissions share the original credential.
//! Check again after waiting for the project, admission, audit and file IO.

use axum::http::HeaderMap;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{Actor, MutationCredential, lock_and_authorize_project};
use crate::api::http::{conflict_error, database_error};
use crate::auth::RequestContext;
use crate::authz::Capability;
use crate::error::ApiResult;
use crate::queue::TaskRecord;

pub(super) struct CaptureWrite<'a> {
    pub state: &'a AppState,
    pub actor: &'a Actor<'a>,
    pub context: &'a RequestContext,
    pub project_id: Uuid,
    credential: MutationCredential<'a>,
}

impl<'a> CaptureWrite<'a> {
    pub fn new(
        state: &'a AppState,
        actor: &'a Actor<'a>,
        context: &'a RequestContext,
        project_id: Uuid,
        headers: &HeaderMap,
    ) -> ApiResult<Self> {
        Ok(Self {
            state,
            actor,
            context,
            project_id,
            credential: MutationCredential::new(actor.principal, headers)?,
        })
    }

    pub async fn begin(&self) -> ApiResult<Transaction<'static, Postgres>> {
        self.begin_for(Capability::CaptureWrite, &["capture:write"])
            .await
    }

    pub async fn begin_for(
        &self,
        capability: Capability,
        scopes: &[&str],
    ) -> ApiResult<Transaction<'static, Postgres>> {
        let mut tx = self
            .state
            .pool()
            .begin()
            .await
            .map_err(|e| database_error(&e))?;
        // Project before task, quota and shared content. Serializes first
        // attachments to different tasks and admissions with budget edits.
        lock_and_authorize_project(tx.as_mut(), self.actor, self.project_id, capability, scopes)
            .await?;
        Ok(tx)
    }

    pub async fn check(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        capability: Capability,
        submission: Option<&TaskRecord>,
        expires_at: Option<OffsetDateTime>,
    ) -> ApiResult<()> {
        let access = self
            .credential
            .access(self.state, tx.as_mut(), self.project_id, capability)
            .await?;
        if let Some(task) = submission {
            access.submission(task)?;
        }
        if expires_at.is_some_and(|end| end <= access.checked_at) {
            return Err(conflict_error(
                "Capture evidence expired. Refresh the capture before continuing.",
            ));
        }
        Ok(())
    }
}
