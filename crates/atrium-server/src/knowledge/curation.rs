//! Extended knowledge curation routes: edit, lifecycle, pin, supersede and version compare.
//!
//! Proposed knowledge never becomes Active through these routes; edits preserve the existing
//! human approval rule and each mutation writes an immutable history row, realtime event and
//! audit entry in one transaction.

#![allow(missing_docs, clippy::all, clippy::pedantic)]

use atrium_contracts::auth::PrincipalKind;
use atrium_contracts::knowledge::{
    KnowledgeCitation, KnowledgeDocumentView, KnowledgeScope as WireScope,
};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::response::Response;
use axum::routing::{get, patch, post};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{authorize_project, require_actor};
use crate::api::http::{
    body_validation_failed, database_error, parse_if_match, parse_path_uuid, parse_query_pairs,
    parse_query_uuid, read_json_body, read_json_body_or_default, reject_unknown_query,
    revision_conflict_error, single_query_value,
};
use crate::audit::{AuditActor, AuditOutcome};
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::knowledge::model::{
    DOCUMENT_COLUMNS, KnowledgeDocumentExtView, KnowledgeDocumentRecord, caps_metadata,
    map_document_row,
};
use crate::knowledge::service::{
    HistoryInsert, IdempotencyContext, KnowledgeRequestMeta, KnowledgeService, ListKnowledgeExtra,
    ListKnowledgeFilter, append_knowledge_event, insert_history, lock_project_for_write,
    record_audit_in_tx,
};
use crate::queue::QueueActor;
use atrium_core::knowledge::{
    DocumentStatus, KnowledgeCaps, KnowledgeDocumentDraft, KnowledgeScope as CoreScope,
    validate_document_fields,
};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EditKnowledgeRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "double_option_string")]
    pub summary: Option<Option<String>>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub citations: Option<Vec<KnowledgeCitation>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub scope: Option<WireScope>,
    #[serde(default, deserialize_with = "double_option_string")]
    pub role_key: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option_timestamp")]
    pub review_after: Option<Option<Timestamp>>,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SupersedeKnowledgeRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "double_option_string")]
    pub summary: Option<Option<String>>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub citations: Option<Vec<KnowledgeCitation>>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub scope: Option<WireScope>,
    #[serde(default, deserialize_with = "double_option_string")]
    pub role_key: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option_timestamp")]
    pub review_after: Option<Option<Timestamp>>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LifecycleActionRequest {
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct KnowledgeVersionCompareView {
    pub document_id: Uuid,
    pub project_id: Uuid,
    pub from: KnowledgeDocumentExtView,
    pub to: KnowledgeDocumentExtView,
    pub changes: Vec<KnowledgeFieldChangeView>,
    pub identical: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct KnowledgeFieldChangeView {
    pub field: String,
    pub before: Value,
    pub after: Value,
}

fn double_option_string<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

fn double_option_timestamp<'de, D>(deserializer: D) -> Result<Option<Option<Timestamp>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<Timestamp>::deserialize(deserializer)?))
}

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/knowledge/search",
            get(search_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}",
            patch(edit_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/archive",
            post(archive_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/restore",
            post(restore_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/disable",
            post(disable_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/enable",
            post(enable_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/pin",
            post(pin_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/unpin",
            post(unpin_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/supersede",
            post(supersede_knowledge),
        )
        .route(
            "/api/v1/projects/{project_id}/knowledge/{document_id}/compare",
            get(compare_knowledge_versions),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

async fn manager_view(
    state: &AppState,
    actor: &crate::api::access::Actor<'_>,
    project_id: Uuid,
) -> ApiResult<bool> {
    if crate::authz::AccessPolicy::is_global_admin(actor.global_role) {
        return Ok(true);
    }
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(actor.account_id)
    .fetch_optional(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(role.as_deref() == Some("manager"))
}

fn core_issue(error: &atrium_core::knowledge::KnowledgeError) -> ValidationIssue {
    ValidationIssue::body(error.path(), error.code(), error.message())
}

fn validate_tags(tags: &[String], issues: &mut Vec<ValidationIssue>) {
    if tags.len() > 32 {
        issues.push(ValidationIssue::body(
            "/tags",
            "too_long",
            "At most 32 tags are allowed.",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (index, tag) in tags.iter().enumerate() {
        let trimmed = tag.trim();
        if trimmed.is_empty()
            || trimmed.chars().count() > 40
            || trimmed.chars().any(char::is_control)
        {
            issues.push(ValidationIssue::body(
                format!("/tags/{index}"),
                "invalid_format",
                "Tags must be 1..=40 printable characters.",
            ));
        } else if !seen.insert(trimmed.to_lowercase()) {
            issues.push(ValidationIssue::body(
                format!("/tags/{index}"),
                "duplicate",
                "Tags must be unique.",
            ));
        }
    }
}

fn normalized_tags(tags: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for tag in tags {
        let trimmed = tag.trim().to_owned();
        if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
            out.push(trimmed);
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
async fn lock_document_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    document_id: Uuid,
) -> ApiResult<KnowledgeDocumentRecord> {
    let sql = format!(
        "SELECT {DOCUMENT_COLUMNS} FROM knowledge_documents \
         WHERE project_id = $1 AND id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(document_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let row = row.ok_or_else(ApiError::not_found)?;
    map_document_row(&row).map_err(crate::knowledge::handlers::map_service_error)
}

fn check_revision(
    record: &KnowledgeDocumentRecord,
    expected_revision: Option<u64>,
    if_match: Option<u64>,
) -> ApiResult<()> {
    if expected_revision.is_some_and(|value| value != record.revision)
        || if_match.is_some_and(|value| value != record.revision)
    {
        return Err(revision_conflict_error(record.revision));
    }
    Ok(())
}

fn validate_edit_content(
    record: &KnowledgeDocumentRecord,
    title: &str,
    summary: Option<&str>,
    body: &str,
    citations: &[atrium_core::knowledge::KnowledgeCitation],
    scope: CoreScope,
    role_key: Option<&str>,
) -> ApiResult<atrium_core::knowledge::ValidatedKnowledgeDocument> {
    let draft = KnowledgeDocumentDraft {
        stable_key: record.stable_key.clone(),
        scope,
        role_key: role_key.map(str::to_owned),
        title: title.to_owned(),
        summary: summary.map(str::to_owned),
        body: body.to_owned(),
        citations: citations.to_vec(),
    };
    validate_document_fields(&draft, &KnowledgeCaps::default())
        .map_err(|errors| body_validation_failed(errors.iter().map(core_issue).collect()))
}

#[allow(clippy::too_many_lines)]
async fn apply_document_edit_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    record: &KnowledgeDocumentRecord,
    account_id: Uuid,
    request: &EditKnowledgeRequest,
    if_match: Option<u64>,
    now: OffsetDateTime,
    request_meta: &KnowledgeRequestMeta,
) -> ApiResult<KnowledgeDocumentRecord> {
    check_revision(record, request.expected_revision, if_match)?;
    if !matches!(
        record.status,
        DocumentStatus::Proposed | DocumentStatus::Active
    ) {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Only proposed or active knowledge documents can be edited.",
        ));
    }
    let title = request.title.as_deref().unwrap_or(&record.title).to_owned();
    let summary = match &request.summary {
        Some(value) => value.clone(),
        None => record.summary.clone(),
    };
    let body = request.body.as_deref().unwrap_or(&record.body).to_owned();
    let citations = request.citations.clone().unwrap_or_else(|| {
        record
            .citations
            .iter()
            .cloned()
            .map(KnowledgeCitation::from)
            .collect()
    });
    let tags = normalized_tags(request.tags.as_deref().unwrap_or(record.tags.as_slice()));
    let mut issues = Vec::new();
    validate_tags(
        request.tags.as_deref().unwrap_or(record.tags.as_slice()),
        &mut issues,
    );
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let scope: CoreScope = request.scope.map(Into::into).unwrap_or(record.scope);
    let role_key = match &request.role_key {
        Some(value) => value.clone(),
        None => record.role_key.clone(),
    };
    let review_after = match request.review_after {
        Some(value) => value
            .map(crate::api::http::datetime_from_timestamp)
            .transpose()?,
        None => record.review_after,
    };
    let core_citations: Vec<atrium_core::knowledge::KnowledgeCitation> =
        citations.iter().cloned().map(Into::into).collect();
    let validated = validate_edit_content(
        record,
        &title,
        summary.as_deref(),
        &body,
        &core_citations,
        scope,
        role_key.as_deref(),
    )?;
    // Changing scope/role_key on an active keyed document must not collide with another active row.
    if record.status == DocumentStatus::Active
        && let Some(stable_key) = record.stable_key.as_deref()
    {
        let conflict: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM knowledge_documents \
             WHERE project_id = $1 AND status = 'active' AND stable_key = $2 \
               AND scope = $3 AND role_key IS NOT DISTINCT FROM $4 \
               AND team_id IS NOT DISTINCT FROM $6 AND id <> $5 LIMIT 1",
        )
        .bind(project_id)
        .bind(stable_key)
        .bind(validated.scope.as_str())
        .bind(validated.role_key.as_deref())
        .bind(record.id)
        .bind(record.team_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        if conflict.is_some() {
            return Err(ApiError::new(
                ErrorCode::Conflict,
                "Another active knowledge version already uses this scope/role.",
            ));
        }
    }
    let citations_json =
        serde_json::to_value(&validated.citations).map_err(|_| ApiError::internal_error())?;
    let tags_json = serde_json::to_value(&tags).map_err(|_| ApiError::internal_error())?;
    let content_bytes =
        i32::try_from(validated.content_bytes).map_err(|_| ApiError::internal_error())?;
    let new_revision = record
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    sqlx::query("SELECT set_config('atrium.knowledge_edit', 'on', true)")
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let updated_row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE knowledge_documents \
         SET title = $1, summary = $2, body = $3, citations = $4, content_bytes = $5, \
             content_hash = $6, caps = $7, scope = $8, role_key = $9, tags = $10, \
             review_after = $11, revision = $12, updated_by = $13, updated_at = $14 \
         WHERE id = $15 AND project_id = $16 AND revision = $17 \
         RETURNING {DOCUMENT_COLUMNS}"
    )))
    .bind(&validated.title)
    .bind(validated.summary.as_deref())
    .bind(&validated.body)
    .bind(Json(citations_json))
    .bind(content_bytes)
    .bind(&validated.content_hash)
    .bind(Json(caps_metadata()))
    .bind(validated.scope.as_str())
    .bind(validated.role_key.as_deref())
    .bind(Json(tags_json))
    .bind(review_after)
    .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
    .bind(account_id)
    .bind(now)
    .bind(record.id)
    .bind(project_id)
    .bind(i64::try_from(record.revision).map_err(|_| ApiError::internal_error())?)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(|| revision_conflict_error(record.revision))?;
    let updated =
        map_document_row(&updated_row).map_err(crate::knowledge::handlers::map_service_error)?;
    let mut fields = Vec::new();
    if request.title.is_some() {
        fields.push("title");
    }
    if request.summary.is_some() {
        fields.push("summary");
    }
    if request.body.is_some() {
        fields.push("body");
    }
    if request.citations.is_some() {
        fields.push("citations");
    }
    if request.tags.is_some() {
        fields.push("tags");
    }
    if request.scope.is_some() {
        fields.push("scope");
    }
    if request.role_key.is_some() {
        fields.push("role_key");
    }
    if request.review_after.is_some() {
        fields.push("review_after");
    }
    let (history_action, status_after) = match updated.status {
        DocumentStatus::Proposed => ("proposed", "proposed"),
        DocumentStatus::Active => ("curated", "active"),
        _ => return Err(ApiError::internal_error()),
    };
    insert_history(
        tx,
        HistoryInsert {
            document_id: updated.id,
            project_id,
            action: history_action,
            status_after,
            version: updated.version,
            actor_type: "user",
            actor_id: account_id.to_string(),
            actor_account_id: Some(account_id),
            provenance: json!({ "op": "edited", "fields": fields }),
            supersedes_id: updated.supersedes_id,
            superseded_by: None,
            note: None,
            now,
        },
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    append_knowledge_event(
        tx,
        "knowledge.edited",
        project_id,
        QueueActor::User(account_id),
        json!({
            "document_id": updated.id,
            "status": status_after,
            "version": updated.version,
            "fields": fields,
        }),
        updated.id,
        updated.revision,
        now,
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    record_audit_in_tx(
        tx,
        "knowledge.edited",
        AuditActor::user(account_id),
        AuditOutcome::Success,
        project_id,
        "knowledge_document",
        updated.id,
        json!({
            "document_id": updated.id,
            "status": status_after,
            "version": updated.version,
            "fields": fields,
            "revision": updated.revision,
        }),
        request_meta,
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    Ok(updated)
}

#[allow(clippy::too_many_lines)]
async fn edit_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let document_id = parse_path_uuid(&document_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgePropose,
        &["knowledge:propose"],
    )
    .await?;
    let can_approve = manager_view(&state, &actor, project_id).await?;
    let if_match = parse_if_match(request.headers())?;
    let body: EditKnowledgeRequest = read_json_body(request).await?;
    if principal.kind != PrincipalKind::Session {
        // Proposed edits by a PAT remain scoped to the token owner's proposals; active edits
        // require an interactive human curation session.
        let active: Option<String> = sqlx::query_scalar(
            "SELECT status FROM knowledge_documents WHERE project_id = $1 AND id = $2",
        )
        .bind(project_id)
        .bind(document_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
        if active.as_deref() == Some("active") {
            return Err(ApiError::new(
                ErrorCode::InsufficientScope,
                "Active knowledge edits require an interactive session.",
            ));
        }
    }
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_project_for_write(&mut tx, project_id)
        .await
        .map_err(crate::knowledge::handlers::map_service_error)?;
    let record = lock_document_in_tx(&mut tx, project_id, document_id).await?;
    actor.require_team(record.team_id)?;
    if record
        .stable_key
        .as_deref()
        .is_some_and(atrium_core::knowledge::is_goal_rule_key)
    {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "The original rule and its citations are immutable. Propose a new version for approval.",
        ));
    }
    if record.status == DocumentStatus::Active && !can_approve {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "Active knowledge edits require manager approval capability.",
        ));
    }
    if record.status == DocumentStatus::Proposed
        && record.created_by != Some(actor.account_id)
        && !can_approve
    {
        return Err(ApiError::new(
            ErrorCode::Forbidden,
            "You may only edit your own knowledge proposals.",
        ));
    }
    let now = state.auth().now();
    let request_meta = KnowledgeRequestMeta {
        request_id: Some(context.request_id),
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
    };
    let updated = apply_document_edit_in_tx(
        &mut tx,
        project_id,
        &record,
        actor.account_id,
        &body,
        if_match,
        now,
        &request_meta,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = updated
        .to_ext_view()
        .map_err(crate::knowledge::handlers::map_service_error)?;
    crate::knowledge::handlers::json_ok_with_etag(&view, Some(view.base.revision))
}

async fn lifecycle_action_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    document_id: Uuid,
    account_id: Uuid,
    action: &str,
    expected_revision: Option<u64>,
    if_match: Option<u64>,
    now: OffsetDateTime,
    request_meta: &KnowledgeRequestMeta,
) -> ApiResult<KnowledgeDocumentRecord> {
    lock_project_for_write(tx, project_id)
        .await
        .map_err(crate::knowledge::handlers::map_service_error)?;
    let record = lock_document_in_tx(tx, project_id, document_id).await?;
    check_revision(&record, expected_revision, if_match)?;
    let new_revision = record
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    let mut history_op = true;
    let mut event_action = "knowledge.updated";
    let updated_row = match action {
        "archive" => {
            if record.archived_at.is_some() {
                return Ok(record);
            }
            event_action = "knowledge.archived";
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents SET archived_at = $3, revision = $4, \
                 updated_by = $5, updated_at = $3 WHERE project_id = $1 AND id = $2 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(project_id)
            .bind(document_id)
            .bind(now)
            .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
            .bind(account_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        }
        "restore" => {
            if record.archived_at.is_none() {
                return Ok(record);
            }
            event_action = "knowledge.restored";
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents SET archived_at = NULL, revision = $3, \
                 updated_by = $4, updated_at = $5 WHERE project_id = $1 AND id = $2 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(project_id)
            .bind(document_id)
            .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
            .bind(account_id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        }
        "disable" => {
            if record.disabled_at.is_some() {
                return Ok(record);
            }
            event_action = "knowledge.disabled";
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents SET disabled_at = $3, revision = $4, \
                 updated_by = $5, updated_at = $3 WHERE project_id = $1 AND id = $2 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(project_id)
            .bind(document_id)
            .bind(now)
            .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
            .bind(account_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        }
        "enable" => {
            if record.disabled_at.is_none() {
                return Ok(record);
            }
            event_action = "knowledge.enabled";
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents SET disabled_at = NULL, revision = $3, \
                 updated_by = $4, updated_at = $5 WHERE project_id = $1 AND id = $2 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(project_id)
            .bind(document_id)
            .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
            .bind(account_id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        }
        "pin" => {
            if record.pinned {
                return Ok(record);
            }
            history_op = false;
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents SET pinned = true, revision = $3, \
                 updated_by = $4, updated_at = $5 WHERE project_id = $1 AND id = $2 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(project_id)
            .bind(document_id)
            .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
            .bind(account_id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        }
        "unpin" => {
            if !record.pinned {
                return Ok(record);
            }
            history_op = false;
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE knowledge_documents SET pinned = false, revision = $3, \
                 updated_by = $4, updated_at = $5 WHERE project_id = $1 AND id = $2 \
                 RETURNING {DOCUMENT_COLUMNS}"
            )))
            .bind(project_id)
            .bind(document_id)
            .bind(i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?)
            .bind(account_id)
            .bind(now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?
        }
        _ => return Err(ApiError::not_found()),
    };
    let updated =
        map_document_row(&updated_row).map_err(crate::knowledge::handlers::map_service_error)?;
    if matches!(action, "enable" | "restore") {
        super::provider::check_rule_capacity(tx, &updated)
            .await
            .map_err(crate::knowledge::handlers::map_service_error)?;
    }
    if history_op {
        let status_after = match updated.status {
            DocumentStatus::Proposed => "proposed",
            DocumentStatus::Active => "active",
            DocumentStatus::Superseded => "superseded",
            DocumentStatus::Rejected => "rejected",
        };
        let history_action = if updated.status == DocumentStatus::Proposed {
            "proposed"
        } else {
            "curated"
        };
        insert_history(
            tx,
            HistoryInsert {
                document_id: updated.id,
                project_id,
                action: history_action,
                status_after,
                version: updated.version,
                actor_type: "user",
                actor_id: account_id.to_string(),
                actor_account_id: Some(account_id),
                provenance: json!({ "op": action, "revision": updated.revision }),
                supersedes_id: updated.supersedes_id,
                superseded_by: None,
                note: None,
                now,
            },
        )
        .await
        .map_err(crate::knowledge::handlers::map_service_error)?;
    }
    append_knowledge_event(
        tx,
        event_action,
        project_id,
        QueueActor::User(account_id),
        json!({ "document_id": updated.id, "op": action, "revision": updated.revision }),
        updated.id,
        updated.revision,
        now,
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    record_audit_in_tx(
        tx,
        &format!("knowledge.{action}"),
        AuditActor::user(account_id),
        AuditOutcome::Success,
        project_id,
        "knowledge_document",
        updated.id,
        json!({ "document_id": updated.id, "op": action, "revision": updated.revision }),
        request_meta,
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    Ok(updated)
}

async fn lifecycle_handler(
    state: &AppState,
    principal: &Principal,
    context: &RequestContext,
    project_id: &str,
    document_id: &str,
    request: Request,
    action: &str,
) -> ApiResult<Response> {
    let actor = require_actor(principal)?;
    if principal.kind != PrincipalKind::Session {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Knowledge curation requires an interactive session.",
        ));
    }
    let project_id = parse_path_uuid(project_id)?;
    let document_id = parse_path_uuid(document_id)?;
    authorize_project(
        state,
        &actor,
        project_id,
        Capability::KnowledgeApprove,
        &["ops:admin"],
    )
    .await?;
    let if_match = parse_if_match(request.headers())?;
    let body: LifecycleActionRequest = read_json_body_or_default(request).await?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    let now = state.auth().now();
    let request_meta = KnowledgeRequestMeta {
        request_id: Some(context.request_id),
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
    };
    let updated = lifecycle_action_in_tx(
        &mut tx,
        project_id,
        document_id,
        actor.account_id,
        action,
        body.expected_revision,
        if_match,
        now,
        &request_meta,
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = updated
        .to_ext_view()
        .map_err(crate::knowledge::handlers::map_service_error)?;
    crate::knowledge::handlers::json_ok_with_etag(&view, Some(view.base.revision))
}

async fn archive_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    lifecycle_handler(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        "archive",
    )
    .await
}

async fn restore_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    lifecycle_handler(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        "restore",
    )
    .await
}

async fn disable_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    lifecycle_handler(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        "disable",
    )
    .await
}

async fn enable_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    lifecycle_handler(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        "enable",
    )
    .await
}

async fn pin_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    lifecycle_handler(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        "pin",
    )
    .await
}

async fn unpin_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    lifecycle_handler(
        &state,
        &principal,
        &context,
        &project_id,
        &document_id,
        request,
        "unpin",
    )
    .await
}

#[allow(clippy::too_many_lines)]
async fn supersede_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    context: RequestContext,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    if principal.kind != PrincipalKind::Session {
        return Err(ApiError::new(
            ErrorCode::InsufficientScope,
            "Knowledge curation requires an interactive session.",
        ));
    }
    let project_id = parse_path_uuid(&project_id)?;
    let document_id = parse_path_uuid(&document_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgeApprove,
        &["ops:admin"],
    )
    .await?;
    let body: SupersedeKnowledgeRequest = read_json_body(request).await?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_project_for_write(&mut tx, project_id)
        .await
        .map_err(crate::knowledge::handlers::map_service_error)?;
    let record = lock_document_in_tx(&mut tx, project_id, document_id).await?;
    if !matches!(
        record.status,
        DocumentStatus::Active | DocumentStatus::Proposed
    ) {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Only active or proposed knowledge documents can be superseded.",
        ));
    }
    let mut issues = Vec::new();
    let tags_owned = body.tags.clone().unwrap_or_else(|| record.tags.clone());
    validate_tags(&tags_owned, &mut issues);
    if let Some(note) = body.note.as_deref()
        && note.chars().count() > 1000
    {
        issues.push(ValidationIssue::body(
            "/note",
            "too_long",
            "Must be at most 1000 characters.",
        ));
    }
    if let Some(title) = body.title.as_deref()
        && title.trim().is_empty()
    {
        issues.push(ValidationIssue::body(
            "/title",
            "required",
            "Must not be blank.",
        ));
    }
    if let Some(body_text) = body.body.as_deref()
        && body_text.trim().is_empty()
    {
        issues.push(ValidationIssue::body(
            "/body",
            "required",
            "Must not be blank.",
        ));
    }
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let title = body.title.clone().unwrap_or_else(|| record.title.clone());
    let summary = match &body.summary {
        Some(value) => value.clone(),
        None => record.summary.clone(),
    };
    let body_text = body.body.clone().unwrap_or_else(|| record.body.clone());
    let citations = body.citations.clone().unwrap_or_else(|| {
        record
            .citations
            .iter()
            .cloned()
            .map(KnowledgeCitation::from)
            .collect()
    });
    let scope: CoreScope = body.scope.map(Into::into).unwrap_or(record.scope);
    let role_key = match &body.role_key {
        Some(value) => value.clone(),
        None => record.role_key.clone(),
    };
    if record
        .stable_key
        .as_deref()
        .is_some_and(atrium_core::knowledge::is_goal_rule_key)
        && (scope != record.scope
            || title != record.title
            || role_key != record.role_key
            || body.citations.is_some()
            || body_text.len() > 1200
            || summary.is_some())
    {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Keep the original rule's scope, citations and 1200-byte action limit.",
        ));
    }
    let stable_key = record.stable_key.clone().unwrap_or_else(|| {
        let short: String = record.id.simple().to_string().chars().take(12).collect();
        format!("doc-{short}")
    });
    let review_after = match body.review_after {
        Some(value) => value
            .map(crate::api::http::datetime_from_timestamp)
            .transpose()?,
        None => record.review_after,
    };
    let core_citations: Vec<atrium_core::knowledge::KnowledgeCitation> =
        citations.iter().cloned().map(Into::into).collect();
    let draft = KnowledgeDocumentDraft {
        stable_key: Some(stable_key.clone()),
        scope,
        role_key: role_key.clone(),
        title: title.clone(),
        summary: summary.clone(),
        body: body_text.clone(),
        citations: core_citations,
    };
    let validated = validate_document_fields(&draft, &KnowledgeCaps::default())
        .map_err(|errors| body_validation_failed(errors.iter().map(core_issue).collect()))?;
    let citations_json =
        serde_json::to_value(&validated.citations).map_err(|_| ApiError::internal_error())?;
    let tags = normalized_tags(&tags_owned);
    let tags_json = serde_json::to_value(&tags).map_err(|_| ApiError::internal_error())?;
    let now = state.auth().now();
    let new_id = Uuid::now_v7();
    let content_bytes =
        i32::try_from(validated.content_bytes).map_err(|_| ApiError::internal_error())?;
    let version = record.version.saturating_add(1);
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO knowledge_documents ( \
            id, project_id, stable_key, scope, role_key, team_id, status, origin, title, summary, \
            body, citations, content_bytes, content_hash, caps, version, supersedes_id, \
            created_by, revision, tags, review_after, updated_by, created_at, updated_at \
         ) VALUES ( \
            $1, $2, $3, $4, $5, $19, 'proposed', 'proposal', $6, $7, $8, $9, $10, $11, $12, $13, \
            $14, $15, 1, $16, $17, $15, $18, $18 \
         ) RETURNING {DOCUMENT_COLUMNS}"
    )))
    .bind(new_id)
    .bind(project_id)
    .bind(&stable_key)
    .bind(validated.scope.as_str())
    .bind(validated.role_key.as_deref())
    .bind(&validated.title)
    .bind(validated.summary.as_deref())
    .bind(&validated.body)
    .bind(Json(citations_json))
    .bind(content_bytes)
    .bind(&validated.content_hash)
    .bind(Json(caps_metadata()))
    .bind(i32::try_from(version).map_err(|_| ApiError::internal_error())?)
    .bind(record.id)
    .bind(actor.account_id)
    .bind(Json(tags_json))
    .bind(review_after)
    .bind(now)
    .bind(record.team_id)
    .fetch_one(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let created = map_document_row(&row).map_err(crate::knowledge::handlers::map_service_error)?;
    let note = body
        .note
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            let redacted = crate::audit::redact_log_message(value);
            atrium_core::redaction::bound_text(&redacted, 1000)
        });
    insert_history(
        &mut tx,
        HistoryInsert {
            document_id: new_id,
            project_id,
            action: "proposed",
            status_after: "proposed",
            version,
            actor_type: "user",
            actor_id: actor.account_id.to_string(),
            actor_account_id: Some(actor.account_id),
            provenance: json!({
                "path": "supersede_requested",
                "target_document_id": record.id,
                "target_version": record.version,
            }),
            supersedes_id: Some(record.id),
            superseded_by: None,
            note: note.clone(),
            now,
        },
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    let request_meta = KnowledgeRequestMeta {
        request_id: Some(context.request_id),
        ip_address: context.ip_address.clone(),
        user_agent: context.user_agent.clone(),
    };
    append_knowledge_event(
        &mut tx,
        "knowledge.supersede_requested",
        project_id,
        QueueActor::User(actor.account_id),
        json!({
            "document_id": new_id,
            "target_document_id": record.id,
            "stable_key": stable_key,
            "version": version,
        }),
        new_id,
        created.revision,
        now,
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    record_audit_in_tx(
        &mut tx,
        "knowledge.supersede_requested",
        AuditActor::user(actor.account_id),
        AuditOutcome::Success,
        project_id,
        "knowledge_document",
        new_id,
        json!({
            "document_id": new_id,
            "target_document_id": record.id,
            "stable_key": stable_key,
            "version": version,
        }),
        &request_meta,
    )
    .await
    .map_err(crate::knowledge::handlers::map_service_error)?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    let view = created
        .to_ext_view()
        .map_err(crate::knowledge::handlers::map_service_error)?;
    crate::knowledge::handlers::json_ok_with_etag(&view, Some(view.base.revision))
}

async fn compare_knowledge_versions(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, document_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let document_id = parse_path_uuid(&document_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::KnowledgeRead,
        &["knowledge:read"],
    )
    .await?;
    let can_approve = manager_view(&state, &actor, project_id).await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["from", "to"])?;
    let from_param = parse_query_uuid(&params, "from")?;
    let to_param = parse_query_uuid(&params, "to")?;
    let to_id = to_param.unwrap_or(document_id);
    let service = KnowledgeService::new(state.pool().clone());
    let to_record = service
        .get(project_id, to_id, actor.account_id, can_approve)
        .await
        .map_err(crate::knowledge::handlers::map_service_error)?;
    let from_id = if let Some(from_id) = from_param {
        from_id
    } else if let Some(previous) = to_record.supersedes_id {
        previous
    } else if let Some(stable_key) = to_record.stable_key.as_deref() {
        let row = sqlx::query(
            "SELECT id FROM knowledge_documents \
             WHERE project_id = $1 AND stable_key = $2 AND scope = $3 \
               AND role_key IS NOT DISTINCT FROM $4 AND team_id IS NOT DISTINCT FROM $6 \
               AND id <> $5 \
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(project_id)
        .bind(stable_key)
        .bind(to_record.scope.as_str())
        .bind(to_record.role_key.as_deref())
        .bind(to_record.id)
        .bind(to_record.team_id)
        .fetch_optional(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
        match row {
            Some(row) => row
                .try_get::<Uuid, _>("id")
                .map_err(|_| ApiError::internal_error())?,
            None => to_record.id,
        }
    } else {
        to_record.id
    };
    let from_record = if from_id == to_record.id {
        to_record.clone()
    } else {
        service
            .get(project_id, from_id, actor.account_id, can_approve)
            .await
            .map_err(crate::knowledge::handlers::map_service_error)?
    };
    let from_view = from_record
        .to_ext_view()
        .map_err(crate::knowledge::handlers::map_service_error)?;
    let to_view = to_record
        .to_ext_view()
        .map_err(crate::knowledge::handlers::map_service_error)?;
    let mut changes = Vec::new();
    let mut push_change = |field: &str, before: Value, after: Value| {
        if before != after {
            changes.push(KnowledgeFieldChangeView {
                field: field.to_owned(),
                before,
                after,
            });
        }
    };
    push_change("title", json!(from_record.title), json!(to_record.title));
    push_change(
        "summary",
        json!(from_record.summary),
        json!(to_record.summary),
    );
    push_change("body", json!(from_record.body), json!(to_record.body));
    push_change(
        "scope",
        json!(WireScope::from(from_record.scope)),
        json!(WireScope::from(to_record.scope)),
    );
    push_change(
        "role_key",
        json!(from_record.role_key),
        json!(to_record.role_key),
    );
    push_change(
        "status",
        json!(from_record.status.as_str()),
        json!(to_record.status.as_str()),
    );
    push_change("tags", json!(from_record.tags), json!(to_record.tags));
    push_change(
        "citations",
        serde_json::to_value(
            from_record
                .citations
                .iter()
                .cloned()
                .map(atrium_contracts::knowledge::KnowledgeCitation::from)
                .collect::<Vec<_>>(),
        )
        .map_err(|_| ApiError::internal_error())?,
        serde_json::to_value(
            to_record
                .citations
                .iter()
                .cloned()
                .map(atrium_contracts::knowledge::KnowledgeCitation::from)
                .collect::<Vec<_>>(),
        )
        .map_err(|_| ApiError::internal_error())?,
    );
    let view = KnowledgeVersionCompareView {
        document_id: to_record.id,
        project_id,
        from: from_view,
        to: to_view,
        identical: changes.is_empty(),
        changes,
    };
    crate::knowledge::handlers::json_ok_with_etag(&view, None)
}

async fn search_knowledge(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    // Delegate to the standard list handler by rewriting to the list query parser; search uses
    // the same filters plus `q`/`query`.
    crate::knowledge::handlers::list_knowledge_public(&state, &principal, &project_id, request)
        .await
}

/// Parses curation list filters from query parameters for the list/search handlers.
pub(crate) fn parse_extra_filters(
    params: &std::collections::BTreeMap<String, Vec<String>>,
) -> ApiResult<ListKnowledgeExtra> {
    let query = single_query_value(params, "q")?
        .or(single_query_value(params, "query")?)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if let Some(query) = query.as_deref()
        && query.chars().count() > 200
    {
        return Err(crate::api::http::invalid_query_value(
            "q",
            "Search query must be at most 200 characters.",
        ));
    }
    let pinned = match single_query_value(params, "pinned")? {
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => {
            return Err(crate::api::http::invalid_query_value(
                "pinned",
                "Pinned must be true or false.",
            ));
        }
        None => None,
    };
    let review_after = single_query_value(params, "review_after")?
        .map(|raw| {
            Timestamp::parse(raw.trim())
                .map_err(|_| {
                    crate::api::http::invalid_query_value(
                        "review_after",
                        "Must be an RFC 3339 UTC millisecond timestamp.",
                    )
                })
                .and_then(|value| crate::api::http::datetime_from_timestamp(value))
        })
        .transpose()?;
    let include_archived = match single_query_value(params, "include_archived")? {
        Some("true") => true,
        Some("false") | None => false,
        Some(_) => {
            return Err(crate::api::http::invalid_query_value(
                "include_archived",
                "include_archived must be true or false.",
            ));
        }
    };
    Ok(ListKnowledgeExtra {
        allowed_team_ids: None,
        query,
        pinned,
        review_after,
        include_archived,
    })
}

/// Shared helper unused placeholder re-export to keep imports tidy.
#[allow(dead_code)]
fn _keep_imports(
    _: Option<IdempotencyContext>,
    _: Option<&KnowledgeDocumentView>,
    _: Option<&ListKnowledgeFilter>,
) {
}
