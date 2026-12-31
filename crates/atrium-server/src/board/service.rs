//! Read-only board snapshot queries over PostgreSQL (P3-03).
//!
//! Every board request reads one repeatable-read snapshot transaction: project-scoped tasks are
//! loaded in a single query (bounded, no N+1), echoed through the pure `atrium-core::board`
//! projection, and paired with the latest project stream event sequence from the same snapshot.
//! Counts, cards, expansion and pagination therefore all describe one consistent state.

use std::collections::{BTreeSet, HashMap};

use crate::api::team_scope::latest_project_seq_in_tx;
use atrium_contracts::board::{
    BoardCardView, BoardChildPageView, BoardChildView, BoardQuery, BoardSnapshotView, BoardTab,
    BoardTabCounts,
};
use atrium_contracts::common::DEFAULT_PAGE_LIMIT;
use atrium_contracts::ids::{AccountId, TaskId};
use atrium_contracts::time::Timestamp;
use atrium_contracts::validation::Validate;
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::api::access::map_queue_error;
use crate::api::http::{
    CursorPosition, database_error, decode_cursor, encode_cursor, internal_error,
    query_validation_failed, timestamp_from_datetime,
};
use crate::error::ApiResult;
use crate::queue::TaskRecord;
use crate::queue::rows::{TASK_AUTHOR_JOIN, TASK_COLUMNS, map_task_row};
use crate::visual::service::attention;

// Both queries use $3 for the caller's allowed teams. Count prerequisites in the
// snapshot, independent of pagination, search, and the optional team filter.
const PENDING_DEPENDENCIES: &str =
    "(SELECT count(*) FROM task_dependencies td JOIN tasks dep ON dep.id=td.depends_on_task_id
      WHERE td.task_id=tasks.id AND td.project_id=tasks.project_id AND dep.project_id=tasks.project_id
        AND dep.status<>'done' AND dep.deleted_at IS NULL AND dep.kind<>'design_study'
        AND ($3::uuid[] IS NULL OR dep.team_id=ANY($3))) AS pending_dependency_count";

// Keep display-only data outside the pure board projection.
struct CardDetails {
    created_by_name: Option<String>,
    pending_approver_id: Option<AccountId>,
    pending_dependency_count: u32,
}

fn board_records<T>(
    rows: &[sqlx::postgres::PgRow],
    project: fn(TaskRecord) -> ApiResult<T>,
) -> ApiResult<(Vec<T>, HashMap<Uuid, CardDetails>)> {
    let mut tasks = Vec::with_capacity(rows.len());
    let mut submissions = HashMap::with_capacity(rows.len());
    let redaction = atrium_core::redaction::RedactionConfig::default();
    for row in rows {
        let mut record = map_task_row(row).map_err(map_queue_error)?;
        record.needs_attention_reason =
            attention::project(&record, row, &redaction)?.board_reason()?;
        submissions.insert(
            record.id,
            CardDetails {
                pending_dependency_count: u32::try_from(
                    row.try_get::<i64, _>("pending_dependency_count")
                        .map_err(|error| database_error(&error))?,
                )
                .unwrap_or(u32::MAX),
                created_by_name: row
                    .try_get("created_by_name")
                    .map_err(|error| database_error(&error))?,
                pending_approver_id: record.pending_approver_id.map(AccountId::from_uuid),
            },
        );
        tasks.push(project(record)?);
    }
    Ok((tasks, submissions))
}

/// Loads a board snapshot in its own repeatable-read read-only transaction.
///
/// The HTTP handler authorizes the actor in the same transaction and calls
/// [`load_board_snapshot_in_tx`] directly; this wrapper is the public service entry point for
/// non-HTTP consumers and repository tests.
///
/// # Errors
///
/// Returns the shared API error envelope for validation, cursor, database or corrupt-row
/// failures.
pub async fn load_board_snapshot(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    query: &BoardQuery,
    server_time: Timestamp,
) -> ApiResult<BoardSnapshotView> {
    load_scoped_board(pool, project_id, query, server_time, None).await
}

pub(crate) async fn load_scoped_board(
    pool: &sqlx::PgPool,
    project_id: Uuid,
    query: &BoardQuery,
    server_time: Timestamp,
    teams: Option<&[Uuid]>,
) -> ApiResult<BoardSnapshotView> {
    let mut tx = pool.begin().await.map_err(|error| database_error(&error))?;
    set_repeatable_read_read_only(&mut tx).await?;
    let snapshot = scoped_board_in_tx(&mut tx, project_id, query, server_time, teams).await?;
    tx.commit().await.map_err(|error| database_error(&error))?;
    Ok(snapshot)
}

/// Loads a board snapshot using an existing repeatable-read transaction.
///
/// # Errors
///
/// Returns the shared API error envelope for validation, cursor, database or corrupt-row
/// failures.
pub async fn load_board_snapshot_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    query: &BoardQuery,
    server_time: Timestamp,
) -> ApiResult<BoardSnapshotView> {
    scoped_board_in_tx(tx, project_id, query, server_time, None).await
}

pub(super) async fn scoped_board_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    query: &BoardQuery,
    server_time: Timestamp,
    teams: Option<&[Uuid]>,
) -> ApiResult<BoardSnapshotView> {
    query.validate().map_err(query_validation_failed)?;
    let scope = board_scope(project_id, query);
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| decode_cursor(raw, &scope).map(cursor_from_position))
        .transpose()?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_LIMIT);

    let sql = format!(
        "SELECT {TASK_COLUMNS}, created_by_name, {PENDING_DEPENDENCIES}, {} FROM tasks {TASK_AUTHOR_JOIN} {} \
         WHERE project_id = $1 AND deleted_at IS NULL AND kind <> 'design_study' \
           AND ($2::uuid IS NULL OR team_id=$2) \
           AND ($3::uuid[] IS NULL OR team_id=ANY($3)) ORDER BY id ASC",
        attention::COLUMNS,
        attention::joins("$3")
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(query.team_id.map(atrium_contracts::ids::TeamId::as_uuid))
        .bind(teams)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let (tasks, submissions) = board_records(&rows, board_task_from_record)?;

    let as_of_seq = latest_project_seq_in_tx(tx.as_mut(), project_id, teams).await?;
    let core_query = core_query(query);
    let meta = atrium_core::board::BoardSnapshotMeta {
        project_id: atrium_core::ProjectId::from(project_id),
        revision: as_of_seq,
        as_of_seq,
    };
    let projection = atrium_core::board::project_board(&tasks, &core_query, meta);
    let counts = tab_counts_view(projection.tab_counts);
    let total_count = projection.total_count;

    let page = atrium_core::board::paginate_cards(projection.cards, cursor, limit);
    let items = page
        .items
        .into_iter()
        .map(|card| board_card_view(card, &submissions))
        .collect::<ApiResult<Vec<_>>>()?;
    let next_cursor = page
        .next_cursor
        .map(|cursor| {
            encode_cursor(
                &scope,
                CursorPosition {
                    key: cursor.created_at_ms,
                    id: cursor.id.as_uuid(),
                },
            )
        })
        .transpose()?;

    Ok(BoardSnapshotView {
        project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
        revision: as_of_seq,
        as_of_seq,
        server_time,
        counts,
        total_count,
        items,
        next_cursor,
        has_more: page.has_more,
    })
}

/// Loads one page of a task's direct children using an existing snapshot transaction.
///
/// # Errors
///
/// Returns the shared API error envelope for cursor, database or corrupt-row failures.
pub async fn load_task_children_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    limit: u32,
    cursor: Option<&str>,
    server_time: Timestamp,
) -> ApiResult<BoardChildPageView> {
    scoped_children_in_tx(tx, project_id, task_id, limit, cursor, server_time, None).await
}

pub(super) async fn scoped_children_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    project_id: Uuid,
    task_id: Uuid,
    limit: u32,
    cursor: Option<&str>,
    server_time: Timestamp,
    teams: Option<&[Uuid]>,
) -> ApiResult<BoardChildPageView> {
    let scope = children_scope(project_id, task_id);
    let cursor = cursor
        .map(|raw| decode_cursor(raw, &scope).map(cursor_from_position))
        .transpose()?;

    let sql = format!(
        "SELECT {TASK_COLUMNS}, created_by_name, {PENDING_DEPENDENCIES}, {} FROM tasks {TASK_AUTHOR_JOIN} {} \
         WHERE project_id = $1 AND parent_id = $2 \
         AND ($3::uuid[] IS NULL OR team_id=ANY($3)) \
         AND deleted_at IS NULL AND kind <> 'design_study' ORDER BY id ASC",
        attention::COLUMNS,
        attention::joins("$3")
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .bind(task_id)
        .bind(teams)
        .fetch_all(tx.as_mut())
        .await
        .map_err(|error| database_error(&error))?;
    let (mut children, submissions) = board_records(&rows, board_child_from_record)?;
    children.sort_by(|left, right| {
        left.created_at_ms
            .cmp(&right.created_at_ms)
            .then_with(|| left.id.cmp(&right.id))
    });
    let total_count = u32::try_from(children.len()).unwrap_or(u32::MAX);
    let as_of_seq = latest_project_seq_in_tx(tx.as_mut(), project_id, teams).await?;
    let page = atrium_core::board::paginate_children(children, cursor, limit);
    let items = page
        .items
        .into_iter()
        .map(|child| board_child_view(child, &submissions))
        .collect::<ApiResult<Vec<_>>>()?;
    let next_cursor = page
        .next_cursor
        .map(|cursor| {
            encode_cursor(
                &scope,
                CursorPosition {
                    key: cursor.created_at_ms,
                    id: cursor.id.as_uuid(),
                },
            )
        })
        .transpose()?;
    Ok(BoardChildPageView {
        task_id: TaskId::from_uuid(task_id),
        project_id: atrium_contracts::ids::ProjectId::from_uuid(project_id),
        revision: as_of_seq,
        as_of_seq,
        server_time,
        total_count,
        items,
        next_cursor,
        has_more: page.has_more,
    })
}

/// Sets the current transaction to repeatable-read and read-only before its first query.
///
/// # Errors
///
/// Returns a generic internal error envelope when PostgreSQL rejects the transaction mode.
pub async fn set_repeatable_read_read_only(tx: &mut Transaction<'_, Postgres>) -> ApiResult<()> {
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(tx.as_mut())
        .await
        .map(|_| ())
        .map_err(|error| database_error(&error))
}

fn tab_counts_view(counts: atrium_core::board::BoardTabCounts) -> BoardTabCounts {
    BoardTabCounts {
        backlog: counts.backlog,
        queued: counts.queued,
        in_progress: counts.in_progress,
        failed: counts.failed,
        done: counts.done,
        cancelled: counts.cancelled,
        total: counts.total,
    }
}

fn core_query(query: &BoardQuery) -> atrium_core::board::BoardQuery {
    atrium_core::board::BoardQuery {
        tab: query.tab.map(Into::into),
        status: query.status.iter().map(|status| (*status).into()).collect(),
        kind: query.kind.iter().map(|kind| (*kind).into()).collect(),
        priority: query.priority,
        q: query.q.clone(),
        expanded: query
            .expanded
            .iter()
            .map(|id| atrium_core::TaskId::from(id.as_uuid()))
            .collect(),
        include_cancelled: query.include_cancelled,
    }
}

fn board_scope(project_id: Uuid, query: &BoardQuery) -> String {
    let tab = query.tab.map_or("", BoardTab::as_str);
    let statuses: BTreeSet<&str> = query.status.iter().map(|status| status.as_str()).collect();
    let statuses = statuses.into_iter().collect::<Vec<_>>().join(",");
    let kinds: BTreeSet<&str> = query.kind.iter().map(|kind| kind.as_str()).collect();
    let kinds = kinds.into_iter().collect::<Vec<_>>().join(",");
    let expanded: BTreeSet<String> = query
        .expanded
        .iter()
        .map(|id| id.as_uuid().to_string())
        .collect();
    let expanded = expanded.into_iter().collect::<Vec<_>>().join(",");
    let priority = query
        .priority
        .map_or_else(String::new, |value| value.to_string());
    let q = query.q.as_deref().map_or("", str::trim);
    let team = query
        .team_id
        .map_or_else(String::new, |id| id.as_uuid().to_string());
    format!(
        "board:v1:project={project_id}:tab={tab}:status={statuses}:kind={kinds}:\
         priority={priority}:team={team}:q={q}:expanded={expanded}:include_cancelled={}",
        query.include_cancelled
    )
}

fn children_scope(project_id: Uuid, task_id: Uuid) -> String {
    format!("task_children:v1:project={project_id}:task={task_id}")
}

fn cursor_from_position(position: CursorPosition) -> atrium_core::board::BoardCursor {
    atrium_core::board::BoardCursor {
        created_at_ms: position.key,
        id: atrium_core::TaskId::new(position.id),
    }
}

fn board_task_from_record(record: TaskRecord) -> ApiResult<atrium_core::board::BoardTask> {
    let created_at = timestamp_from_datetime(record.created_at)?;
    let updated_at = timestamp_from_datetime(record.updated_at)?;
    Ok(atrium_core::board::BoardTask {
        id: atrium_core::TaskId::from(record.id),
        parent_id: record.parent_id.map(atrium_core::TaskId::from),
        title: record.title,
        description: record.description,
        status: record.status,
        kind: record.kind,
        priority: record.priority,
        needs_attention_reason: record.needs_attention_reason,
        created_at_ms: created_at.unix_millis(),
        updated_at_ms: updated_at.unix_millis(),
        revision: record.revision,
    })
}

fn board_child_from_record(record: TaskRecord) -> ApiResult<atrium_core::board::BoardChild> {
    let created_at = timestamp_from_datetime(record.created_at)?;
    let updated_at = timestamp_from_datetime(record.updated_at)?;
    Ok(atrium_core::board::BoardChild {
        id: atrium_core::TaskId::from(record.id),
        parent_id: record.parent_id.map(atrium_core::TaskId::from),
        title: record.title,
        kind: record.kind,
        priority: record.priority,
        status: record.status,
        needs_attention: atrium_core::board::task_needs_attention(
            record.status,
            record.needs_attention_reason.as_deref(),
        ),
        needs_attention_reason: record.needs_attention_reason,
        revision: record.revision,
        created_at_ms: created_at.unix_millis(),
        updated_at_ms: updated_at.unix_millis(),
    })
}

fn timestamp_from_ms(millis: i64) -> ApiResult<Timestamp> {
    Timestamp::from_unix_millis(millis)
        .map_err(|_| internal_error("board timestamp is out of range", &millis))
}

fn board_card_view(
    card: atrium_core::board::BoardCard,
    submissions: &HashMap<Uuid, CardDetails>,
) -> ApiResult<BoardCardView> {
    let submission = &submissions[&card.id.as_uuid()];
    let children = card
        .children
        .into_iter()
        .map(|child| board_child_view(child, submissions))
        .collect::<ApiResult<Vec<_>>>()?;
    let description = (!card.description.is_empty()).then_some(card.description);
    Ok(BoardCardView {
        id: TaskId::from_uuid(card.id.as_uuid()),
        pending_dependency_count: submission.pending_dependency_count,
        created_by_name: submission.created_by_name.clone(),
        pending_approver_id: submission.pending_approver_id,
        title: card.title,
        description,
        kind: card.kind.into(),
        priority: card.priority,
        status: card.status.into(),
        derived_status: card.derived_status.map(Into::into),
        tab: card.tab.into(),
        needs_attention: card.needs_attention,
        needs_attention_reason: card.needs_attention_reason,
        is_goal: card.is_goal,
        child_count: card.child_count,
        open_child_count: card.open_child_count,
        closed_child_count: card.closed_child_count,
        active_child_count: card.active_child_count,
        attention_child_count: card.attention_child_count,
        expanded: card.expanded,
        children,
        revision: card.revision,
        created_at: timestamp_from_ms(card.created_at_ms)?,
        updated_at: timestamp_from_ms(card.updated_at_ms)?,
    })
}

fn board_child_view(
    child: atrium_core::board::BoardChild,
    submissions: &HashMap<Uuid, CardDetails>,
) -> ApiResult<BoardChildView> {
    let submission = &submissions[&child.id.as_uuid()];
    Ok(BoardChildView {
        id: TaskId::from_uuid(child.id.as_uuid()),
        pending_dependency_count: submission.pending_dependency_count,
        created_by_name: submission.created_by_name.clone(),
        pending_approver_id: submission.pending_approver_id,
        parent_id: child.parent_id.map(|id| TaskId::from_uuid(id.as_uuid())),
        title: child.title,
        kind: child.kind.into(),
        priority: child.priority,
        status: child.status.into(),
        needs_attention: child.needs_attention,
        needs_attention_reason: child.needs_attention_reason,
        revision: child.revision,
        created_at: timestamp_from_ms(child.created_at_ms)?,
        updated_at: timestamp_from_ms(child.updated_at_ms)?,
    })
}
