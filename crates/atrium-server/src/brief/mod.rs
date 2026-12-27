//! Atrium Brief server module: PostgreSQL repository, optimistic revisions, conversion
//! preview/commit (Backlog tasks/goals via existing queue rules), archive and revision restore.
//!
//! Routes (all under `/api/v1/projects/{project_id}/briefs`):
//! - `GET/POST /` — list/create briefs
//! - `GET/PATCH /{brief_id}` — open/update with `If-Match`/`expected_revision` `409` conflict
//! - `POST /{brief_id}/archive` — soft archive
//! - `GET /{brief_id}/revisions`, `POST /{brief_id}/revisions/{revision}/restore`
//! - `POST /{brief_id}/convert/preview` (no writes), `POST /{brief_id}/convert/commit`
//! - link/review routes are mounted by [`crate::brief_links`] under the same brief prefix.
#![allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names
)]

use std::collections::{BTreeMap, BTreeSet};

mod index;

use atrium_contracts::brief::{
    ArchiveBriefRequest, BriefContentView, BriefDocumentView, BriefEdgeView, BriefGraphView,
    BriefListQuery, BriefNodeLinkView, BriefNodeView, BriefPage, BriefRevisionPage,
    BriefRevisionView, BriefSketchView, BriefStatus, ConversionCommitRequest,
    ConversionCommitResponse, ConversionDraftView, ConversionPreviewRequest,
    ConversionPreviewResponse, CreateBriefRequest, RestoreBriefRevisionRequest, UpdateBriefRequest,
    brief_events,
};
use atrium_contracts::common::{CursorPage, weak_etag};
use atrium_contracts::ids::{AccountId, ProjectId, TaskId};
use atrium_contracts::validation::ValidationIssue;
use atrium_core::brief as core_brief;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use sqlx::types::Json;
use sqlx::{PgConnection, Postgres, Row, Transaction};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    Actor, MutationCredential, authorize_project, lock_and_authorize_project, record_audit_in_tx,
    require_actor,
};
use crate::api::http::{
    CursorPosition, MAX_BRIEF_JSON_BODY_BYTES, body_validation_failed, check_expected_revision,
    database_error, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor, json_ok,
    parse_if_match, parse_path_uuid, parse_query_pairs, parse_query_u32, query_validation_failed,
    read_json_body, read_json_body_or_default, read_json_body_with_limit, reject_unknown_query,
    single_query_value, timestamp_from_datetime, validate_body,
};
use crate::audit::AuditRecord;
use crate::auth::{Principal, RequestContext};
use crate::authz::Capability;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::queue::{CreateTaskInput, NewEvent, QueueActor, append_event_in_tx, load_task_in_tx};

mod images;
mod journey;

const BRIEF_COLUMNS: &str = concat!(
    "id, project_id, title, description, schema_version, status, graph, sketches, ",
    "brief_read_workspace(id, workspace) AS workspace, ",
    "revision, approved_revision, approved_by, approved_at, archived_at, created_by, updated_by, ",
    "created_at, updated_at, is_primary, is_reference"
);

pub(crate) const READ_SCOPES: &[&str] = &["task:read", "project:read"];
const WRITE_SCOPES: &[&str] = &["task:write"];

/// Returns the brief router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/briefs",
            get(list_briefs).post(create_brief),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/index",
            get(index::list),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/classification",
            axum::routing::patch(index::classify),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}",
            get(get_brief).patch(update_brief),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/archive",
            post(archive_brief),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/revisions",
            get(list_revisions),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/revisions/{revision}/restore",
            post(restore_revision),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/convert/preview",
            post(conversion_preview),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/convert/commit",
            post(conversion_commit),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/conversions",
            get(list_conversions),
        )
        .merge(images::router())
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

/// Persisted brief head row.
#[derive(Debug, Clone)]
pub(crate) struct BriefRecord {
    is_primary: bool,
    is_reference: bool,
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) content: BriefContentView,
    pub(crate) schema_version: u32,
    pub(crate) status: BriefStatus,
    pub(crate) revision: u64,
    pub(crate) approved_revision: Option<u64>,
    pub(crate) approved_by: Option<Uuid>,
    pub(crate) approved_at: Option<OffsetDateTime>,
    pub(crate) archived_at: Option<OffsetDateTime>,
    pub(crate) created_by: Option<Uuid>,
    pub(crate) updated_by: Option<Uuid>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl BriefRecord {
    pub(crate) fn to_view(&self) -> ApiResult<BriefDocumentView> {
        Ok(BriefDocumentView {
            is_primary: self.is_primary,
            is_reference: self.is_reference,
            id: self.id.to_string(),
            project_id: ProjectId::from_uuid(self.project_id),
            title: self.content.title.clone(),
            description: self.content.description.clone(),
            schema_version: self.schema_version,
            revision: self.revision,
            status: self.status,
            graph: self.content.graph.clone(),
            sketches: self.content.sketches.clone(),
            workspace: self.content.workspace.clone(),
            created_by: self.created_by.map(AccountId::from_uuid),
            updated_by: self.updated_by.map(AccountId::from_uuid),
            created_at: timestamp_from_datetime(self.created_at)?,
            updated_at: timestamp_from_datetime(self.updated_at)?,
            approved_revision: self.approved_revision,
            approved_by: self.approved_by.map(AccountId::from_uuid),
            approved_at: self.approved_at.map(timestamp_from_datetime).transpose()?,
            archived_at: self.archived_at.map(timestamp_from_datetime).transpose()?,
        })
    }
}

fn core_content(content: &BriefContentView) -> core_brief::BriefContent {
    content.clone().into()
}

fn validate_content_dto(content: &BriefContentView) -> ApiResult<BriefContentView> {
    let mut core = core_content(content);
    core_brief::normalize_content(&mut core);
    let errors = core_brief::validate_content(&core);
    if !errors.is_empty() {
        return Err(body_validation_failed(
            errors
                .into_iter()
                .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                .collect(),
        ));
    }
    Ok(core.into())
}

fn map_brief_row(row: &sqlx::postgres::PgRow) -> ApiResult<BriefRecord> {
    let id: Uuid = row.try_get("id").map_err(|_| ApiError::internal_error())?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let title: String = row
        .try_get("title")
        .map_err(|_| ApiError::internal_error())?;
    let description: String = row
        .try_get("description")
        .map_err(|_| ApiError::internal_error())?;
    let schema_version: i32 = row
        .try_get("schema_version")
        .map_err(|_| ApiError::internal_error())?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let status = BriefStatus::parse(&status_raw).ok_or_else(ApiError::internal_error)?;
    let graph: Json<BriefGraphView> = row
        .try_get("graph")
        .map_err(|_| ApiError::internal_error())?;
    let sketches: Json<Vec<BriefSketchView>> = row
        .try_get("sketches")
        .map_err(|_| ApiError::internal_error())?;
    let workspace: Json<serde_json::Value> = row
        .try_get("workspace")
        .map_err(|_| ApiError::internal_error())?;
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    let approved_revision: Option<i64> = row
        .try_get("approved_revision")
        .map_err(|_| ApiError::internal_error())?;
    let schema_version = u32::try_from(schema_version).map_err(|_| ApiError::internal_error())?;
    let revision = u64::try_from(revision).map_err(|_| ApiError::internal_error())?;
    Ok(BriefRecord {
        is_primary: row
            .try_get("is_primary")
            .map_err(|_| ApiError::internal_error())?,
        is_reference: row
            .try_get("is_reference")
            .map_err(|_| ApiError::internal_error())?,
        id,
        project_id,
        content: BriefContentView {
            title,
            description,
            graph: graph.0,
            sketches: sketches.0,
            workspace: workspace.0,
        },
        schema_version,
        status,
        revision,
        approved_revision: approved_revision
            .map(u64::try_from)
            .transpose()
            .map_err(|_| ApiError::internal_error())?,
        approved_by: row
            .try_get("approved_by")
            .map_err(|_| ApiError::internal_error())?,
        approved_at: row
            .try_get("approved_at")
            .map_err(|_| ApiError::internal_error())?,
        archived_at: row
            .try_get("archived_at")
            .map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        updated_by: row
            .try_get("updated_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

/// Loads a brief in the same project without locking it.
pub(crate) async fn load_brief_in_tx(
    connection: &mut PgConnection,
    project_id: Uuid,
    brief_id: Uuid,
) -> ApiResult<Option<BriefRecord>> {
    let sql =
        format!("SELECT {BRIEF_COLUMNS} FROM brief_documents WHERE id = $1 AND project_id = $2");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(brief_id)
        .bind(project_id)
        .fetch_optional(connection)
        .await
        .map_err(|error| database_error(&error))?;
    row.as_ref().map(map_brief_row).transpose()
}

/// Return the exact revision written by this request. A second read after
/// releasing the head could pick up a later editor's work and `ETag`.
pub(crate) async fn commit_document(
    state: &AppState,
    mut tx: Transaction<'_, Postgres>,
    credential: &MutationCredential<'_>,
    project_id: Uuid,
    brief_id: Uuid,
) -> ApiResult<BriefDocumentView> {
    let view = load_brief_in_tx(tx.as_mut(), project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?
        .to_view()?;
    credential
        .check(state, tx.as_mut(), project_id, Capability::TaskWrite)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(view)
}

/// Shared mutation guard for authoring, review, links, conversion and MCP.
/// Classification alone may unlock a reference under the project manager lock.
pub(crate) async fn lock_brief_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    brief_id: Uuid,
) -> ApiResult<Option<BriefRecord>> {
    let sql = format!(
        "SELECT {BRIEF_COLUMNS} FROM brief_documents WHERE id = $1 AND project_id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(brief_id)
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let record = row.as_ref().map(map_brief_row).transpose()?;
    if record.as_ref().is_some_and(|brief| brief.is_reference) {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Reference brief is read-only.",
        ));
    }
    Ok(record)
}

/// Loads a brief record for list/get handlers.
async fn load_brief(state: &AppState, project_id: Uuid, brief_id: Uuid) -> ApiResult<BriefRecord> {
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    load_brief_in_tx(&mut connection, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)
}

/// Lists non-archived briefs for an MCP actor (bounded, newest first).
pub(crate) async fn mcp_list_brief_views(
    state: &AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
) -> ApiResult<BriefPage> {
    authorize_project(state, actor, project_id, Capability::TaskRead, READ_SCOPES).await?;
    let sql = format!(
        "SELECT {BRIEF_COLUMNS} FROM brief_documents WHERE project_id = $1 AND archived_at IS NULL \
         ORDER BY updated_at DESC, id DESC LIMIT 201"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let mut items = Vec::with_capacity(rows.len().min(200));
    for row in rows.iter().take(200) {
        items.push(map_brief_row(row)?.to_view()?);
    }
    Ok(BriefPage::new(items, None))
}

/// Loads one authorized brief view for an MCP actor.
pub(crate) async fn mcp_get_brief_view(
    state: &AppState,
    actor: &Actor<'_>,
    project_id: Uuid,
    brief_id: Uuid,
) -> ApiResult<BriefDocumentView> {
    authorize_project(state, actor, project_id, Capability::TaskRead, READ_SCOPES).await?;
    load_brief(state, project_id, brief_id).await?.to_view()
}

/// Updates only the workspace draft via MCP (revision-guarded, never approves/publishes).
pub(crate) async fn mcp_update_brief_workspace_draft(
    state: &AppState,
    actor: &Actor<'_>,
    context: &RequestContext,
    project_id: Uuid,
    brief_id: Uuid,
    expected_revision: u64,
    workspace: serde_json::Value,
) -> ApiResult<BriefDocumentView> {
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        actor,
        project_id,
        Capability::TaskWrite,
        WRITE_SCOPES,
    )
    .await?;
    let current = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if current.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    check_expected_revision(Some(expected_revision), None, current.revision)?;
    if current.status == BriefStatus::InReview {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is in review and read-only.",
        ));
    }
    let mut content = current.content.clone();
    content.workspace = workspace;
    journey::validate_links(
        &mut tx,
        project_id,
        brief_id,
        &mut content.workspace,
        journey::Source::Edit(&current.content.workspace),
    )
    .await?;
    let content = validate_content_dto(&content)?;
    let new_revision = current
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    let opened_new_revision = current.status == BriefStatus::Approved;
    let new_status = BriefStatus::Draft;
    let now = state.auth().now();
    let revision_i64 = i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "UPDATE brief_documents SET title = $1, description = $2, graph = $3, sketches = $4, \
         workspace = brief_pack_workspace($10, $5), status = $6, revision = $7, approved_revision = NULL, approved_by = NULL, \
         approved_at = NULL, updated_by = $8, updated_at = $9 WHERE id = $10",
    )
    .bind(&content.title)
    .bind(&content.description)
    .bind(Json(&content.graph))
    .bind(Json(&content.sketches))
    .bind(Json(&content.workspace))
    .bind(new_status.as_str())
    .bind(revision_i64)
    .bind(actor.account_id)
    .bind(now)
    .bind(brief_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_revision_in_tx(
        &mut tx,
        brief_id,
        project_id,
        new_revision,
        current.schema_version,
        new_status,
        &content,
        Some(actor.account_id),
        now,
    )
    .await?;
    copy_brief_links_in_tx(
        &mut tx,
        brief_id,
        project_id,
        current.revision,
        new_revision,
        Some(actor.account_id),
        now,
    )
    .await?;
    if opened_new_revision {
        insert_review_in_tx(
            &mut tx,
            brief_id,
            project_id,
            new_revision,
            "new_revision",
            None,
            Some(actor.account_id),
            actor
                .principal
                .token_id
                .map(atrium_contracts::PatId::as_uuid),
            now,
        )
        .await?;
    }
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_UPDATED,
        project_id,
        brief_id,
        new_revision,
        actor.queue_actor(),
        json!({
            "revision": new_revision,
            "status": new_status.as_str(),
            "opened_new_revision": opened_new_revision,
            "tool": "atrium_brief_update_draft",
        }),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        context,
        project_id,
        actor,
        "brief.updated",
        "brief",
        brief_id,
        json!({
            "revision": new_revision,
            "opened_new_revision": opened_new_revision,
            "tool": "atrium_brief_update_draft",
        }),
    )
    .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    load_brief(state, project_id, brief_id).await?.to_view()
}

/// Inserts an immutable revision snapshot row inside a transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn insert_revision_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    brief_id: Uuid,
    project_id: Uuid,
    revision: u64,
    schema_version: u32,
    status: BriefStatus,
    content: &BriefContentView,
    created_by: Option<Uuid>,
    created_at: OffsetDateTime,
) -> ApiResult<()> {
    let revision_i64 = i64::try_from(revision).map_err(|_| ApiError::internal_error())?;
    let schema_i32 = i32::try_from(schema_version).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO brief_revisions (id, brief_id, project_id, revision, schema_version, status, \
         title, description, graph, sketches, workspace, created_by, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, \
                 (SELECT workspace FROM brief_documents WHERE id = $2 AND project_id = $3), $11, $12)",
    )
    .bind(Uuid::now_v7())
    .bind(brief_id)
    .bind(project_id)
    .bind(revision_i64)
    .bind(schema_i32)
    .bind(status.as_str())
    .bind(&content.title)
    .bind(&content.description)
    .bind(Json(&content.graph))
    .bind(Json(&content.sketches))
    .bind(created_by)
    .bind(created_at)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(())
}

/// Copies brief links forward when a new revision opens (content or review transition).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn copy_brief_links_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    brief_id: Uuid,
    project_id: Uuid,
    from_revision: u64,
    to_revision: u64,
    created_by: Option<Uuid>,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let from_i64 = i64::try_from(from_revision).map_err(|_| ApiError::internal_error())?;
    let to_i64 = i64::try_from(to_revision).map_err(|_| ApiError::internal_error())?;
    let rows = sqlx::query(
        "SELECT kind, target_id, target_status, target_revision, target_title, target_excerpt          FROM brief_links WHERE brief_id = $1 AND revision = $2",
    )
    .bind(brief_id)
    .bind(from_i64)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    for row in rows {
        let kind: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let target_id: Uuid = row
            .try_get("target_id")
            .map_err(|_| ApiError::internal_error())?;
        let target_status: Option<String> = row
            .try_get("target_status")
            .map_err(|_| ApiError::internal_error())?;
        let target_revision: Option<i64> = row
            .try_get("target_revision")
            .map_err(|_| ApiError::internal_error())?;
        let target_title: Option<String> = row
            .try_get("target_title")
            .map_err(|_| ApiError::internal_error())?;
        let target_excerpt: Option<String> = row
            .try_get("target_excerpt")
            .map_err(|_| ApiError::internal_error())?;
        sqlx::query(
            "INSERT INTO brief_links (id, brief_id, project_id, revision, kind, target_id,              target_status, target_revision, target_title, target_excerpt, created_by, created_at)              VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)              ON CONFLICT (brief_id, revision, kind, target_id) DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(brief_id)
        .bind(project_id)
        .bind(to_i64)
        .bind(&kind)
        .bind(target_id)
        .bind(&target_status)
        .bind(target_revision)
        .bind(&target_title)
        .bind(&target_excerpt)
        .bind(created_by)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }
    Ok(())
}

/// Appends a brief realtime event (project stream) in the transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn append_brief_event_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    event_type: &str,
    project_id: Uuid,
    brief_id: Uuid,
    revision: u64,
    actor: QueueActor,
    payload: Value,
    now: OffsetDateTime,
) -> ApiResult<()> {
    let event = NewEvent::new(event_type, Some(project_id), actor, payload, now).with_resource(
        "brief",
        brief_id.to_string(),
        Some(revision),
    );
    append_event_in_tx(tx, &event)
        .await
        .map(|_| ())
        .map_err(crate::api::access::map_queue_error)
}

/// Appends a redacted audit row for a brief mutation.
pub(crate) async fn audit_brief_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    context: &RequestContext,
    project_id: Uuid,
    actor: &crate::api::access::Actor<'_>,
    action: &str,
    target_type: &str,
    target_id: Uuid,
    metadata: Value,
) -> ApiResult<()> {
    let record = AuditRecord::custom(actor.audit_actor(), action.to_owned())
        .with_project_id(project_id)
        .with_target_ref(target_type, target_id)
        .with_metadata(metadata);
    record_audit_in_tx(tx, context, record).await
}

fn parse_status_query(raw: &str) -> ApiResult<BriefStatus> {
    BriefStatus::parse(raw).ok_or_else(|| {
        crate::api::http::invalid_query_value(
            "status",
            "Status must be draft, in_review, approved or changes_requested.",
        )
    })
}

async fn list_briefs(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(
        &params,
        &["limit", "cursor", "status", "q", "include_archived"],
    )?;
    let status = match single_query_value(&params, "status")? {
        Some(raw) => Some(parse_status_query(raw)?),
        None => None,
    };
    let include_archived = match single_query_value(&params, "include_archived")? {
        Some("true") => true,
        Some("false") | None => false,
        Some(_) => {
            return Err(crate::api::http::invalid_query_value(
                "include_archived",
                "Must be true or false.",
            ));
        }
    };
    let query = BriefListQuery {
        limit: parse_query_u32(&params, "limit")?,
        cursor: single_query_value(&params, "cursor")?.map(str::to_owned),
        status,
        q: single_query_value(&params, "q")?.map(str::to_owned),
        include_archived: Some(include_archived),
    };
    if let Some(limit) = query.limit
        && !(1..=200).contains(&limit)
    {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    if query.q.as_deref().is_some_and(|q| q.chars().count() > 200) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/q",
            "too_long",
            "Must be at most 200 characters.",
        )]));
    }
    let limit = query.limit.unwrap_or(50);
    let scope = format!(
        "briefs:v1:project={project_id}:status={}:q={}:archived={include_archived}",
        status.map_or("", BriefStatus::as_str),
        query.q.as_deref().map_or("", str::trim)
    );
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let mut builder = sqlx::QueryBuilder::<Postgres>::new(format!(
        "SELECT {BRIEF_COLUMNS} FROM brief_documents WHERE project_id = "
    ));
    builder.push_bind(project_id);
    if !include_archived {
        builder.push(" AND archived_at IS NULL");
    }
    if let Some(status) = status {
        builder.push(" AND status = ").push_bind(status.as_str());
    }
    if let Some(q) = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        let pattern = format!("%{}%", crate::api::http::escape_like_pattern(q));
        builder
            .push(" AND (title ILIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '\\' OR description ILIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '\\')");
    }
    if let Some(cursor) = cursor {
        builder
            .push(" AND (created_at, id) < (")
            .push_bind(datetime_from_micros(cursor.key)?)
            .push(", ")
            .push_bind(cursor.id)
            .push(")");
    }
    builder
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last_position = None;
    for row in rows.iter().take(page_size) {
        let record = map_brief_row(row)?;
        last_position = Some(CursorPosition {
            key: datetime_micros(record.created_at)?,
            id: record.id,
        });
        items.push(record.to_view()?);
    }
    let next_cursor = if has_more {
        last_position
            .map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    json_ok(&BriefPage::new(items, next_cursor), None)
}

async fn create_brief(
    State(state): State<AppState>,
    principal: Principal,
    Path(project_id): Path<String>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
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
        WRITE_SCOPES,
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: CreateBriefRequest =
        read_json_body_with_limit(request, MAX_BRIEF_JSON_BODY_BYTES).await?;
    validate_body(&body)?;
    let now = state.auth().now();
    let brief_id = Uuid::now_v7();
    let mut draft = body.into_content();
    journey::validate_links(
        &mut tx,
        project_id,
        brief_id,
        &mut draft.workspace,
        journey::Source::Create,
    )
    .await?;
    let content = validate_content_dto(&draft)?;
    let schema_version =
        i32::try_from(core_brief::BRIEF_SCHEMA_VERSION).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO brief_documents (id, project_id, title, description, schema_version, \
         status, graph, sketches, workspace, revision, created_by, updated_by, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'draft', $6, $7, brief_pack_workspace($1, $8), 1, $9, $9, $10, $10)",
    )
    .bind(brief_id)
    .bind(project_id)
    .bind(&content.title)
    .bind(&content.description)
    .bind(schema_version)
    .bind(Json(&content.graph))
    .bind(Json(&content.sketches))
    .bind(Json(&content.workspace))
    .bind(actor.account_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_revision_in_tx(
        &mut tx,
        brief_id,
        project_id,
        1,
        core_brief::BRIEF_SCHEMA_VERSION,
        BriefStatus::Draft,
        &content,
        Some(actor.account_id),
        now,
    )
    .await?;
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_CREATED,
        project_id,
        brief_id,
        1,
        actor.queue_actor(),
        json!({"title": content.title.chars().take(200).collect::<String>(), "revision": 1}),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.created",
        "brief",
        brief_id,
        json!({"revision": 1, "nodes": content.graph.nodes.len(), "edges": content.graph.edges.len()}),
    )
    .await?;
    let view = commit_document(&state, tx, &credential, project_id, brief_id).await?;
    json_response_with_etag(&view, view.revision)
}

fn json_response_with_etag<T: serde::Serialize>(body: &T, revision: u64) -> ApiResult<Response> {
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    let etag =
        HeaderValue::from_str(&weak_etag(revision)).map_err(|_| ApiError::internal_error())?;
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

async fn get_brief(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let record = load_brief(&state, project_id, brief_id).await?;
    let view = record.to_view()?;
    json_response_with_etag(&view, view.revision)
}

async fn update_brief(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let if_match = parse_if_match(request.headers())?;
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
        WRITE_SCOPES,
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: UpdateBriefRequest =
        read_json_body_with_limit(request, MAX_BRIEF_JSON_BODY_BYTES).await?;
    validate_body(&body)?;
    let current = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if current.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    if current.status == BriefStatus::InReview {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is in review and read-only.",
        ));
    }
    let mut content = current.content.clone();
    if let Some(title) = body.title {
        content.title = title;
    }
    if let Some(description) = body.description {
        content.description = description;
    }
    if let Some(graph) = body.graph {
        content.graph = graph;
    }
    if let Some(sketches) = body.sketches {
        content.sketches = sketches;
    }
    if let Some(workspace) = body.workspace {
        content.workspace = workspace;
    }
    journey::validate_links(
        &mut tx,
        project_id,
        brief_id,
        &mut content.workspace,
        journey::Source::Edit(&current.content.workspace),
    )
    .await?;
    let content = validate_content_dto(&content)?;
    let new_revision = current
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    let opened_new_revision = current.status == BriefStatus::Approved;
    let new_status = BriefStatus::Draft;
    let now = state.auth().now();
    let revision_i64 = i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "UPDATE brief_documents SET title = $1, description = $2, graph = $3, sketches = $4, \
         workspace = brief_pack_workspace($10, $5), status = $6, revision = $7, approved_revision = NULL, approved_by = NULL, \
         approved_at = NULL, updated_by = $8, updated_at = $9 WHERE id = $10",
    )
    .bind(&content.title)
    .bind(&content.description)
    .bind(Json(&content.graph))
    .bind(Json(&content.sketches))
    .bind(Json(&content.workspace))
    .bind(new_status.as_str())
    .bind(revision_i64)
    .bind(actor.account_id)
    .bind(now)
    .bind(brief_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_revision_in_tx(
        &mut tx,
        brief_id,
        project_id,
        new_revision,
        current.schema_version,
        new_status,
        &content,
        Some(actor.account_id),
        now,
    )
    .await?;
    copy_brief_links_in_tx(
        &mut tx,
        brief_id,
        project_id,
        current.revision,
        new_revision,
        Some(actor.account_id),
        now,
    )
    .await?;
    if opened_new_revision {
        insert_review_in_tx(
            &mut tx,
            brief_id,
            project_id,
            new_revision,
            "new_revision",
            None,
            Some(actor.account_id),
            actor
                .principal
                .token_id
                .map(atrium_contracts::PatId::as_uuid),
            now,
        )
        .await?;
    }
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_UPDATED,
        project_id,
        brief_id,
        new_revision,
        actor.queue_actor(),
        json!({
            "revision": new_revision,
            "status": new_status.as_str(),
            "opened_new_revision": opened_new_revision,
        }),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.updated",
        "brief",
        brief_id,
        json!({"revision": new_revision, "opened_new_revision": opened_new_revision}),
    )
    .await?;
    let view = commit_document(&state, tx, &credential, project_id, brief_id).await?;
    json_response_with_etag(&view, view.revision)
}

/// Inserts an append-only human review history row.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn insert_review_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    brief_id: Uuid,
    project_id: Uuid,
    revision: u64,
    action: &str,
    feedback: Option<&str>,
    actor_account_id: Option<Uuid>,
    actor_token_id: Option<Uuid>,
    now: OffsetDateTime,
) -> ApiResult<Uuid> {
    let id = Uuid::now_v7();
    let revision_i64 = i64::try_from(revision).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "INSERT INTO brief_reviews (id, brief_id, project_id, revision, action, feedback, \
         actor_account_id, actor_token_id, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(brief_id)
    .bind(project_id)
    .bind(revision_i64)
    .bind(action)
    .bind(feedback)
    .bind(actor_account_id)
    .bind(actor_token_id)
    .bind(now)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    Ok(id)
}

async fn archive_brief(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let if_match = parse_if_match(request.headers())?;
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
        WRITE_SCOPES,
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: ArchiveBriefRequest = read_json_body_or_default(request).await?;
    let current = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    if current.archived_at.is_some() {
        let view = commit_document(&state, tx, &credential, project_id, brief_id).await?;
        return json_response_with_etag(&view, view.revision);
    }
    if current.is_primary {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Remove the primary designation before archiving.",
        ));
    }
    let now = state.auth().now();
    sqlx::query(
        "UPDATE brief_documents SET archived_at = $1, updated_by = $2, updated_at = $1 \
         WHERE id = $3",
    )
    .bind(now)
    .bind(actor.account_id)
    .bind(brief_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_ARCHIVED,
        project_id,
        brief_id,
        current.revision,
        actor.queue_actor(),
        json!({"revision": current.revision}),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.archived",
        "brief",
        brief_id,
        json!({"revision": current.revision}),
    )
    .await?;
    let view = commit_document(&state, tx, &credential, project_id, brief_id).await?;
    json_response_with_etag(&view, view.revision)
}

fn map_revision_row(row: &sqlx::postgres::PgRow) -> ApiResult<BriefRevisionView> {
    let brief_id: Uuid = row
        .try_get("brief_id")
        .map_err(|_| ApiError::internal_error())?;
    let project_id: Uuid = row
        .try_get("project_id")
        .map_err(|_| ApiError::internal_error())?;
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    let schema_version: i32 = row
        .try_get("schema_version")
        .map_err(|_| ApiError::internal_error())?;
    let status_raw: String = row
        .try_get("status")
        .map_err(|_| ApiError::internal_error())?;
    let status = BriefStatus::parse(&status_raw).ok_or_else(ApiError::internal_error)?;
    let title: String = row
        .try_get("title")
        .map_err(|_| ApiError::internal_error())?;
    let description: String = row
        .try_get("description")
        .map_err(|_| ApiError::internal_error())?;
    let graph: Json<BriefGraphView> = row
        .try_get("graph")
        .map_err(|_| ApiError::internal_error())?;
    let sketches: Json<Vec<BriefSketchView>> = row
        .try_get("sketches")
        .map_err(|_| ApiError::internal_error())?;
    let workspace: Json<serde_json::Value> = row
        .try_get("workspace")
        .map_err(|_| ApiError::internal_error())?;
    let created_at: OffsetDateTime = row
        .try_get("created_at")
        .map_err(|_| ApiError::internal_error())?;
    Ok(BriefRevisionView {
        brief_id: brief_id.to_string(),
        project_id: ProjectId::from_uuid(project_id),
        revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
        schema_version: u32::try_from(schema_version).map_err(|_| ApiError::internal_error())?,
        status,
        content: BriefContentView {
            title,
            description,
            graph: graph.0,
            sketches: sketches.0,
            workspace: workspace.0,
        },
        created_by: row
            .try_get::<Option<Uuid>, _>("created_by")
            .map_err(|_| ApiError::internal_error())?
            .map(AccountId::from_uuid),
        created_at: timestamp_from_datetime(created_at)?,
    })
}

async fn list_revisions(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let record = load_brief(&state, project_id, brief_id).await?;
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit", "cursor"])?;
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let scope = format!("brief_revisions:v1:brief={}", record.id);
    let cursor = match single_query_value(&params, "cursor")? {
        Some(raw) => Some(decode_cursor(raw, &scope)?),
        None => None,
    };
    let mut builder = sqlx::QueryBuilder::<Postgres>::new(
        "SELECT brief_id, project_id, revision, schema_version, status, title, description, \
         graph, sketches, brief_read_workspace(brief_id, workspace) AS workspace, created_by, created_at FROM brief_revisions WHERE brief_id = ",
    );
    builder.push_bind(record.id);
    if let Some(cursor) = cursor {
        builder.push(" AND revision < ").push_bind(cursor.key);
    }
    builder
        .push(" ORDER BY revision DESC LIMIT ")
        .push_bind(i64::from(limit) + 1);
    let rows = builder
        .build()
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let page_size = usize::try_from(limit).map_err(|_| ApiError::internal_error())?;
    let has_more = rows.len() > page_size;
    let mut items = Vec::with_capacity(rows.len().min(page_size));
    let mut last = None;
    for row in rows.iter().take(page_size) {
        let view = map_revision_row(row)?;
        last = Some(CursorPosition {
            key: i64::try_from(view.revision).map_err(|_| ApiError::internal_error())?,
            id: view.project_id.as_uuid(),
        });
        items.push(view);
    }
    let next_cursor = if has_more {
        last.map(|position| encode_cursor(&scope, position))
            .transpose()?
    } else {
        None
    };
    json_ok(&BriefRevisionPage::new(items, next_cursor), None)
}

async fn restore_revision(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id, revision)): Path<(String, String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let restore_revision: u64 = revision
        .parse()
        .map_err(|_| crate::api::http::invalid_query_value("revision", "Must be an integer."))?;
    let if_match = parse_if_match(request.headers())?;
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
        WRITE_SCOPES,
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: RestoreBriefRevisionRequest = read_json_body_or_default(request).await?;
    let current = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if current.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    check_expected_revision(body.expected_revision, if_match, current.revision)?;
    if current.status == BriefStatus::InReview {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is in review and read-only.",
        ));
    }
    let revision_i64 = i64::try_from(restore_revision).map_err(|_| ApiError::not_found())?;
    let row = sqlx::query(
        "SELECT brief_id, project_id, revision, schema_version, status, title, description, \
         graph, sketches, brief_read_workspace(brief_id, workspace) AS workspace, created_by, created_at FROM brief_revisions \
         WHERE brief_id = $1 AND revision = $2",
    )
    .bind(brief_id)
    .bind(revision_i64)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?
    .ok_or_else(ApiError::not_found)?;
    let mut snapshot = map_revision_row(&row)?;
    journey::validate_links(
        &mut tx,
        project_id,
        brief_id,
        &mut snapshot.content.workspace,
        journey::Source::Restore,
    )
    .await?;
    let content = validate_content_dto(&snapshot.content)?;
    let new_revision = current
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    let now = state.auth().now();
    let new_revision_i64 = i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?;
    sqlx::query(
        "UPDATE brief_documents SET title = $1, description = $2, graph = $3, sketches = $4, \
         workspace = brief_pack_workspace($9, $5), status = 'draft', revision = $6, approved_revision = NULL, \
         approved_by = NULL, approved_at = NULL, updated_by = $7, updated_at = $8 WHERE id = $9",
    )
    .bind(&content.title)
    .bind(&content.description)
    .bind(Json(&content.graph))
    .bind(Json(&content.sketches))
    .bind(Json(&content.workspace))
    .bind(new_revision_i64)
    .bind(actor.account_id)
    .bind(now)
    .bind(brief_id)
    .execute(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    insert_revision_in_tx(
        &mut tx,
        brief_id,
        project_id,
        new_revision,
        current.schema_version,
        BriefStatus::Draft,
        &content,
        Some(actor.account_id),
        now,
    )
    .await?;
    copy_brief_links_in_tx(
        &mut tx,
        brief_id,
        project_id,
        current.revision,
        new_revision,
        Some(actor.account_id),
        now,
    )
    .await?;
    insert_review_in_tx(
        &mut tx,
        brief_id,
        project_id,
        new_revision,
        "new_revision",
        None,
        Some(actor.account_id),
        actor
            .principal
            .token_id
            .map(atrium_contracts::PatId::as_uuid),
        now,
    )
    .await?;
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_REVISION_RESTORED,
        project_id,
        brief_id,
        new_revision,
        actor.queue_actor(),
        json!({"revision": new_revision, "restored_from": restore_revision}),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.revision_restored",
        "brief",
        brief_id,
        json!({"revision": new_revision, "restored_from": restore_revision}),
    )
    .await?;
    let view = commit_document(&state, tx, &credential, project_id, brief_id).await?;
    json_response_with_etag(&view, view.revision)
}

fn sketch_extra_for_nodes(record: &BriefRecord) -> BTreeMap<String, String> {
    let mut extra = BTreeMap::new();
    for node in &record.content.graph.nodes {
        if let Some(sketch_id) = node.sketch_id.as_deref()
            && let Some(sketch) = record
                .content
                .sketches
                .iter()
                .find(|sketch| sketch.id == sketch_id)
        {
            let labels: Vec<String> = sketch
                .shapes
                .iter()
                .filter(|shape| !shape.label.trim().is_empty())
                .map(|shape| shape.label.trim().chars().take(80).collect::<String>())
                .collect();
            if !labels.is_empty() {
                extra.insert(
                    node.id.clone(),
                    format!("Sketch \"{}\": {}", sketch.title, labels.join(", ")),
                );
            }
        }
    }
    extra
}

async fn conversion_preview(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let body: ConversionPreviewRequest = read_json_body(request).await?;
    let record = load_brief(&state, project_id, brief_id).await?;
    let core_content = core_content(&record.content);
    let selection_errors = core_brief::validate_selection(&core_content.graph, &body.node_ids);
    if !selection_errors.is_empty() {
        return Err(body_validation_failed(
            selection_errors
                .into_iter()
                .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                .collect(),
        ));
    }
    let extra = sketch_extra_for_nodes(&record);
    let drafts = core_brief::preview_conversion(&core_content, &body.node_ids, &extra).map_err(
        |errors| {
            body_validation_failed(
                errors
                    .into_iter()
                    .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                    .collect(),
            )
        },
    )?;
    let drafts = core_brief::normalize_conversion_drafts(&drafts);
    let draft_errors = core_brief::validate_conversion_drafts(&drafts);
    if !draft_errors.is_empty() {
        return Err(body_validation_failed(
            draft_errors
                .into_iter()
                .map(|error| ValidationIssue::body(error.path(), error.code(), error.message()))
                .collect(),
        ));
    }
    let response = ConversionPreviewResponse {
        brief_id: brief_id.to_string(),
        revision: record.revision,
        drafts: drafts.into_iter().map(ConversionDraftView::from).collect(),
    };
    json_ok(&response, None)
}

fn sanitize_excerpt(value: &str, max: usize) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned: String = collapsed
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '<' && *ch != '>')
        .take(max)
        .collect();
    cleaned
}

fn append_citation_section(description: &mut String, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    if !description.is_empty() {
        description.push_str("\n\n");
    }
    description.push_str("<<<ATRIUM_BRIEF_REFERENCES_V1>>>\n");
    for line in lines {
        description.push_str("- ");
        description.push_str(line);
        description.push('\n');
    }
    description.push_str("<<<END_ATRIUM_BRIEF_REFERENCES_V1>>>");
}

async fn approved_reference_lines(
    tx: &mut Transaction<'_, Postgres>,
    record: &BriefRecord,
) -> ApiResult<Vec<String>> {
    if record.status != BriefStatus::Approved {
        return Ok(Vec::new());
    }
    let rows = sqlx::query(
        "SELECT kind, target_id FROM brief_links \
         WHERE brief_id = $1 AND revision = $2 ORDER BY created_at ASC, id ASC",
    )
    .bind(record.id)
    .bind(i64::try_from(record.revision).map_err(|_| ApiError::internal_error())?)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut lines = Vec::new();
    for row in rows {
        let kind: String = row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?;
        let target_id: Uuid = row
            .try_get("target_id")
            .map_err(|_| ApiError::internal_error())?;
        match kind.as_str() {
            "knowledge_document" => {
                // Only live Active knowledge in the same project is carried; Proposed or
                // invisible documents are never injected as authoritative citations.
                let doc = sqlx::query(
                    "SELECT title, summary, body FROM knowledge_documents \
                     WHERE id = $1 AND project_id = $2 AND status = 'active'",
                )
                .bind(target_id)
                .bind(record.project_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
                if let Some(doc) = doc {
                    let title: String = doc
                        .try_get("title")
                        .map_err(|_| ApiError::internal_error())?;
                    let summary: Option<String> = doc
                        .try_get("summary")
                        .map_err(|_| ApiError::internal_error())?;
                    let body: String = doc
                        .try_get("body")
                        .map_err(|_| ApiError::internal_error())?;
                    let excerpt = sanitize_excerpt(
                        summary
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&body),
                        280,
                    );
                    lines.push(format!(
                        "knowledge_document({}) [active]: {} - {}",
                        target_id,
                        sanitize_excerpt(&title, 120),
                        excerpt
                    ));
                }
            }
            "capture" => {
                let row = sqlx::query(
                    "SELECT kind, summary FROM visual_captures WHERE id = $1 AND project_id = $2",
                )
                .bind(target_id)
                .bind(record.project_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
                if let Some(row) = row {
                    let kind: String = row
                        .try_get("kind")
                        .map_err(|_| ApiError::internal_error())?;
                    let summary: Option<String> = row
                        .try_get("summary")
                        .map_err(|_| ApiError::internal_error())?;
                    lines.push(format!(
                        "capture({}): {} - {}",
                        target_id,
                        sanitize_excerpt(&kind, 32),
                        sanitize_excerpt(summary.as_deref().unwrap_or("capture"), 200)
                    ));
                }
            }
            "round" => {
                let row = sqlx::query(
                    "SELECT kind, summary FROM visual_rounds WHERE id = $1 AND project_id = $2",
                )
                .bind(target_id)
                .bind(record.project_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(|error| database_error(&error))?;
                if let Some(row) = row {
                    let kind: String = row
                        .try_get("kind")
                        .map_err(|_| ApiError::internal_error())?;
                    let summary: Option<String> = row
                        .try_get("summary")
                        .map_err(|_| ApiError::internal_error())?;
                    lines.push(format!(
                        "round({}): {} - {}",
                        target_id,
                        sanitize_excerpt(&kind, 32),
                        sanitize_excerpt(summary.as_deref().unwrap_or("round"), 200)
                    ));
                }
            }
            _ => {}
        }
    }
    Ok(lines)
}

#[derive(Clone)]
struct ExistingLink {
    task_id: Uuid,
    fingerprint: Option<String>,
}

fn parse_idempotency_header(headers: &HeaderMap) -> ApiResult<Option<String>> {
    let Some(value) = headers.get(atrium_contracts::HEADER_IDEMPOTENCY_KEY) else {
        return Ok(None);
    };
    let raw = value.to_str().map_err(|_| {
        body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            "invalid_format",
            "Idempotency-Key must be 1..=200 printable characters.",
        )])
    })?;
    let trimmed = raw.trim();
    core_brief::validate_idempotency_key(trimmed).map_err(|error| {
        body_validation_failed(vec![ValidationIssue::header(
            "/Idempotency-Key",
            error.code(),
            error.message(),
        )])
    })?;
    Ok(Some(trimmed.to_owned()))
}

async fn conversion_commit(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let idempotency_key = parse_idempotency_header(request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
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
        WRITE_SCOPES,
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: ConversionCommitRequest = read_json_body(request).await?;
    validate_body(&body)?;
    let record = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if record.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    check_expected_revision(body.expected_revision, if_match, record.revision)?;
    let node_ids: BTreeSet<&str> = record
        .content
        .graph
        .nodes
        .iter()
        .map(|node| node.id.as_str())
        .collect();
    let drafts: Vec<core_brief::ConversionDraft> =
        body.drafts.iter().cloned().map(Into::into).collect();
    let drafts = core_brief::normalize_conversion_drafts(&drafts);
    let mut issues = Vec::new();
    for (index, draft) in drafts.iter().enumerate() {
        if !node_ids.contains(draft.node_id.as_str()) {
            issues.push(ValidationIssue::body(
                format!("/drafts/{index}/node_id"),
                "invalid_reference",
                "Draft node must exist in this brief revision.",
            ));
        }
    }
    if issues.is_empty() {
        for error in core_brief::validate_conversion_drafts(&drafts) {
            issues.push(ValidationIssue::body(
                error.path(),
                error.code(),
                error.message(),
            ));
        }
    }
    if !issues.is_empty() {
        return Err(body_validation_failed(issues));
    }
    let fingerprint =
        core_brief::conversion_request_fingerprint(&brief_id.to_string(), record.revision, &drafts);
    let revision_i64 = i64::try_from(record.revision).map_err(|_| ApiError::internal_error())?;
    let existing_rows = sqlx::query(
        "SELECT id, revision, node_id, task_id, parent_task_id, request_fingerprint, created_at \
         FROM brief_node_links WHERE brief_id = $1 AND revision = $2",
    )
    .bind(brief_id)
    .bind(revision_i64)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut existing: BTreeMap<String, ExistingLink> = BTreeMap::new();
    for row in &existing_rows {
        let node_id: String = row
            .try_get("node_id")
            .map_err(|_| ApiError::internal_error())?;
        existing.insert(
            node_id,
            ExistingLink {
                task_id: row
                    .try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
                fingerprint: row
                    .try_get("request_fingerprint")
                    .map_err(|_| ApiError::internal_error())?,
            },
        );
    }
    let all_existing = drafts
        .iter()
        .all(|draft| existing.contains_key(&draft.node_id));
    if all_existing
        && idempotency_key.is_some()
        && existing.values().any(|link| {
            link.fingerprint
                .as_deref()
                .is_some_and(|stored| stored != fingerprint)
        })
    {
        return Err(ApiError::new(
            ErrorCode::IdempotencyConflict,
            "Idempotency key was reused with a different request.",
        ));
    }
    let now = state.auth().now();
    let mut resolved: BTreeMap<String, Uuid> = BTreeMap::new();
    let mut remaining: Vec<&core_brief::ConversionDraft> = drafts.iter().collect();
    let reference_lines = approved_reference_lines(&mut tx, &record).await?;
    let mut created = Vec::new();
    while !remaining.is_empty() {
        let mut progress = false;
        let mut next_round = Vec::new();
        for draft in remaining {
            let parent_ready = draft
                .parent_node_id
                .as_deref()
                .is_none_or(|parent| resolved.contains_key(parent));
            let dependencies_ready = draft
                .dependency_node_ids
                .iter()
                .all(|dep| resolved.contains_key(dep));
            if !parent_ready || !dependencies_ready {
                next_round.push(draft);
                continue;
            }
            progress = true;
            if let Some(link) = existing.get(&draft.node_id) {
                resolved.insert(draft.node_id.clone(), link.task_id);
                continue;
            }
            let parent_task_id = draft
                .parent_node_id
                .as_deref()
                .and_then(|parent| resolved.get(parent).copied());
            let mut description = draft.description.clone();
            if !draft.dependency_node_ids.is_empty() {
                let lines: Vec<String> = draft
                    .dependency_node_ids
                    .iter()
                    .map(|dep| {
                        let title = drafts
                            .iter()
                            .find(|candidate| &candidate.node_id == dep)
                            .map_or(dep.as_str(), |candidate| candidate.title.as_str());
                        format!("{title} ({dep})")
                    })
                    .collect();
                if !description.is_empty() {
                    description.push_str("\n\n");
                }
                description.push_str("Dependencies:\n");
                for line in lines {
                    description.push_str("- ");
                    description.push_str(&line);
                    description.push('\n');
                }
            }
            append_citation_section(&mut description, &reference_lines);
            let description = if description.chars().count() > 16_000 {
                description.chars().take(16_000).collect::<String>()
            } else {
                description
            };
            let acceptance = core_brief::acceptance_criteria_text(&draft.acceptance_criteria);
            let input = CreateTaskInput {
                project_id,
                parent_id: parent_task_id,
                team_id: None,
                required_capabilities: Vec::new(),
                title: draft.title.clone(),
                description: (!description.trim().is_empty()).then_some(description),
                kind: draft.kind,
                priority: draft.priority,
                role_key: draft.role_key.clone(),
                acceptance_criteria: (!acceptance.is_empty()).then_some(acceptance),
                retry_guidance: None,
                actor: actor.queue_actor(),
                now,
            };
            let dependency_task_ids: Vec<Uuid> = draft
                .dependency_node_ids
                .iter()
                .filter_map(|dep| resolved.get(dep).copied())
                .collect();
            let task = crate::queue::tx::create_batch_task_in_tx(
                &mut tx,
                &input,
                &dependency_task_ids,
                &created,
            )
            .await
            .map_err(crate::api::access::map_queue_error)?;
            let link_id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO brief_node_links (id, brief_id, project_id, revision, node_id, \
                 task_id, parent_task_id, request_fingerprint, created_by, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(link_id)
            .bind(brief_id)
            .bind(project_id)
            .bind(revision_i64)
            .bind(&draft.node_id)
            .bind(task.id)
            .bind(parent_task_id)
            .bind(&fingerprint)
            .bind(actor.account_id)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
            resolved.insert(draft.node_id.clone(), task.id);
            existing.insert(
                draft.node_id.clone(),
                ExistingLink {
                    task_id: task.id,
                    fingerprint: Some(fingerprint.clone()),
                },
            );
            created.push(task);
        }
        if !progress {
            return Err(body_validation_failed(vec![ValidationIssue::body(
                "/drafts",
                "cycle",
                "Parent/child goal and dependency relations must be acyclic.",
            )]));
        }
        remaining = next_round;
    }
    if !created.is_empty() {
        append_brief_event_in_tx(
            &mut tx,
            brief_events::BRIEF_CONVERTED,
            project_id,
            brief_id,
            record.revision,
            actor.queue_actor(),
            json!({
                "revision": record.revision,
                "nodes": resolved.len(),
                "tasks": existing.len(),
            }),
            now,
        )
        .await?;
        audit_brief_in_tx(
            &mut tx,
            &context,
            project_id,
            &actor,
            "brief.converted",
            "brief",
            brief_id,
            json!({"revision": record.revision, "converted": resolved.len()}),
        )
        .await?;
    }
    let link_rows = sqlx::query(
        "SELECT id, revision, node_id, task_id, parent_task_id, created_at \
         FROM brief_node_links WHERE brief_id = $1 AND revision = $2 \
         ORDER BY created_at ASC, node_id ASC",
    )
    .bind(brief_id)
    .bind(revision_i64)
    .fetch_all(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let mut links = Vec::new();
    let mut tasks = Vec::new();
    for row in &link_rows {
        let node_id: String = row
            .try_get("node_id")
            .map_err(|_| ApiError::internal_error())?;
        if !drafts.iter().any(|draft| draft.node_id == node_id) {
            continue;
        }
        let task_id: Uuid = row
            .try_get("task_id")
            .map_err(|_| ApiError::internal_error())?;
        let parent_task_id: Option<Uuid> = row
            .try_get("parent_task_id")
            .map_err(|_| ApiError::internal_error())?;
        let created_at: OffsetDateTime = row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?;
        links.push(BriefNodeLinkView {
            id: row
                .try_get::<Uuid, _>("id")
                .map_err(|_| ApiError::internal_error())?
                .to_string(),
            brief_id: brief_id.to_string(),
            revision: record.revision,
            node_id,
            task_id: TaskId::from_uuid(task_id),
            parent_task_id: parent_task_id.map(TaskId::from_uuid),
            created_at: timestamp_from_datetime(created_at)?,
        });
        if let Some(task) = load_task_in_tx(&mut tx, task_id)
            .await
            .map_err(crate::api::access::map_queue_error)?
        {
            tasks.push(task_view_from_record(&task)?);
        }
    }
    // Replayed links retain their original approval decisions. Every new
    // node must still agree with the same locked membership at commit.
    let access = credential
        .access(&state, tx.as_mut(), project_id, Capability::TaskWrite)
        .await?;
    for task in &created {
        access.submission(task)?;
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    let response = ConversionCommitResponse {
        brief_id: brief_id.to_string(),
        revision: record.revision,
        links,
        tasks,
        replayed: created.is_empty(),
    };
    json_ok(&response, None)
}

async fn list_conversions(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    authorize_project(
        &state,
        &actor,
        project_id,
        Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let record = load_brief(&state, project_id, brief_id).await?;
    let rows = sqlx::query(
        "SELECT id, revision, node_id, task_id, parent_task_id, created_at \
         FROM brief_node_links WHERE brief_id = $1 AND project_id = $2 \
         ORDER BY created_at DESC, id DESC LIMIT 500",
    )
    .bind(brief_id)
    .bind(project_id)
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let mut items = Vec::new();
    for row in &rows {
        let created_at: OffsetDateTime = row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?;
        let revision: i64 = row
            .try_get("revision")
            .map_err(|_| ApiError::internal_error())?;
        items.push(BriefNodeLinkView {
            id: row
                .try_get::<Uuid, _>("id")
                .map_err(|_| ApiError::internal_error())?
                .to_string(),
            brief_id: brief_id.to_string(),
            revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
            node_id: row
                .try_get("node_id")
                .map_err(|_| ApiError::internal_error())?,
            task_id: TaskId::from_uuid(
                row.try_get("task_id")
                    .map_err(|_| ApiError::internal_error())?,
            ),
            parent_task_id: row
                .try_get::<Option<Uuid>, _>("parent_task_id")
                .map_err(|_| ApiError::internal_error())?
                .map(TaskId::from_uuid),
            created_at: timestamp_from_datetime(created_at)?,
        });
    }
    let _ = record;
    json_ok(&CursorPage::from_items(items), None)
}

fn task_view_from_record(
    task: &crate::queue::TaskRecord,
) -> ApiResult<atrium_contracts::tasks::TaskView> {
    use atrium_contracts::domain::{TaskKind as WireTaskKind, TaskStatus as WireTaskStatus};
    Ok(atrium_contracts::tasks::TaskView {
        id: TaskId::from_uuid(task.id),
        project_id: ProjectId::from_uuid(task.project_id),
        parent_id: task.parent_id.map(TaskId::from_uuid),
        team_id: task.team_id.map(atrium_contracts::ids::TeamId::from_uuid),
        required_capabilities: task.required_capabilities.clone(),
        depends_on_task_ids: task
            .depends_on_task_ids
            .iter()
            .copied()
            .map(TaskId::from_uuid)
            .collect(),
        title: task.title.clone(),
        description: (!task.description.is_empty()).then(|| task.description.clone()),
        kind: WireTaskKind::from(task.kind),
        status: WireTaskStatus::from(task.status),
        priority: task.priority,
        role_key: task.role_key.clone(),
        acceptance_criteria: task.acceptance_criteria.clone(),
        retry_guidance: task.retry_guidance.clone(),
        attempts_used: task.attempts_used,
        max_attempts: task.max_attempts,
        infrastructure_attempts: task.infra_attempts,
        last_feedback_signature: task.last_feedback_signature.clone(),
        same_signature_streak: task.same_signature_streak,
        needs_attention_reason: task.needs_attention_reason.clone(),
        branch_name: task.branch_name.clone(),
        autonomy_session_id: task
            .autonomy_session_id
            .map(atrium_contracts::ids::AutonomySessionId::from_uuid),
        autonomy_proposal_id: task
            .autonomy_proposal_id
            .map(atrium_contracts::ids::AutonomyProposalId::from_uuid),
        autonomy_scope: task.autonomy_scope.clone(),
        created_by: task.created_by.map(AccountId::from_uuid),
        created_by_name: None,
        pending_approver_id: task.pending_approver_id.map(AccountId::from_uuid),
        updated_by: task.updated_by.map(AccountId::from_uuid),
        revision: task.revision,
        created_at: timestamp_from_datetime(task.created_at)?,
        updated_at: timestamp_from_datetime(task.updated_at)?,
    })
}

/// Builds a graph view from core graph for tests/helpers.
#[allow(dead_code)]
pub(crate) fn graph_view_from_core(graph: &core_brief::BriefGraph) -> BriefGraphView {
    BriefGraphView {
        nodes: graph
            .nodes
            .iter()
            .cloned()
            .map(|node| BriefNodeView {
                id: node.id,
                kind: node.kind.into(),
                title: node.title,
                text: node.text,
                x: node.x,
                y: node.y,
                acceptance_criteria: node.acceptance_criteria,
                dependencies: node.dependencies,
                parent_node_id: node.parent_node_id,
                sketch_id: node.sketch_id,
            })
            .collect(),
        edges: graph
            .edges
            .iter()
            .cloned()
            .map(|edge| BriefEdgeView {
                id: edge.id,
                from: edge.from,
                to: edge.to,
                kind: edge.kind.into(),
                label: edge.label,
            })
            .collect(),
    }
}
