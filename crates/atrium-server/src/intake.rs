//! Unified "Talk to Aria" goal/task intake (`POST /api/v1/projects/{project_id}/intake`).
//!
//! Creates one task/goal from the composer message, stores optional base64 attachments as
//! task-linked artifacts and queues the task unless the author needs approval. The task,
//! attachments and admission share one transaction. When no explicit role/kind is chosen
//! the task is assigned to the canonical `orchestrator` role so the worker plans and splits it
//! into specialist child tasks.

use atrium_contracts::orchestrator::ORCHESTRATOR_ROLE_KEY;
use atrium_contracts::tasks::{
    GoalIntakeRequest, GoalIntakeResponse, IntakeAttachmentInput, MAX_INTAKE_ATTACHMENT_BYTES,
    MAX_INTAKE_ATTACHMENTS, MAX_INTAKE_TOTAL_ATTACHMENT_BYTES,
};
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::body::to_bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::de::DeserializeOwned;

use crate::AppState;
use crate::api::access::{
    MutationCredential, authorize_project, lock_and_authorize_project, require_project_actor,
};
use crate::api::http::{
    body_validation_failed, database_error, is_json_content_type, json_response, parse_path_uuid,
    payload_too_large_error, validate_body,
};
use crate::api::tasks::task_view;
use crate::artifacts::model::{ArtifactActor, IngestInput};
use crate::artifacts::service::{ArtifactService, PendingBlob, require_unexpired};
use crate::artifacts::storage::{StagedUpload, validate_filename};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::service::TaskWrite;
use crate::queue::{CreateTaskInput, QueueService, QueueTaskRequest, create_task_in_tx};

/// Maximum JSON body accepted by the intake endpoint (base64 overhead included).
const MAX_INTAKE_JSON_BODY_BYTES: usize = 16 * 1024 * 1024;
const DEFAULT_GOAL_ACCEPTANCE: &str =
    "Aria's child tasks together satisfy the original request and every requirement in it.";

/// Returns the intake router merged by [`crate::build_router`].
pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/projects/{project_id}/intake", post(create_intake))
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

async fn read_json_body_bounded<T: DeserializeOwned>(
    request: Request,
    max_bytes: usize,
) -> ApiResult<T> {
    if !is_json_content_type(request.headers()) {
        return Err(ApiError::new(
            ErrorCode::UnsupportedMediaType,
            "Content-Type must be application/json.",
        ));
    }
    let bytes = to_bytes(request.into_body(), max_bytes)
        .await
        .map_err(|_| payload_too_large_error(u64::try_from(max_bytes).unwrap_or(u64::MAX)))?;
    serde_json::from_slice::<T>(&bytes).map_err(|_| {
        let issue = ValidationIssue::body(
            "",
            "invalid_body",
            "Request body does not match the expected schema.",
        );
        ApiError::new(ErrorCode::MalformedRequest, "Malformed request.")
            .with_details(serde_json::json!({ "issues": [issue] }))
    })
}

struct DecodedAttachment {
    filename: String,
    bytes: Vec<u8>,
}

fn sanitize_attachment_filename(raw: &str, index: usize) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .trim()
        .trim_matches('.');
    let cleaned: String = base
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '"' | '<' | '>' | '|' | '?' | '*')
            {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let mut cleaned = cleaned.trim().trim_matches('.').to_owned();
    if cleaned.is_empty() {
        cleaned = format!("attachment-{}", index + 1);
    }
    if cleaned.chars().count() > 120 {
        cleaned = cleaned.chars().take(120).collect();
    }
    validate_filename(Some(&cleaned)).unwrap_or_else(|_| format!("attachment-{}.bin", index + 1))
}

fn decode_attachments(inputs: &[IntakeAttachmentInput]) -> ApiResult<Vec<DecodedAttachment>> {
    if inputs.len() > MAX_INTAKE_ATTACHMENTS {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/attachments",
            "too_long",
            "At most 5 attachments are allowed.",
        )]));
    }
    let mut total = 0usize;
    let mut decoded = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        let raw = STANDARD.decode(input.data_base64.trim()).map_err(|_| {
            body_validation_failed(vec![ValidationIssue::body(
                format!("/attachments/{index}/data_base64"),
                "invalid_format",
                "Attachment content must be valid base64.",
            )])
        })?;
        if raw.len() > MAX_INTAKE_ATTACHMENT_BYTES {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                format!("/attachments/{index}/data_base64"),
                "too_large",
                "Each attachment must be at most 5 MiB.",
            )]));
        }
        total = total.saturating_add(raw.len());
        if total > MAX_INTAKE_TOTAL_ATTACHMENT_BYTES {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/attachments",
                "too_large",
                "Attachments must total at most 10 MiB.",
            )]));
        }
        decoded.push(DecodedAttachment {
            filename: sanitize_attachment_filename(&input.filename, index),
            bytes: raw,
        });
    }
    Ok(decoded)
}

fn derive_title(message: &str) -> String {
    let first_line = message
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("New request");
    let collapsed = first_line.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= 160 {
        collapsed
    } else {
        let mut shortened: String = collapsed.chars().take(157).collect();
        shortened.push('…');
        shortened
    }
}

fn stage_attachments(
    state: &AppState,
    decoded: &[DecodedAttachment],
) -> ApiResult<Vec<StagedUpload>> {
    let store = state.artifact_store();
    let mut staged = Vec::with_capacity(decoded.len());
    for attachment in decoded {
        let mut upload = store.stage_upload().map_err(|error| {
            tracing::error!(
                error = %crate::audit::redact_log_message(&error.to_string()),
                "intake attachment staging failed"
            );
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Artifact storage is temporarily unavailable.",
            )
        })?;
        upload.append(&attachment.bytes).map_err(|error| {
            tracing::error!(
                error = %crate::audit::redact_log_message(&error.to_string()),
                "intake attachment staging failed"
            );
            ApiError::new(
                ErrorCode::DependencyUnavailable,
                "Artifact storage is temporarily unavailable.",
            )
        })?;
        staged.push(upload);
    }
    Ok(staged)
}

#[allow(clippy::too_many_lines)]
async fn create_intake(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path(project_id_raw): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_project_actor(&principal)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let project_id = parse_path_uuid(&project_id_raw)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskQueue,
        &["task:queue"],
    )
    .await?;
    let body: GoalIntakeRequest =
        read_json_body_bounded(request, MAX_INTAKE_JSON_BODY_BYTES).await?;
    validate_body(&body)?;
    let decoded = decode_attachments(&body.attachments)?;
    let staged = stage_attachments(&state, &decoded)?;

    let kind = body
        .kind
        .map_or(atrium_core::TaskKind::Implementation, Into::into);
    let requested_role = body
        .role_key
        .as_deref()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty());
    let role_key = match requested_role {
        Some(role) => Some(role),
        None if kind == atrium_core::TaskKind::Implementation => {
            Some(ORCHESTRATOR_ROLE_KEY.to_owned())
        }
        None => None,
    };
    let is_goal = role_key.as_deref() == Some(ORCHESTRATOR_ROLE_KEY)
        && kind == atrium_core::TaskKind::Implementation;
    let acceptance_criteria = body
        .acceptance_criteria
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| is_goal.then(|| DEFAULT_GOAL_ACCEPTANCE.to_owned()));
    let title = derive_title(&body.message);
    let description = body.message.trim().to_owned();

    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::TaskWrite,
        &["task:write"],
    )
    .await?;
    let now = state.auth().now();
    let task = create_task_in_tx(
        &mut tx,
        &CreateTaskInput {
            project_id,
            parent_id: None,
            team_id: None,
            required_capabilities: Vec::new(),
            title,
            description: Some(description),
            kind,
            priority: body.priority.unwrap_or(0),
            role_key,
            acceptance_criteria,
            retry_guidance: None,
            actor: actor.queue_actor(),
            now,
        },
    )
    .await
    .map_err(ApiError::from)?;
    let service = ArtifactService::new(state.pool().clone(), state.artifact_store().clone());
    let artifact_actor = ArtifactActor::User {
        account_id: actor.account_id,
        token_id: actor
            .principal
            .token_id
            .map(atrium_contracts::ids::PatId::as_uuid),
    };
    let mut artifacts = Vec::with_capacity(decoded.len());
    let mut blobs = Vec::with_capacity(decoded.len());
    let mut expires = None;
    for (attachment, upload) in decoded.iter().zip(staged) {
        let (view, blob) = service
            .stage_user_in_tx(
                &mut tx,
                upload,
                IngestInput {
                    project_id,
                    task_id: Some(task.id),
                    run_id: None,
                    filename: attachment.filename.clone(),
                    kind: Some("intake_attachment".to_owned()),
                    source: "upload".to_owned(),
                    retention_until: None,
                    actor: artifact_actor,
                },
                now,
                Some(&context),
                None,
            )
            .await?;
        if let Some(end) = view.retention_until {
            let end = crate::api::http::datetime_from_timestamp(end)?;
            expires = Some(expires.map_or(end, |current| std::cmp::min(current, end)));
        }
        artifacts.push(view.artifact);
        blobs.push(blob);
    }

    let write = if task.pending_approver_id.is_some() {
        TaskWrite::Recorded(Box::new(task), None)
    } else {
        let enqueue = QueueTaskRequest {
            task_id: task.id,
            expected_revision: Some(task.revision),
            payload: Some(serde_json::json!({})),
            priority: None,
            actor: actor.queue_actor(),
            now: state.auth().now(),
        };
        match QueueService::for_server(&state)
            .queue_locked_task(&mut tx, task, &enqueue)
            .await?
        {
            TaskWrite::Recorded(queued, expires) => {
                TaskWrite::Recorded(Box::new(queued.task), expires)
            }
            // This task has never been visible. A refusal must roll back
            // creation as well as dispatch so the same form can be retried.
            TaskWrite::Reconciled(error, _) => return Err(error.into()),
        }
    };
    let access = credential
        .access(&state, tx.as_mut(), project_id, Capability::TaskWrite)
        .await?;
    if let TaskWrite::Recorded(task, _) = &write {
        access.submission(task)?;
    }
    require_unexpired(expires, access.checked_at)?;
    let published = PendingBlob::publish_all(service.store(), blobs)?;
    let checked = credential
        .check(&state, tx.as_mut(), project_id, Capability::TaskQueue)
        .await?;
    require_unexpired(expires, checked)?;
    published.before_commit();
    let task = write.commit(tx, checked).await?;
    let response = GoalIntakeResponse {
        task: task_view(&task)?,
        artifacts,
    };
    json_response(StatusCode::CREATED, &response, Some(task.revision))
}
