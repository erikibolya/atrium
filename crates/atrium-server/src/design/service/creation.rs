//! Reuse the visual store's 24-hour key lifetime. Keep only the resource pointer:
//! Brief text and screenshot notes must not be copied into an idempotency cache.
use super::{StudyOutcome, load_study, study_view};
use crate::api::access::{Actor, authorize_project_conn, lock_and_authorize_project};
use crate::artifacts::content_sha256;
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::visual::repo::{IdempotencyBegin, begin_idempotency_in_tx, complete_idempotency_in_tx};
use serde::Serialize;
use serde_json::json;
use sqlx::{Postgres, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

pub(super) async fn authorize(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    project_id: Uuid,
) -> ApiResult<()> {
    lock_and_authorize_project(
        tx.as_mut(),
        actor,
        project_id,
        Capability::DesignWrite,
        &["design:write"],
    )
    .await?;
    Ok(())
}

pub(super) struct CreationKey {
    account: String,
    route: String,
    key: String,
    fingerprint: String,
}

impl CreationKey {
    pub(super) fn new(
        actor: &Actor<'_>,
        project: Uuid,
        brief: Option<Uuid>,
        request: &impl Serialize,
        key: Option<&str>,
    ) -> ApiResult<Option<Self>> {
        let Some(key) = key else { return Ok(None) };
        let route = match brief {
            Some(id) => format!("/api/v1/projects/{project}/briefs/{id}/design-studies"),
            None => format!("/api/v1/projects/{project}/design/studies"),
        };
        let body = serde_json::to_vec(request).map_err(|_| ApiError::internal_error())?;
        Ok(Some(Self {
            account: format!("account:{}", actor.account_id),
            route,
            // Studio accepts 300 bytes; the shared cache allows at most 200.
            key: content_sha256(key.as_bytes()),
            fingerprint: content_sha256(&body),
        }))
    }

    pub(super) async fn begin(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        actor: &Actor<'_>,
        project_id: Uuid,
        inspection: &mut super::Inspection<'_>,
        now: OffsetDateTime,
    ) -> ApiResult<Option<StudyOutcome>> {
        let body = match begin_idempotency_in_tx(
            tx,
            &self.account,
            &self.route,
            &self.key,
            &self.fingerprint,
            now,
        )
        .await?
        {
            IdempotencyBegin::New => return Ok(None),
            IdempotencyBegin::Conflict => {
                return Err(ApiError::new(
                    ErrorCode::IdempotencyConflict,
                    "The idempotency key was already used for a different study request.",
                ));
            }
            IdempotencyBegin::Replay { body, .. } => body,
        };
        let id = body["study_id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or_else(ApiError::internal_error)?;
        let study = load_study(tx.as_mut(), project_id, id)
            .await?
            .filter(|s| s.created_by == actor.account_id)
            .ok_or_else(ApiError::not_found)?;
        // A write-only token may recover its original receipt, but must not be
        // able to read subsequent edits by replaying the creation request.
        if body["revision"].as_u64() != Some(study.revision) {
            authorize_project_conn(
                tx.as_mut(),
                actor,
                project_id,
                Capability::DesignRead,
                &["design:read"],
            )
            .await?;
        }
        crate::design::generation::check_capture_available(tx, &study, inspection, now).await?;
        Ok(Some(StudyOutcome {
            study: study_view(&study)?,
            revision: study.revision,
        }))
    }

    pub(super) async fn complete(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        id: Uuid,
        revision: u64,
    ) -> ApiResult<()> {
        complete_idempotency_in_tx(
            tx,
            &self.account,
            &self.route,
            &self.key,
            200,
            &json!({"study_id":id, "revision":revision}),
        )
        .await
    }
}
