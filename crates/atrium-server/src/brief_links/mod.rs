//! Brief knowledge/visual links and human review/approval flow (P8-02).
//!
//! Routes (under `/api/v1/projects/{project_id}/briefs/{brief_id}`):
//! - `GET/POST /links`, `DELETE /links/{link_id}`
//! - `POST /review/submit`, `POST /review/approve`, `POST /review/request-changes`
//! - `GET /reviews`
//!
//! Knowledge documents are referenced only within the same project and are never activated or
//! mutated here; proposed documents stay visibly proposed. Visual capture/round links are
//! access-checked in the same project. Review decisions are human-only (session or PAT with
//! `task:write`); approved revisions are immutable snapshots.
#![allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::similar_names
)]

use atrium_contracts::brief::{BriefDocumentView, BriefStatus, brief_events};
use atrium_contracts::brief_links::{
    BriefLinkKindView, BriefLinkPage, BriefLinkView, BriefReviewActionView,
    BriefReviewDecisionRequest, BriefReviewPage, BriefReviewView, CreateBriefLinkRequest,
    SubmitBriefReviewRequest,
};
use atrium_contracts::ids::{AccountId, ProjectId};
use atrium_contracts::knowledge::KnowledgeDocumentStatus;
use atrium_contracts::validation::ValidationIssue;
use axum::Router;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::AppState;
use crate::api::access::{
    Actor, MutationCredential, authorize_project, lock_and_authorize_project, require_actor,
};
use crate::api::http::{
    body_validation_failed, check_expected_revision, database_error, json_ok, parse_if_match,
    parse_path_uuid, parse_query_pairs, parse_query_u32, query_validation_failed, read_json_body,
    read_json_body_or_default, reject_unknown_query, timestamp_from_datetime, validate_body,
};
use crate::auth::{Principal, RequestContext};
use crate::authz::{AccessPolicy, Capability};
use crate::brief::{
    append_brief_event_in_tx, audit_brief_in_tx, commit_document, copy_brief_links_in_tx,
    insert_review_in_tx, insert_revision_in_tx, load_brief_in_tx, lock_brief_in_tx,
};
use crate::error::{ApiError, ApiResult, ErrorCode};

const READ_SCOPES: &[&str] = &["task:read", "project:read"];
const WRITE_SCOPES: &[&str] = &["task:write"];

/// Returns the brief links/review router merged by [`crate::build_router`].
pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/links",
            get(list_links).post(create_link),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/links/{link_id}",
            delete(delete_link),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/review/submit",
            post(submit_review),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/review/approve",
            post(approve_review),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/review/request-changes",
            post(request_changes_review),
        )
        .route(
            "/api/v1/projects/{project_id}/briefs/{brief_id}/reviews",
            get(list_reviews),
        )
        .layer(axum::middleware::from_fn(
            crate::auth::request_context_middleware,
        ))
}

struct LinkRow {
    id: Uuid,
    brief_id: Uuid,
    revision: u64,
    kind: BriefLinkKindView,
    target_id: Uuid,
    created_by: Option<Uuid>,
    created_at: OffsetDateTime,
}

fn sanitize_plain(value: &str, max: usize) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '<' && *ch != '>')
        .take(max)
        .collect()
}

fn parse_link_kind(raw: &str) -> Option<BriefLinkKindView> {
    BriefLinkKindView::parse(raw)
}

async fn manager_view(
    conn: &mut PgConnection,
    actor: &Actor<'_>,
    project_id: Uuid,
) -> ApiResult<bool> {
    if AccessPolicy::is_global_admin(actor.global_role) {
        return Ok(true);
    }
    let role: Option<String> = sqlx::query_scalar(
        "SELECT role FROM project_memberships WHERE project_id = $1 AND account_id = $2",
    )
    .bind(project_id)
    .bind(actor.account_id)
    .fetch_optional(conn)
    .await
    .map_err(|error| database_error(&error))?;
    Ok(role.as_deref() == Some("manager"))
}

fn knowledge_visible(
    status: &str,
    created_by: Option<Uuid>,
    account_id: Uuid,
    is_manager: bool,
) -> bool {
    if matches!(status, "proposed" | "rejected") {
        is_manager || created_by == Some(account_id)
    } else {
        true
    }
}

struct KnowledgeTargetRow {
    status: String,
    title: String,
    summary: Option<String>,
    body: String,
    version: i64,
    created_by: Option<Uuid>,
}

async fn load_knowledge_target(
    conn: &mut PgConnection,
    project_id: Uuid,
    target_id: Uuid,
) -> ApiResult<Option<KnowledgeTargetRow>> {
    let row = sqlx::query(
        "SELECT status, title, summary, body, version, created_by FROM knowledge_documents \
         WHERE id = $1 AND project_id = $2",
    )
    .bind(target_id)
    .bind(project_id)
    .fetch_optional(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(KnowledgeTargetRow {
        status: row
            .try_get("status")
            .map_err(|_| ApiError::internal_error())?,
        title: row
            .try_get("title")
            .map_err(|_| ApiError::internal_error())?,
        summary: row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?,
        body: row
            .try_get("body")
            .map_err(|_| ApiError::internal_error())?,
        version: i64::from(
            row.try_get::<i32, _>("version")
                .map_err(|_| ApiError::internal_error())?,
        ),
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

struct CaptureTargetRow {
    kind: String,
    summary: Option<String>,
    page_title: Option<String>,
}

async fn load_capture_target(
    conn: &mut PgConnection,
    project_id: Uuid,
    target_id: Uuid,
) -> ApiResult<Option<CaptureTargetRow>> {
    let row = sqlx::query(
        "SELECT kind, summary, page_title FROM visual_captures WHERE id = $1 AND project_id = $2",
    )
    .bind(target_id)
    .bind(project_id)
    .fetch_optional(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(CaptureTargetRow {
        kind: row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?,
        summary: row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?,
        page_title: row
            .try_get("page_title")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

struct RoundTargetRow {
    kind: String,
    summary: Option<String>,
    round_number: i32,
}

async fn load_round_target(
    conn: &mut PgConnection,
    project_id: Uuid,
    target_id: Uuid,
) -> ApiResult<Option<RoundTargetRow>> {
    let row = sqlx::query(
        "SELECT kind, summary, round_number FROM visual_rounds WHERE id = $1 AND project_id = $2",
    )
    .bind(target_id)
    .bind(project_id)
    .fetch_optional(conn)
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(RoundTargetRow {
        kind: row
            .try_get("kind")
            .map_err(|_| ApiError::internal_error())?,
        summary: row
            .try_get("summary")
            .map_err(|_| ApiError::internal_error())?,
        round_number: row
            .try_get("round_number")
            .map_err(|_| ApiError::internal_error())?,
    }))
}

async fn build_link_view(
    conn: &mut PgConnection,
    row: &LinkRow,
    project_id: Uuid,
    account_id: Uuid,
    is_manager: bool,
) -> ApiResult<BriefLinkView> {
    let mut view = BriefLinkView {
        id: row.id.to_string(),
        brief_id: row.brief_id.to_string(),
        revision: row.revision,
        kind: row.kind,
        target_id: row.target_id.to_string(),
        target_status: None,
        target_title: None,
        target_excerpt: None,
        target_revision: None,
        broken: true,
        created_by: row.created_by.map(AccountId::from_uuid),
        created_at: timestamp_from_datetime(row.created_at)?,
    };
    match row.kind {
        BriefLinkKindView::KnowledgeDocument => {
            if let Some(target) = load_knowledge_target(conn, project_id, row.target_id).await?
                && knowledge_visible(&target.status, target.created_by, account_id, is_manager)
            {
                view.target_status = KnowledgeDocumentStatus::parse(&target.status);
                view.target_title = Some(sanitize_plain(&target.title, 200));
                let excerpt = target
                    .summary
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or(&target.body);
                view.target_excerpt = Some(sanitize_plain(excerpt, 300));
                view.target_revision = u64::try_from(target.version).ok();
                view.broken = false;
            }
        }
        BriefLinkKindView::Capture => {
            if let Some(target) = load_capture_target(conn, project_id, row.target_id).await? {
                view.target_title = Some(sanitize_plain(
                    target
                        .page_title
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or(&target.kind),
                    200,
                ));
                if let Some(summary) = target.summary.as_deref() {
                    view.target_excerpt = Some(sanitize_plain(summary, 300));
                }
                view.broken = false;
            }
        }
        BriefLinkKindView::Round => {
            if let Some(target) = load_round_target(conn, project_id, row.target_id).await? {
                view.target_title =
                    Some(format!("Round #{} ({})", target.round_number, target.kind));
                if let Some(summary) = target.summary.as_deref() {
                    view.target_excerpt = Some(sanitize_plain(summary, 300));
                }
                view.target_revision = u64::try_from(target.round_number).ok();
                view.broken = false;
            }
        }
    }
    Ok(view)
}

fn map_link_row(row: &PgRow) -> ApiResult<LinkRow> {
    let kind_raw: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    let kind = parse_link_kind(&kind_raw).ok_or_else(ApiError::internal_error)?;
    let revision: i64 = row
        .try_get("revision")
        .map_err(|_| ApiError::internal_error())?;
    Ok(LinkRow {
        id: row.try_get("id").map_err(|_| ApiError::internal_error())?,
        brief_id: row
            .try_get("brief_id")
            .map_err(|_| ApiError::internal_error())?,
        revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
        kind,
        target_id: row
            .try_get("target_id")
            .map_err(|_| ApiError::internal_error())?,
        created_by: row
            .try_get("created_by")
            .map_err(|_| ApiError::internal_error())?,
        created_at: row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?,
    })
}

fn json_with_etag<T: serde::Serialize>(body: &T, revision: u64) -> ApiResult<Response> {
    let mut response = (StatusCode::OK, axum::Json(body)).into_response();
    let etag = HeaderValue::from_str(&atrium_contracts::common::weak_etag(revision))
        .map_err(|_| ApiError::internal_error())?;
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

async fn list_links(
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
        crate::authz::Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let mut connection = state
        .pool()
        .acquire()
        .await
        .map_err(|error| database_error(&error))?;
    let record = load_brief_in_tx(&mut connection, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let revision_i64 = i64::try_from(record.revision).map_err(|_| ApiError::internal_error())?;
    let rows = sqlx::query(
        "SELECT id, brief_id, revision, kind, target_id, created_by, created_at \
         FROM brief_links WHERE brief_id = $1 AND revision = $2 \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(brief_id)
    .bind(revision_i64)
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| database_error(&error))?;
    let is_manager = manager_view(&mut connection, &actor, project_id).await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let link_row = map_link_row(row)?;
        items.push(
            build_link_view(
                &mut connection,
                &link_row,
                project_id,
                actor.account_id,
                is_manager,
            )
            .await?,
        );
    }
    json_ok(&BriefLinkPage::new(items, None), None)
}

async fn create_link(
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
        crate::authz::Capability::TaskWrite,
        WRITE_SCOPES,
    )
    .await?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: CreateBriefLinkRequest = read_json_body(request).await?;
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
    if matches!(record.status, BriefStatus::InReview | BriefStatus::Approved) {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is locked for review; open a new revision to edit links.",
        ));
    }
    let target_id = Uuid::parse_str(&body.target_id).map_err(|_| ApiError::not_found())?;
    let is_manager = manager_view(tx.as_mut(), &actor, project_id).await?;
    let (target_status, target_revision, target_title, target_excerpt): (
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
    ) = match body.kind {
        BriefLinkKindView::KnowledgeDocument => {
            let Some(target) = load_knowledge_target(tx.as_mut(), project_id, target_id).await?
            else {
                return Err(ApiError::not_found());
            };
            if !knowledge_visible(
                &target.status,
                target.created_by,
                actor.account_id,
                is_manager,
            ) {
                return Err(ApiError::not_found());
            }
            let excerpt = target
                .summary
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(&target.body);
            (
                Some(target.status),
                Some(target.version),
                Some(sanitize_plain(&target.title, 200)),
                Some(sanitize_plain(excerpt, 300)),
            )
        }
        BriefLinkKindView::Capture => {
            let Some(target) = load_capture_target(tx.as_mut(), project_id, target_id).await?
            else {
                return Err(ApiError::not_found());
            };
            (
                None,
                None,
                Some(sanitize_plain(
                    target
                        .page_title
                        .as_deref()
                        .filter(|value| !value.trim().is_empty())
                        .unwrap_or(&target.kind),
                    200,
                )),
                target.summary.map(|summary| sanitize_plain(&summary, 300)),
            )
        }
        BriefLinkKindView::Round => {
            let Some(target) = load_round_target(tx.as_mut(), project_id, target_id).await? else {
                return Err(ApiError::not_found());
            };
            (
                None,
                Some(i64::from(target.round_number)),
                Some(format!("Round #{} ({})", target.round_number, target.kind)),
                target.summary.map(|summary| sanitize_plain(&summary, 300)),
            )
        }
    };
    let revision_i64 = i64::try_from(record.revision).map_err(|_| ApiError::internal_error())?;
    let existing = sqlx::query(
        "SELECT id, brief_id, revision, kind, target_id, created_by, created_at \
         FROM brief_links WHERE brief_id = $1 AND revision = $2 AND kind = $3 AND target_id = $4",
    )
    .bind(brief_id)
    .bind(revision_i64)
    .bind(body.kind.as_str())
    .bind(target_id)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let now = state.auth().now();
    let link_row = if let Some(row) = existing {
        map_link_row(&row)?
    } else {
        let link_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO brief_links (id, brief_id, project_id, revision, kind, target_id, \
         target_status, target_revision, target_title, target_excerpt, created_by, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(link_id)
        .bind(brief_id)
        .bind(project_id)
        .bind(revision_i64)
        .bind(body.kind.as_str())
        .bind(target_id)
        .bind(&target_status)
        .bind(target_revision)
        .bind(&target_title)
        .bind(&target_excerpt)
        .bind(actor.account_id)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_LINK_CHANGED,
        project_id,
        brief_id,
        record.revision,
        actor.queue_actor(),
        json!({"action": "added", "kind": body.kind.as_str(), "target_id": target_id.to_string()}),
        now,
    )
    .await?;
        audit_brief_in_tx(
            &mut tx,
            &context,
            project_id,
            &actor,
            "brief.link_added",
            "brief",
            brief_id,
            json!({"kind": body.kind.as_str(), "target_id": target_id.to_string()}),
        )
        .await?;
        LinkRow {
            id: link_id,
            brief_id,
            revision: record.revision,
            kind: body.kind,
            target_id,
            created_by: Some(actor.account_id),
            created_at: now,
        }
    };
    let view = build_link_view(
        tx.as_mut(),
        &link_row,
        project_id,
        actor.account_id,
        is_manager,
    )
    .await?;
    credential
        .check(&state, tx.as_mut(), project_id, Capability::TaskWrite)
        .await?;
    if view.broken || (is_manager && !manager_view(tx.as_mut(), &actor, project_id).await?) {
        return Err(ApiError::not_found());
    }
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_ok(&view, Some(record.revision))
}

async fn delete_link(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id, link_id)): Path<(String, String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let actor = require_actor(&principal)?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let if_match = parse_if_match(request.headers())?;
    let project_id = parse_path_uuid(&project_id)?;
    let brief_id = parse_path_uuid(&brief_id)?;
    let link_id = parse_path_uuid(&link_id)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        crate::authz::Capability::TaskWrite,
        WRITE_SCOPES,
    )
    .await?;
    let record = lock_brief_in_tx(&mut tx, project_id, brief_id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    if record.archived_at.is_some() {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    if matches!(record.status, BriefStatus::InReview | BriefStatus::Approved) {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is locked for review; open a new revision to edit links.",
        ));
    }
    check_expected_revision(None, if_match, record.revision)?;
    let row = sqlx::query(
        "DELETE FROM brief_links WHERE id = $1 AND brief_id = $2 AND project_id = $3 \
          AND revision = $4 RETURNING kind, target_id",
    )
    .bind(link_id)
    .bind(brief_id)
    .bind(project_id)
    .bind(i64::try_from(record.revision).map_err(|_| ApiError::internal_error())?)
    .fetch_optional(tx.as_mut())
    .await
    .map_err(|error| database_error(&error))?;
    let Some(row) = row else {
        return Err(ApiError::not_found());
    };
    let kind: String = row
        .try_get("kind")
        .map_err(|_| ApiError::internal_error())?;
    let target_id: Uuid = row
        .try_get("target_id")
        .map_err(|_| ApiError::internal_error())?;
    let now = state.auth().now();
    append_brief_event_in_tx(
        &mut tx,
        brief_events::BRIEF_LINK_CHANGED,
        project_id,
        brief_id,
        record.revision,
        actor.queue_actor(),
        json!({"action": "removed", "kind": kind, "target_id": target_id.to_string()}),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        "brief.link_removed",
        "brief",
        brief_id,
        json!({"kind": kind, "target_id": target_id.to_string()}),
    )
    .await?;
    credential
        .check(&state, tx.as_mut(), project_id, Capability::TaskWrite)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

struct ReviewTransitionInput<'a> {
    action: BriefReviewActionView,
    feedback: Option<String>,
    credential: MutationCredential<'a>,
}

#[allow(clippy::too_many_lines)]
async fn apply_review_transition(
    state: &AppState,
    principal: &Principal,
    project_id_raw: &str,
    brief_id_raw: &str,
    context: RequestContext,
    if_match: Option<u64>,
    expected_revision: Option<u64>,
    input: ReviewTransitionInput<'_>,
) -> ApiResult<BriefDocumentView> {
    let actor = require_actor(principal)?;
    let project_id = parse_path_uuid(project_id_raw)?;
    let brief_id = parse_path_uuid(brief_id_raw)?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        crate::authz::Capability::TaskWrite,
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
    check_expected_revision(expected_revision, if_match, current.revision)?;
    match input.action {
        BriefReviewActionView::Submitted => {
            if current.status == BriefStatus::InReview {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Brief is already in review.",
                ));
            }
            if current.status == BriefStatus::Approved {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Brief is approved; open a new revision before submitting.",
                ));
            }
        }
        BriefReviewActionView::Approved | BriefReviewActionView::ChangesRequested => {
            if current.status != BriefStatus::InReview {
                return Err(ApiError::new(
                    ErrorCode::Conflict,
                    "Brief must be in review for a review decision.",
                ));
            }
        }
        BriefReviewActionView::NewRevision => {
            return Err(ApiError::internal_error());
        }
    }
    let new_status = match input.action {
        BriefReviewActionView::Submitted => BriefStatus::InReview,
        BriefReviewActionView::Approved => BriefStatus::Approved,
        BriefReviewActionView::ChangesRequested => BriefStatus::ChangesRequested,
        BriefReviewActionView::NewRevision => BriefStatus::Draft,
    };
    let new_revision = current
        .revision
        .checked_add(1)
        .ok_or_else(ApiError::internal_error)?;
    let revision_i64 = i64::try_from(new_revision).map_err(|_| ApiError::internal_error())?;
    let now = state.auth().now();
    if new_status == BriefStatus::Approved {
        sqlx::query(
            "UPDATE brief_documents SET status = $1, revision = $2, approved_revision = $2, \
             approved_by = $3, approved_at = $4, updated_by = $3, updated_at = $4 WHERE id = $5",
        )
        .bind(new_status.as_str())
        .bind(revision_i64)
        .bind(actor.account_id)
        .bind(now)
        .bind(brief_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    } else {
        sqlx::query(
            "UPDATE brief_documents SET status = $1, revision = $2, approved_revision = NULL, \
             approved_by = NULL, approved_at = NULL, updated_by = $3, updated_at = $4 WHERE id = $5",
        )
        .bind(new_status.as_str())
        .bind(revision_i64)
        .bind(actor.account_id)
        .bind(now)
        .bind(brief_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    }
    insert_revision_in_tx(
        &mut tx,
        brief_id,
        project_id,
        new_revision,
        current.schema_version,
        new_status,
        &current.content,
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
        input.action.as_str(),
        input.feedback.as_deref(),
        Some(actor.account_id),
        actor
            .principal
            .token_id
            .map(atrium_contracts::PatId::as_uuid),
        now,
    )
    .await?;
    let (event_type, audit_action) = match input.action {
        BriefReviewActionView::Submitted => (brief_events::BRIEF_SUBMITTED, "brief.submitted"),
        BriefReviewActionView::Approved => (brief_events::BRIEF_APPROVED, "brief.approved"),
        BriefReviewActionView::ChangesRequested => (
            brief_events::BRIEF_CHANGES_REQUESTED,
            "brief.changes_requested",
        ),
        BriefReviewActionView::NewRevision => (brief_events::BRIEF_UPDATED, "brief.updated"),
    };
    append_brief_event_in_tx(
        &mut tx,
        event_type,
        project_id,
        brief_id,
        new_revision,
        actor.queue_actor(),
        json!({
            "revision": new_revision,
            "status": new_status.as_str(),
            "has_feedback": input.feedback.is_some(),
        }),
        now,
    )
    .await?;
    audit_brief_in_tx(
        &mut tx,
        &context,
        project_id,
        &actor,
        audit_action,
        "brief",
        brief_id,
        json!({"revision": new_revision, "status": new_status.as_str()}),
    )
    .await?;
    commit_document(state, tx, &input.credential, project_id, brief_id).await
}

async fn submit_review(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: SubmitBriefReviewRequest = read_json_body_or_default(request).await?;
    if body
        .note
        .as_deref()
        .is_some_and(|note| note.chars().count() > 4000)
    {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/note",
            "too_long",
            "Must be at most 4000 characters.",
        )]));
    }
    let feedback = body
        .note
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let view = apply_review_transition(
        &state,
        &principal,
        &project_id,
        &brief_id,
        context,
        if_match,
        body.expected_revision,
        ReviewTransitionInput {
            action: BriefReviewActionView::Submitted,
            feedback,
            credential,
        },
    )
    .await?;
    json_with_etag(&view, view.revision)
}

async fn approve_review(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: BriefReviewDecisionRequest = read_json_body_or_default(request).await?;
    validate_body(&body)?;
    let feedback = body
        .feedback
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let view = apply_review_transition(
        &state,
        &principal,
        &project_id,
        &brief_id,
        context,
        if_match,
        body.expected_revision,
        ReviewTransitionInput {
            action: BriefReviewActionView::Approved,
            feedback,
            credential,
        },
    )
    .await?;
    json_with_etag(&view, view.revision)
}

async fn request_changes_review(
    State(state): State<AppState>,
    principal: Principal,
    Path((project_id, brief_id)): Path<(String, String)>,
    context: RequestContext,
    request: Request,
) -> ApiResult<Response> {
    let if_match = parse_if_match(request.headers())?;
    let credential = MutationCredential::new(&principal, request.headers())?;
    let body: BriefReviewDecisionRequest = read_json_body_or_default(request).await?;
    validate_body(&body)?;
    let feedback = body
        .feedback
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if feedback.is_none() {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/feedback",
            "required",
            "Feedback is required when requesting changes.",
        )]));
    }
    let view = apply_review_transition(
        &state,
        &principal,
        &project_id,
        &brief_id,
        context,
        if_match,
        body.expected_revision,
        ReviewTransitionInput {
            action: BriefReviewActionView::ChangesRequested,
            feedback,
            credential,
        },
    )
    .await?;
    json_with_etag(&view, view.revision)
}

async fn list_reviews(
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
        crate::authz::Capability::TaskRead,
        READ_SCOPES,
    )
    .await?;
    let record = {
        let mut connection = state
            .pool()
            .acquire()
            .await
            .map_err(|error| database_error(&error))?;
        load_brief_in_tx(&mut connection, project_id, brief_id)
            .await?
            .ok_or_else(ApiError::not_found)?
    };
    let params = parse_query_pairs(request.uri());
    reject_unknown_query(&params, &["limit"])?;
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(100);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let rows = sqlx::query(
        "SELECT id, brief_id, project_id, revision, action, feedback, actor_account_id, created_at \
         FROM brief_reviews WHERE brief_id = $1 AND project_id = $2 \
         ORDER BY created_at ASC, id ASC LIMIT $3",
    )
    .bind(record.id)
    .bind(project_id)
    .bind(i64::from(limit))
    .fetch_all(state.pool())
    .await
    .map_err(|error| database_error(&error))?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        let action_raw: String = row
            .try_get("action")
            .map_err(|_| ApiError::internal_error())?;
        let action =
            BriefReviewActionView::parse(&action_raw).ok_or_else(ApiError::internal_error)?;
        let revision: i64 = row
            .try_get("revision")
            .map_err(|_| ApiError::internal_error())?;
        let created_at: OffsetDateTime = row
            .try_get("created_at")
            .map_err(|_| ApiError::internal_error())?;
        items.push(BriefReviewView {
            id: row
                .try_get::<Uuid, _>("id")
                .map_err(|_| ApiError::internal_error())?
                .to_string(),
            brief_id: brief_id.to_string(),
            project_id: ProjectId::from_uuid(project_id),
            revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
            action,
            feedback: row
                .try_get("feedback")
                .map_err(|_| ApiError::internal_error())?,
            actor_account_id: row
                .try_get::<Option<Uuid>, _>("actor_account_id")
                .map_err(|_| ApiError::internal_error())?
                .map(AccountId::from_uuid),
            created_at: timestamp_from_datetime(created_at)?,
        });
    }
    json_ok(&BriefReviewPage::new(items, None), None)
}
