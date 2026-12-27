//! Metadata-only brief reads and manager-controlled designations.

use super::{
    Actor, ApiError, ApiResult, AppState, Capability, CursorPosition, ErrorCode, OffsetDateTime,
    Path, Postgres, Principal, READ_SCOPES, Request, RequestContext, Response, State, Transaction,
    Uuid, ValidationIssue, append_brief_event_in_tx, audit_brief_in_tx, authorize_project,
    body_validation_failed, brief_events, check_expected_revision, copy_brief_links_in_tx,
    database_error, datetime_from_micros, datetime_micros, decode_cursor, encode_cursor, json,
    json_ok, json_response_with_etag, lock_and_authorize_project, parse_if_match, parse_path_uuid,
    parse_query_pairs, parse_query_u32, query_validation_failed, read_json_body,
    reject_unknown_query, require_actor, single_query_value, timestamp_from_datetime,
};
use atrium_contracts::brief::{BriefIndexItem, BriefIndexPage, BriefStatus, ClassifyBriefRequest};
use sqlx::Row;
use sqlx::postgres::PgRow;

const COLUMNS: &str = "id, title, status, revision, created_at, updated_at, app_scope, \
                       has_journeys, is_primary, is_reference";

fn item(row: &PgRow) -> ApiResult<BriefIndexItem> {
    let decode = |_| ApiError::internal_error();
    let id: Uuid = row.try_get("id").map_err(decode)?;
    let revision: i64 = row.try_get("revision").map_err(decode)?;
    Ok(BriefIndexItem {
        id: id.to_string(),
        title: row.try_get("title").map_err(decode)?,
        status: BriefStatus::parse(row.try_get("status").map_err(decode)?)
            .ok_or_else(ApiError::internal_error)?,
        revision: u64::try_from(revision).map_err(|_| ApiError::internal_error())?,
        updated_at: timestamp_from_datetime(row.try_get("updated_at").map_err(decode)?)?,
        app_scope: row.try_get("app_scope").map_err(decode)?,
        has_journeys: row.try_get("has_journeys").map_err(decode)?,
        is_primary: row.try_get("is_primary").map_err(decode)?,
        is_reference: row.try_get("is_reference").map_err(decode)?,
    })
}

pub(super) async fn list(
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
    reject_unknown_query(&params, &["limit", "cursor"])?;
    let limit = parse_query_u32(&params, "limit")?.unwrap_or(50);
    if !(1..=200).contains(&limit) {
        return Err(query_validation_failed(vec![ValidationIssue::query(
            "/limit",
            "out_of_range",
            "Must be between 1 and 200.",
        )]));
    }
    let scope = format!("brief-index:v1:project={project_id}");
    let cursor = single_query_value(&params, "cursor")?
        .map(|raw| decode_cursor(raw, &scope))
        .transpose()?;
    let sql = format!(
        "SELECT {COLUMNS} FROM brief_documents
        WHERE project_id = $1 AND archived_at IS NULL
          AND ($2::timestamptz IS NULL OR (created_at, id) < ($2, $3))
        ORDER BY created_at DESC, id DESC LIMIT $4"
    );
    let mut rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(
            cursor
                .as_ref()
                .map(|pos| datetime_from_micros(pos.key))
                .transpose()?,
        )
        .bind(cursor.map(|pos| pos.id))
        .bind(i64::from(limit) + 1)
        .fetch_all(state.pool())
        .await
        .map_err(|error| database_error(&error))?;
    let next = if rows.len() > limit as usize {
        rows.pop();
        let last = rows.last().ok_or_else(ApiError::internal_error)?;
        Some(encode_cursor(
            &scope,
            CursorPosition {
                key: datetime_micros(
                    last.try_get("created_at")
                        .map_err(|_| ApiError::internal_error())?,
                )?,
                id: last.try_get("id").map_err(|_| ApiError::internal_error())?,
            },
        )?)
    } else {
        None
    };
    let items = rows.iter().map(item).collect::<ApiResult<Vec<_>>>()?;
    json_ok(&BriefIndexPage::new(items, next), None)
}

pub(super) async fn classify(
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
    let credential = super::MutationCredential::new(&principal, request.headers())?;
    let body: ClassifyBriefRequest = read_json_body(request).await?;
    let mut tx = state
        .pool()
        .begin()
        .await
        .map_err(|error| database_error(&error))?;
    // The project row serializes all promotions, including concurrent changes to different heads.
    lock_and_authorize_project(
        tx.as_mut(),
        &actor,
        project_id,
        Capability::ProjectUpdate,
        &["project:write"],
    )
    .await?;
    if body.is_primary && body.is_reference {
        return Err(body_validation_failed(vec![ValidationIssue::body(
            "/is_reference",
            "invalid_combination",
            "A reference cannot be primary.",
        )]));
    }
    let sql = format!(
        "SELECT {COLUMNS}, archived_at FROM brief_documents
        WHERE project_id = $1 AND id = $2 FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(brief_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
        .ok_or_else(ApiError::not_found)?;
    if row
        .try_get::<Option<OffsetDateTime>, _>("archived_at")
        .map_err(|_| ApiError::internal_error())?
        .is_some()
    {
        return Err(ApiError::new(
            ErrorCode::Conflict,
            "Brief is archived and read-only.",
        ));
    }
    let current = item(&row)?;
    check_expected_revision(Some(body.expected_revision), if_match, current.revision)?;
    if current.is_primary == body.is_primary && current.is_reference == body.is_reference {
        credential
            .check(&state, tx.as_mut(), project_id, Capability::ProjectUpdate)
            .await?;
        return json_response_with_etag(&current, current.revision);
    }
    let change = ClassificationChange {
        actor: &actor,
        context: &context,
        project_id,
        now: state.auth().now(),
    };
    if body.is_primary
        && let Some(previous) = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM brief_documents WHERE project_id = $1 AND is_primary FOR UPDATE",
        )
        .bind(project_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?
    {
        change.apply(&mut tx, previous, false, false).await?;
    }
    let result = change
        .apply(&mut tx, brief_id, body.is_primary, body.is_reference)
        .await?;
    credential
        .check(&state, tx.as_mut(), project_id, Capability::ProjectUpdate)
        .await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    json_response_with_etag(&result, result.revision)
}

struct ClassificationChange<'a> {
    actor: &'a Actor<'a>,
    context: &'a RequestContext,
    project_id: Uuid,
    now: OffsetDateTime,
}

impl ClassificationChange<'_> {
    async fn apply(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        brief_id: Uuid,
        primary: bool,
        reference: bool,
    ) -> ApiResult<BriefIndexItem> {
        let sql = format!(
            "UPDATE brief_documents SET is_primary = $3, is_reference = $4,
            revision = revision + 1, updated_by = $5, updated_at = $6
            WHERE project_id = $1 AND id = $2 RETURNING {COLUMNS}"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(self.project_id)
            .bind(brief_id)
            .bind(primary)
            .bind(reference)
            .bind(self.actor.account_id)
            .bind(self.now)
            .fetch_one(tx.as_mut())
            .await
            .map_err(|error| database_error(&error))?;
        let updated = item(&row)?;
        let revision = updated.revision;
        // Keep the content and original approval intact. Designations belong to the head:
        // restoring an old snapshot must never change them.
        sqlx::query(
            "INSERT INTO brief_revisions (id, brief_id, project_id, revision, schema_version,
            status, title, description, graph, sketches, workspace, created_by, created_at)
            SELECT $1, id, project_id, revision, schema_version, status, title, description,
                graph, sketches, workspace, updated_by, updated_at
            FROM brief_documents WHERE project_id = $2 AND id = $3",
        )
        .bind(Uuid::now_v7())
        .bind(self.project_id)
        .bind(brief_id)
        .execute(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
        copy_brief_links_in_tx(
            tx,
            brief_id,
            self.project_id,
            revision - 1,
            revision,
            Some(self.actor.account_id),
            self.now,
        )
        .await?;
        let metadata = json!({"revision":revision,"is_primary":primary,"is_reference":reference});
        append_brief_event_in_tx(
            tx,
            brief_events::BRIEF_CLASSIFIED,
            self.project_id,
            brief_id,
            revision,
            self.actor.queue_actor(),
            metadata.clone(),
            self.now,
        )
        .await?;
        audit_brief_in_tx(
            tx,
            self.context,
            self.project_id,
            self.actor,
            brief_events::BRIEF_CLASSIFIED,
            "brief",
            brief_id,
            metadata,
        )
        .await?;
        Ok(updated)
    }
}
