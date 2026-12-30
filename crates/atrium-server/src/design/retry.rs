//! A retry changes an existing job, so the job's creation key cannot identify
//! this action. Cache a receipt for the exact account, route and preconditions.
use crate::api::access::{Actor, authorize_project_conn};
use crate::api::http::{check_expected_revision, conflict_error};
use crate::artifacts::content_sha256;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::visual::repo::{IdempotencyBegin, begin_idempotency_in_tx, complete_idempotency_in_tx};
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;

use super::generation::GenerationJobRecord;
use super::model::{RenderJobRecord, StudyRecord};
use atrium_core::design::{DesignGenerationJobState, DesignRenderJobState};

pub(super) struct RetryRequest {
    pub expected_revision: Option<u64>,
    pub if_match: Option<u64>,
    pub key: Option<String>,
}

pub(super) struct Receipt {
    account: String,
    route: String,
    key: String,
}

pub(super) enum Action {
    Replay,
    Submit(Option<Receipt>),
}

#[derive(Clone, Copy)]
pub(super) enum Job<'a> {
    Generation(&'a GenerationJobRecord),
    Render(&'a RenderJobRecord),
}

/// Write access can recover the original acknowledgement. A later snapshot
/// needs a fresh read grant, including for a legacy receipt of unknown age. A
/// claim changes the job from queued to running without a study revision bump.
pub(super) async fn authorize_replay(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    study: &StudyRecord,
    job: Job<'_>,
    acknowledged_revision: Option<u64>,
) -> ApiResult<()> {
    let queued = match job {
        Job::Generation(job) => job.state == DesignGenerationJobState::Queued,
        Job::Render(job) => job.state == DesignRenderJobState::Queued,
    };
    if !queued || acknowledged_revision != Some(study.revision) {
        authorize_project_conn(
            tx.as_mut(),
            actor,
            study.project_id,
            Capability::DesignRead,
            &["design:read"],
        )
        .await?;
    }
    Ok(())
}

impl RetryRequest {
    /// Call after locking and authorizing the study and locking the requested job.
    /// A replay of a changed resource also needs read access.
    pub(super) async fn begin(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        actor: &Actor<'_>,
        study: &StudyRecord,
        job: Job<'_>,
        now: OffsetDateTime,
    ) -> ApiResult<Action> {
        let Some(key) = &self.key else {
            check_expected_revision(self.expected_revision, self.if_match, study.revision)?;
            return Ok(Action::Submit(None));
        };
        let (kind, id) = match job {
            Job::Generation(job) => ("generations", job.id),
            Job::Render(job) => ("renders", job.id),
        };
        let receipt = Receipt {
            account: format!("account:{}", actor.account_id),
            route: format!(
                "/api/v1/projects/{}/design/studies/{}/{kind}/{id}/retry",
                study.project_id, study.id
            ),
            key: content_sha256(key.as_bytes()),
        };
        let fingerprint = content_sha256(
            json!([self.expected_revision, self.if_match])
                .to_string()
                .as_bytes(),
        );
        match begin_idempotency_in_tx(
            tx,
            &receipt.account,
            &receipt.route,
            &receipt.key,
            &fingerprint,
            now,
        )
        .await?
        {
            IdempotencyBegin::New => {
                check_expected_revision(self.expected_revision, self.if_match, study.revision)?;
                Ok(Action::Submit(Some(receipt)))
            }
            IdempotencyBegin::Conflict => Err(ApiError::new(
                ErrorCode::IdempotencyConflict,
                "The retry key was already used with different revision requirements.",
            )),
            IdempotencyBegin::Replay {
                status: 200, body, ..
            } => {
                authorize_replay(tx, actor, study, job, body["revision"].as_u64()).await?;
                Ok(Action::Replay)
            }
            IdempotencyBegin::Replay { .. } => {
                Err(conflict_error("This job can no longer be retried."))
            }
        }
    }
}

/// A failed validation that commits a corrected job state also needs to
/// close its receipt. Other errors roll back the entire transaction.
pub(super) async fn complete(
    tx: &mut Transaction<'_, Postgres>,
    receipt: Option<Receipt>,
    revision: Option<u64>,
) -> ApiResult<()> {
    let Some(receipt) = receipt else {
        return Ok(());
    };
    complete_idempotency_in_tx(
        tx,
        &receipt.account,
        &receipt.route,
        &receipt.key,
        if revision.is_some() { 200 } else { 409 },
        &json!({"revision":revision}),
    )
    .await
}
