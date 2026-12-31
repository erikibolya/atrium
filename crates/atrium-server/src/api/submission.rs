//! Task and goal receipts share the transactional cache used by Studio and Capture.
//! A lookup can only acknowledge a prior submission. The caller still sends the
//! original DTO; keep free text, filenames and attachment bytes out of the cache.

use std::collections::BTreeSet;

use atrium_contracts::artifacts::ArtifactView;
use atrium_contracts::tasks::{GoalIntakeResponse, MAX_INTAKE_ATTACHMENTS, TaskView};
use atrium_contracts::validation::ValidationIssue;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::access::{Actor, MutationCredential};
use super::http::{
    conflict_error, database_error, json_response, lock_error, validation_failed_error,
};
use crate::AppState;
use crate::artifacts::{ARTIFACT_COLUMNS, VerifiedFiles, content_sha256, map_artifact_row};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::CreateTaskInput;
use crate::visual::repo::{self, IDEMPOTENCY_TTL, IdempotencyBegin};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operation {
    Tasks,
    Intake,
}

impl Operation {
    fn status(self) -> StatusCode {
        match self {
            Self::Tasks => StatusCode::OK,
            Self::Intake => StatusCode::CREATED,
        }
    }
}

pub(crate) enum Key {
    Absent,
    Submit(String),
    Lookup(String),
}

impl Key {
    pub(crate) fn parse(headers: &HeaderMap, lookup_only: bool) -> ApiResult<Self> {
        let invalid = || {
            validation_failed_error(vec![ValidationIssue::header(
                "/Idempotency-Key",
                "invalid_format",
                "Supply one Idempotency-Key of 1–200 visible ASCII characters without commas.",
            )])
        };
        let mut keys = headers
            .get_all(atrium_contracts::HEADER_IDEMPOTENCY_KEY)
            .iter();
        let Some(value) = keys.next() else {
            return if lookup_only {
                Err(invalid())
            } else {
                Ok(Self::Absent)
            };
        };
        let value = value.as_bytes();
        if keys.next().is_some()
            || !(1..=200).contains(&value.len())
            || !value.iter().all(|b| b.is_ascii_graphic() && *b != b',')
        {
            return Err(invalid());
        }
        let hash = content_sha256(value);
        Ok(if lookup_only {
            Self::Lookup(hash)
        } else {
            Self::Submit(hash)
        })
    }

    pub(crate) fn bind(
        self,
        operation: Operation,
        actor: &Actor<'_>,
        project: Uuid,
        body: &impl Serialize,
    ) -> ApiResult<Submission> {
        let suffix = match operation {
            Operation::Tasks => "tasks",
            Operation::Intake => "intake",
        };
        let request_hash = match self {
            Self::Absent => String::new(),
            _ => digest(body)?,
        };
        Ok(Submission {
            operation,
            key: self,
            actor_key: format!("account:{}", actor.account_id),
            route: format!("submission:{project}/{suffix}"),
            request_hash,
        })
    }
}

fn digest(value: &impl Serialize) -> ApiResult<String> {
    let bytes = serde_json::to_vec(value).map_err(|_| ApiError::internal_error())?;
    Ok(content_sha256(&bytes))
}

pub(crate) struct Submission {
    operation: Operation,
    key: Key,
    actor_key: String,
    route: String,
    request_hash: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    task: TaskView,
    artifact_ids: Vec<Uuid>,
    response_hash: String,
}

fn unavailable() -> ApiError {
    conflict_error("The original submission could not be verified. Check the board.")
}

/// Called only for new work under the project lock. Keep the selected definition
/// active through commit; historical receipts keep their original role even if
/// the roster has since changed. Match the worker's team-first role resolution.
pub(crate) async fn validate_new_role(
    tx: &mut Transaction<'_, Postgres>,
    input: &CreateTaskInput,
) -> ApiResult<()> {
    let Some(key) = input.role_key.as_deref().map(str::trim) else {
        return Ok(());
    };
    if key.is_empty() || atrium_core::roles::is_canonical_role_key(key) {
        return Ok(());
    }
    let team = match input.team_id {
        Some(id) => id,
        None => crate::teams::default_team_id_in_tx(tx, input.project_id).await?,
    };
    let role = sqlx::query(
        "SELECT id FROM roles WHERE project_id=$1 AND key=$2 AND status='active'
         AND (team_id=$3 OR team_id IS NULL)
         ORDER BY team_id IS NULL, created_at, id LIMIT 1 FOR SHARE NOWAIT",
    )
    .bind(input.project_id)
    .bind(key)
    .bind(team)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| lock_error(&error))?;
    if role.is_none() {
        return Err(validation_failed_error(vec![ValidationIssue::body(
            "/role_key",
            "invalid_reference",
            "Choose a role available to the target team.",
        )]));
    }
    Ok(())
}

impl Submission {
    /// Called under the project lock, before any task creation, staging or admission.
    pub(crate) async fn replay(
        &self,
        state: &AppState,
        tx: &mut Transaction<'_, Postgres>,
        actor: &Actor<'_>,
        credential: &MutationCredential<'_>,
        input: &CreateTaskInput,
    ) -> ApiResult<Option<Response>> {
        let begin = match &self.key {
            Key::Absent => return Ok(None),
            Key::Submit(key) => {
                repo::begin_idempotency_in_tx(
                    tx,
                    &self.actor_key,
                    &self.route,
                    key,
                    &self.request_hash,
                    input.now,
                )
                .await?
            }
            Key::Lookup(key) => repo::lookup_idempotency_in_tx(
                tx,
                &self.actor_key,
                &self.route,
                key,
                &self.request_hash,
                input.now,
            )
            .await?
            .ok_or_else(ApiError::not_found)?,
        };
        let (body, created_at) = match begin {
            IdempotencyBegin::New if matches!(self.key, Key::Submit(_)) => return Ok(None),
            IdempotencyBegin::Conflict => {
                return Err(ApiError::new(
                    ErrorCode::IdempotencyConflict,
                    "Idempotency key was reused with a different request payload.",
                ));
            }
            IdempotencyBegin::Replay {
                status,
                body,
                created_at,
            } if status == i32::from(self.operation.status().as_u16()) => (body, created_at),
            _ => return Err(unavailable()),
        };
        let receipt: Receipt = serde_json::from_value(body).map_err(|_| unavailable())?;
        let mut task = receipt.task;
        lock_original_tasks(tx, actor, input, &task).await?;
        let (artifacts, files) =
            verify_attachments(state, tx, &task, &receipt.artifact_ids).await?;
        task.title = input.title.trim().to_owned();
        task.description = input.description.clone().filter(|value| !value.is_empty());
        task.acceptance_criteria
            .clone_from(&input.acceptance_criteria);
        task.retry_guidance.clone_from(&input.retry_guidance);
        if digest(&(&task, &artifacts))? != receipt.response_hash {
            return Err(unavailable());
        }

        // A held task may already have been approved. Recheck today's grants,
        // without applying the creation-time approver rule to the current task.
        let mut checked = credential
            .check(state, tx.as_mut(), input.project_id, Capability::TaskWrite)
            .await?;
        if self.operation == Operation::Intake {
            checked = credential
                .check(state, tx.as_mut(), input.project_id, Capability::TaskQueue)
                .await?;
        }
        if checked - IDEMPOTENCY_TTL >= created_at || checked < created_at {
            return Err(ApiError::not_found());
        }
        if files.expired(checked) {
            return Err(unavailable());
        }
        let revision = Some(task.revision);
        let status = self.operation.status();
        let mut response = match self.operation {
            Operation::Tasks => json_response(status, &task, revision)?,
            Operation::Intake => {
                json_response(status, &GoalIntakeResponse { task, artifacts }, revision)?
            }
        };
        response.headers_mut().insert(
            "x-atrium-idempotent-replay",
            HeaderValue::from_static("true"),
        );
        Ok(Some(response))
    }

    pub(crate) async fn save(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        task: &TaskView,
        artifacts: &[ArtifactView],
        now: time::OffsetDateTime,
    ) -> ApiResult<()> {
        let key = match &self.key {
            Key::Absent => return Ok(()),
            Key::Submit(key) => key,
            Key::Lookup(_) => return Err(ApiError::internal_error()),
        };
        let mut receipt = Receipt {
            task: task.clone(),
            artifact_ids: artifacts.iter().map(|file| file.id.as_uuid()).collect(),
            response_hash: digest(&(task, artifacts))?,
        };
        receipt.task.title.clear();
        receipt.task.description = None;
        receipt.task.acceptance_criteria = None;
        receipt.task.retry_guidance = None;
        let value = serde_json::to_value(receipt).map_err(|_| ApiError::internal_error())?;
        repo::complete_idempotency_in_tx(
            tx,
            &self.actor_key,
            &self.route,
            key,
            i32::from(self.operation.status().as_u16()),
            &value,
        )
        .await?;
        // Reusing a key already prunes that row. Also collect old one-shot
        // keys in small batches without waiting on other projects' locks.
        sqlx::query(
            "DELETE FROM visual_idempotency_keys WHERE ctid IN (
                SELECT ctid FROM visual_idempotency_keys
                WHERE route LIKE 'submission:%' AND created_at <= $1
                ORDER BY created_at LIMIT 32 FOR UPDATE SKIP LOCKED
            )",
        )
        .bind(now - IDEMPOTENCY_TTL)
        .execute(tx.as_mut())
        .await
        .map_err(|e| database_error(&e))?;
        Ok(())
    }
}

/// Check the exact original links even after an edit removes them. Never
/// substitute text, links or another team's metadata from the current revision.
async fn lock_original_tasks(
    tx: &mut Transaction<'_, Postgres>,
    actor: &Actor<'_>,
    input: &CreateTaskInput,
    task: &TaskView,
) -> ApiResult<()> {
    let team = task.team_id.map(atrium_contracts::TeamId::as_uuid);
    if task.project_id.as_uuid() != input.project_id
        || task.created_by.map(atrium_contracts::AccountId::as_uuid) != Some(actor.account_id)
        || input.team_id.is_some() && input.team_id != team
    {
        return Err(ApiError::not_found());
    }
    actor.require_team(team)?;
    let mut ids = BTreeSet::from([task.id.as_uuid()]);
    ids.extend(task.parent_id.map(atrium_contracts::TaskId::as_uuid));
    ids.extend(task.depends_on_task_ids.iter().map(|id| id.as_uuid()));
    let rows = sqlx::query_scalar::<_, Uuid>(
        "SELECT t.id FROM tasks t JOIN teams team ON team.id=t.team_id AND team.project_id=t.project_id
         WHERE t.project_id=$1 AND t.id=ANY($2) AND t.deleted_at IS NULL AND team.archived_at IS NULL
           AND ($3::uuid[] IS NULL OR t.team_id=ANY($3))
           AND (t.id<>$4 OR (t.team_id=$5 AND t.created_by=$6))
         ORDER BY t.id FOR SHARE OF t, team NOWAIT",
    ).bind(input.project_id).bind(ids.iter().copied().collect::<Vec<_>>())
        .bind(actor.allowed_team_ids()).bind(task.id.as_uuid()).bind(team).bind(actor.account_id)
        .fetch_all(tx.as_mut()).await.map_err(|e| lock_error(&e))?;
    if rows.len() != ids.len() {
        return Err(ApiError::not_found());
    }
    Ok(())
}

async fn verify_attachments(
    state: &AppState,
    tx: &mut Transaction<'_, Postgres>,
    task: &TaskView,
    ids: &[Uuid],
) -> ApiResult<(Vec<ArtifactView>, VerifiedFiles)> {
    let mut files = VerifiedFiles::new(state.artifact_store());
    if ids.is_empty() {
        return Ok((Vec::new(), files));
    }
    if ids.len() > MAX_INTAKE_ATTACHMENTS {
        return Err(unavailable());
    }
    let sql = format!(
        "SELECT {ARTIFACT_COLUMNS} FROM artifacts WHERE project_id=$1 AND task_id=$2 AND id=ANY($3)
         AND uploaded_by=$4 AND source='upload' AND kind='intake_attachment' AND run_id IS NULL
         AND deleted_at IS NULL AND purged_at IS NULL ORDER BY array_position($3, id) FOR SHARE NOWAIT"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task.project_id.as_uuid())
        .bind(task.id.as_uuid())
        .bind(ids)
        .bind(task.created_by.map(atrium_contracts::AccountId::as_uuid))
        .fetch_all(tx.as_mut())
        .await
        .map_err(|e| lock_error(&e))?;
    if rows.len() != ids.len() {
        return Err(unavailable());
    }
    let mut artifacts = Vec::with_capacity(ids.len());
    for row in &rows {
        let file = map_artifact_row(row)?;
        files.include(&file);
        artifacts.push(file.base_view()?);
    }
    if files.expired(state.auth().now()) || !files.available().await? {
        return Err(unavailable());
    }
    Ok((artifacts, files))
}
