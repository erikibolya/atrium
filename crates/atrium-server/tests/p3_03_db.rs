//! P3-03 real-Postgres board read-model tests: tree projection, consistent snapshot under
//! concurrent task/child updates (explicit transactions/locks, no sleeps), split-shaped tree,
//! pure/SQL parity, pagination without gaps and project isolation.

#![allow(
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::similar_names,
    clippy::too_many_arguments,
    clippy::too_many_lines
)]

mod p2_07_support;
mod support;

use std::time::Duration;

use atrium_contracts::board::BoardQuery;
use atrium_contracts::common::DEFAULT_PAGE_LIMIT;
use atrium_contracts::time::Timestamp;
use atrium_server::board::load_board_snapshot;
use atrium_server::error::ErrorCode;
use atrium_server::queue::{CreateTaskInput, QueueActor, QueueService};
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use uuid::Uuid;

use p2_07_support::{seed_account, seed_project};
use support::db::migrated_test_db_or_skip;

const SERVER_TIME: &str = "2026-12-15T12:35:56.789Z";

fn fixed_uuid(n: u128) -> Uuid {
    Uuid::from_u128(0x0193_b7a2_5c1e_7f30_9a44_2b8f_1c6d_0000 + n)
}

fn ts() -> Timestamp {
    Timestamp::parse(SERVER_TIME).expect("timestamp")
}

fn datetime(ms: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).expect("datetime")
}

async fn insert_task(
    pool: &PgPool,
    project_id: Uuid,
    id: Uuid,
    parent_id: Option<Uuid>,
    title: &str,
    description: &str,
    status: &str,
    kind: &str,
    priority: i32,
    created_at_ms: i64,
    attention: Option<&str>,
) {
    let timestamp = datetime(created_at_ms);
    sqlx::query(
        "INSERT INTO tasks (id, project_id, parent_id, title, description, kind, status, priority, \
         needs_attention_reason, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10)",
    )
    .bind(id)
    .bind(project_id)
    .bind(parent_id)
    .bind(title)
    .bind(description)
    .bind(kind)
    .bind(status)
    .bind(priority)
    .bind(attention)
    .bind(timestamp)
    .execute(pool)
    .await
    .expect("insert board task");
}

async fn insert_event<'a>(
    connection: impl sqlx::PgExecutor<'a>,
    project_id: Uuid,
    task_id: Uuid,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO events (event_id, type, project_id, task_id, actor_type, actor_id, \
         resource_kind, resource_id, payload) \
         VALUES ($1, 'task.updated', $2, $3, 'system', 'system', 'task', $4, '{}'::jsonb) \
         RETURNING seq",
    )
    .bind(Uuid::now_v7())
    .bind(project_id)
    .bind(task_id)
    .bind(task_id.to_string())
    .fetch_one(connection)
    .await
    .expect("insert event")
}

async fn core_tasks_from_db(pool: &PgPool, project_id: Uuid) -> Vec<atrium_core::board::BoardTask> {
    let rows = sqlx::query(
        "SELECT id, parent_id, title, description, status, kind, priority, \
         needs_attention_reason, revision, created_at, updated_at \
         FROM tasks WHERE project_id = $1 AND kind <> 'design_study' ORDER BY id ASC",
    )
    .bind(project_id)
    .fetch_all(pool)
    .await
    .expect("select tasks");
    rows.iter()
        .map(|row| {
            let status_raw: String = row.get("status");
            let kind_raw: String = row.get("kind");
            let created: OffsetDateTime = row.get("created_at");
            let updated: OffsetDateTime = row.get("updated_at");
            let millis = |value: OffsetDateTime| {
                i64::try_from(value.unix_timestamp_nanos() / 1_000_000).expect("millis")
            };
            atrium_core::board::BoardTask {
                id: atrium_core::TaskId::from(row.get::<Uuid, _>("id")),
                parent_id: row
                    .get::<Option<Uuid>, _>("parent_id")
                    .map(atrium_core::TaskId::from),
                title: row.get("title"),
                description: row.get("description"),
                status: atrium_server::queue::parse_task_status(&status_raw).expect("status"),
                kind: atrium_server::queue::parse_task_kind(&kind_raw).expect("kind"),
                priority: row.get("priority"),
                needs_attention_reason: row.get("needs_attention_reason"),
                created_at_ms: millis(created),
                updated_at_ms: millis(updated),
                revision: u64::try_from(row.get::<i64, _>("revision")).expect("revision"),
            }
        })
        .collect()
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

fn assert_matches_pure(
    view: &atrium_contracts::board::BoardSnapshotView,
    pure: &atrium_core::board::BoardProjection,
) {
    assert_eq!(view.total_count, pure.total_count);
    assert_eq!(view.counts.backlog, pure.tab_counts.backlog);
    assert_eq!(view.counts.queued, pure.tab_counts.queued);
    assert_eq!(view.counts.in_progress, pure.tab_counts.in_progress);
    assert_eq!(view.counts.failed, pure.tab_counts.failed);
    assert_eq!(view.counts.done, pure.tab_counts.done);
    assert_eq!(view.counts.cancelled, pure.tab_counts.cancelled);
    assert_eq!(view.counts.total, pure.tab_counts.total);
    assert_eq!(view.items.len(), pure.cards.len());
    for (item, card) in view.items.iter().zip(pure.cards.iter()) {
        assert_eq!(
            item.id,
            atrium_contracts::TaskId::from_uuid(card.id.as_uuid())
        );
        assert_eq!(item.tab, card.tab.into());
        assert_eq!(item.status, card.status.into());
        assert_eq!(item.is_goal, card.is_goal);
        assert_eq!(item.child_count, card.child_count);
        assert_eq!(item.open_child_count, card.open_child_count);
        assert_eq!(item.closed_child_count, card.closed_child_count);
        assert_eq!(item.active_child_count, card.active_child_count);
        assert_eq!(item.attention_child_count, card.attention_child_count);
        assert_eq!(item.expanded, card.expanded);
        assert_eq!(item.needs_attention, card.needs_attention);
        assert_eq!(
            item.children
                .iter()
                .map(|c| c.id.as_uuid())
                .collect::<Vec<_>>(),
            card.children
                .iter()
                .map(|c| c.id.as_uuid())
                .collect::<Vec<_>>()
        );
    }
}

#[tokio::test]
async fn board_tree_projection_expand_search_filters_and_isolation() {
    let Some(db) =
        migrated_test_db_or_skip("board_tree_projection_expand_search_filters_and_isolation").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "board-db-owner@example.test", "owner").await;
    let project = seed_project(&pool, "board-db-a", owner).await;
    let other_project = seed_project(&pool, "board-db-b", owner).await;

    let goal = fixed_uuid(100);
    let child_running = fixed_uuid(101);
    let child_blocked = fixed_uuid(102);
    let child_done = fixed_uuid(103);
    let grandchild = fixed_uuid(104);
    let queued_backlog = fixed_uuid(110);
    let queued_ready = fixed_uuid(111);
    let cancelled = fixed_uuid(112);

    insert_task(
        &pool,
        project,
        goal,
        None,
        "Goal unrelated",
        "",
        "backlog",
        "implementation",
        7,
        1_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        child_blocked,
        Some(goal),
        "Blocked step",
        "",
        "blocked",
        "implementation",
        0,
        2_000,
        Some("Retry budget exhausted."),
    )
    .await;
    insert_task(
        &pool,
        project,
        child_done,
        Some(goal),
        "Checkout done step",
        "",
        "done",
        "audit",
        0,
        3_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        child_running,
        Some(goal),
        "Checkout running step",
        "",
        "running",
        "implementation",
        4,
        4_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        grandchild,
        Some(child_blocked),
        "Nested ready step",
        "",
        "ready",
        "implementation",
        0,
        4_500,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        queued_backlog,
        None,
        "Second task",
        "contains Widget",
        "backlog",
        "implementation",
        1,
        5_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        queued_ready,
        None,
        "First task",
        "CHECKOUT description",
        "ready",
        "implementation",
        2,
        6_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        cancelled,
        None,
        "Cancelled task",
        "checkout cancelled",
        "cancelled",
        "implementation",
        0,
        7_000,
        None,
    )
    .await;
    let other_task = fixed_uuid(900);
    insert_task(
        &pool,
        other_project,
        other_task,
        None,
        "Checkout other project",
        "",
        "ready",
        "implementation",
        0,
        8_000,
        None,
    )
    .await;
    let seq = insert_event(&pool, project, goal).await;

    // Default projection: only top-level cards; children nested only when expanded.
    let mut query = BoardQuery::default();
    query.expanded = vec![atrium_contracts::ids::TaskId::from_uuid(goal)];
    let view = load_board_snapshot(&pool, project, &query, ts())
        .await
        .expect("board snapshot");
    assert_eq!(
        view.project_id,
        atrium_contracts::ids::ProjectId::from_uuid(project)
    );
    assert_eq!(view.revision, u64::try_from(seq).unwrap());
    assert_eq!(view.as_of_seq, u64::try_from(seq).unwrap());
    assert_eq!(view.total_count, 3);
    assert_eq!(view.counts.backlog, 1);
    assert_eq!(view.counts.queued, 1);
    assert_eq!(view.counts.in_progress, 1);
    assert_eq!(view.counts.cancelled, 0);
    assert_eq!(view.items.len(), 3);
    let ids: Vec<Uuid> = view.items.iter().map(|card| card.id.as_uuid()).collect();
    assert_eq!(ids, vec![queued_ready, queued_backlog, goal]);
    assert!(!ids.contains(&child_running));
    assert!(!ids.contains(&other_task));
    let goal_card = view
        .items
        .iter()
        .find(|card| card.id.as_uuid() == goal)
        .expect("goal card");
    assert!(goal_card.is_goal);
    assert!(goal_card.expanded);
    assert_eq!(goal_card.tab, atrium_contracts::board::BoardTab::InProgress);
    assert_eq!(
        goal_card.derived_status,
        Some(atrium_contracts::domain::TaskStatus::Backlog)
    );
    assert_eq!(goal_card.child_count, 4);
    assert_eq!(goal_card.open_child_count, 3);
    assert_eq!(goal_card.closed_child_count, 1);
    assert_eq!(goal_card.active_child_count, 1);
    assert_eq!(goal_card.attention_child_count, 1);
    let child_ids: Vec<Uuid> = goal_card
        .children
        .iter()
        .map(|child| child.id.as_uuid())
        .collect();
    assert_eq!(
        child_ids,
        vec![child_blocked, child_done, child_running, grandchild]
    );
    assert!(goal_card.children[0].needs_attention);
    assert_eq!(
        goal_card.children[0].needs_attention_reason.as_deref(),
        Some("Retry budget exhausted.")
    );
    assert!(!goal_card.children[2].needs_attention);

    // Collapsed projection hides children but keeps counts.
    let collapsed = load_board_snapshot(&pool, project, &BoardQuery::default(), ts())
        .await
        .expect("collapsed");
    let goal_collapsed = collapsed
        .items
        .iter()
        .find(|card| card.id.as_uuid() == goal)
        .expect("goal");
    assert!(!goal_collapsed.expanded);
    assert!(goal_collapsed.children.is_empty());
    assert_eq!(goal_collapsed.child_count, 4);

    // Include-cancelled tab exposes the cancelled leaf only when explicitly requested.
    let mut cancelled_query = BoardQuery {
        include_cancelled: true,
        tab: Some(atrium_contracts::board::BoardTab::Cancelled),
        ..BoardQuery::default()
    };
    let cancelled_view = load_board_snapshot(&pool, project, &cancelled_query, ts())
        .await
        .expect("cancelled");
    assert_eq!(cancelled_view.items.len(), 1);
    assert_eq!(cancelled_view.items[0].id.as_uuid(), cancelled);
    assert_eq!(cancelled_view.counts.cancelled, 1);
    assert_eq!(cancelled_view.total_count, 4);
    cancelled_query.include_cancelled = false;
    let hidden_cancelled = load_board_snapshot(&pool, project, &cancelled_query, ts())
        .await
        .expect("hidden");
    assert!(hidden_cancelled.items.is_empty());
    assert_eq!(hidden_cancelled.counts.cancelled, 0);

    // Literal case-insensitive search surfaces the parent via matching children and filters
    // expanded children to matches when the root itself does not match.
    let mut search = BoardQuery::default();
    search.q = Some("  checkout ".to_owned());
    search.expanded = vec![atrium_contracts::ids::TaskId::from_uuid(goal)];
    let searched = load_board_snapshot(&pool, project, &search, ts())
        .await
        .expect("search");
    assert_eq!(searched.total_count, 2);
    assert_eq!(searched.counts.queued, 1);
    assert_eq!(searched.counts.in_progress, 1);
    let search_ids: Vec<Uuid> = searched
        .items
        .iter()
        .map(|card| card.id.as_uuid())
        .collect();
    assert_eq!(search_ids, vec![queued_ready, goal]);
    let goal_searched = searched
        .items
        .iter()
        .find(|card| card.id.as_uuid() == goal)
        .expect("goal");
    let searched_children: Vec<Uuid> = goal_searched
        .children
        .iter()
        .map(|child| child.id.as_uuid())
        .collect();
    assert_eq!(searched_children, vec![child_done, child_running]);
    assert_eq!(goal_searched.child_count, 4);

    let mut percent = BoardQuery::default();
    percent.q = Some("100%".to_owned());
    let none = load_board_snapshot(&pool, project, &percent, ts())
        .await
        .expect("literal");
    assert_eq!(none.total_count, 0);

    let mut status_filter = BoardQuery::default();
    status_filter.status = vec![atrium_contracts::domain::TaskStatus::Blocked];
    let blocked = load_board_snapshot(&pool, project, &status_filter, ts())
        .await
        .expect("blocked filter");
    assert!(blocked.items.is_empty());
    let mut child_search = BoardQuery::default();
    child_search.status = vec![atrium_contracts::domain::TaskStatus::Backlog];
    let backlogs = load_board_snapshot(&pool, project, &child_search, ts())
        .await
        .expect("backlog filter");
    let backlog_ids: Vec<Uuid> = backlogs
        .items
        .iter()
        .map(|card| card.id.as_uuid())
        .collect();
    assert_eq!(backlog_ids, vec![queued_backlog, goal]);

    let mut kind_filter = BoardQuery::default();
    kind_filter.kind = vec![atrium_contracts::domain::TaskKind::Implementation];
    kind_filter.priority = Some(2);
    let priority = load_board_snapshot(&pool, project, &kind_filter, ts())
        .await
        .expect("priority filter");
    assert_eq!(priority.items.len(), 1);
    assert_eq!(priority.items[0].id.as_uuid(), queued_ready);

    // Project isolation at the query level.
    let other_view = load_board_snapshot(&pool, other_project, &BoardQuery::default(), ts())
        .await
        .expect("other");
    assert_eq!(other_view.items.len(), 1);
    assert_eq!(other_view.items[0].id.as_uuid(), other_task);
    assert_eq!(other_view.total_count, 1);
    let other_goal_view = load_board_snapshot(&pool, other_project, &search, ts())
        .await
        .expect("other search");
    assert_eq!(other_goal_view.items.len(), 1);
    assert_eq!(other_goal_view.items[0].id.as_uuid(), other_task);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn board_snapshot_is_consistent_under_concurrent_child_update() {
    let Some(db) =
        migrated_test_db_or_skip("board_snapshot_is_consistent_under_concurrent_child_update")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "board-concurrency@example.test", "owner").await;
    let project = seed_project(&pool, "board-concurrency", owner).await;
    let goal = fixed_uuid(200);
    let child = fixed_uuid(201);
    insert_task(
        &pool,
        project,
        goal,
        None,
        "Concurrency goal",
        "",
        "backlog",
        "implementation",
        0,
        1_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        child,
        Some(goal),
        "Concurrency child",
        "",
        "ready",
        "implementation",
        0,
        2_000,
        None,
    )
    .await;
    let initial_seq = insert_event(&pool, project, goal).await;

    let before = load_board_snapshot(&pool, project, &BoardQuery::default(), ts())
        .await
        .expect("before");
    assert_eq!(before.counts.queued, 1);
    assert_eq!(before.counts.in_progress, 0);
    assert_eq!(before.total_count, 1);
    assert_eq!(
        before.items[0].tab,
        atrium_contracts::board::BoardTab::Queued
    );
    assert_eq!(before.as_of_seq, u64::try_from(initial_seq).unwrap());

    // Hold an exclusive lock on events so the board query (which sets a repeatable-read snapshot
    // when it reads tasks) blocks on the project max(seq) query. Observe the actual lock
    // dependency independently of SQL aliases and transaction-cached activity statistics.
    let mut lock_conn = pool.begin().await.expect("begin lock");
    sqlx::query("LOCK TABLE events IN ACCESS EXCLUSIVE MODE")
        .execute(lock_conn.as_mut())
        .await
        .expect("lock events");

    let service_pool = pool.clone();
    let query = BoardQuery::default();
    let handle =
        tokio::spawn(
            async move { load_board_snapshot(&service_pool, project, &query, ts()).await },
        );

    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_locks \
                 WHERE locktype = 'relation' AND relation = 'events'::regclass \
                   AND NOT granted AND mode = 'AccessShareLock' \
                   AND pg_backend_pid() = ANY(pg_blocking_pids(pid)))",
            )
            .fetch_one(lock_conn.as_mut())
            .await
            .expect("observe lock wait");
            if waiting {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("board query must reach the locked events query");

    // Commit the child and event together before releasing the reader. A read-committed
    // implementation would now mix the old card with the new event sequence.
    sqlx::query("UPDATE tasks SET status = 'running', revision = revision + 1, updated_at = now() WHERE id = $1")
        .bind(child)
        .execute(lock_conn.as_mut())
        .await
        .expect("update child status");

    let new_seq = insert_event(lock_conn.as_mut(), project, child).await;
    lock_conn
        .commit()
        .await
        .expect("commit update and release events lock");
    assert!(new_seq > initial_seq);

    let during = handle
        .await
        .expect("board task join")
        .expect("board snapshot");
    // Snapshot established before the concurrent commit must show old cards AND old counts.
    assert_eq!(during.counts.queued, 1);
    assert_eq!(during.counts.in_progress, 0);
    assert_eq!(during.total_count, 1);
    assert_eq!(during.items.len(), 1);
    assert_eq!(
        during.items[0].tab,
        atrium_contracts::board::BoardTab::Queued
    );
    assert_eq!(during.as_of_seq, u64::try_from(initial_seq).unwrap());
    assert_eq!(during.revision, during.as_of_seq);

    // A fresh snapshot sees the new state and the new project stream head consistently.
    let after = load_board_snapshot(&pool, project, &BoardQuery::default(), ts())
        .await
        .expect("after");
    assert_eq!(after.counts.queued, 0);
    assert_eq!(after.counts.in_progress, 1);
    assert_eq!(after.total_count, 1);
    assert_eq!(after.items.len(), 1);
    assert_eq!(
        after.items[0].tab,
        atrium_contracts::board::BoardTab::InProgress
    );
    assert_eq!(after.as_of_seq, u64::try_from(new_seq).unwrap());
    assert_eq!(after.revision, after.as_of_seq);

    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn split_shaped_tree_projects_through_queue_service() {
    let Some(db) =
        migrated_test_db_or_skip("split_shaped_tree_projects_through_queue_service").await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "board-split@example.test", "owner").await;
    let project = seed_project(&pool, "board-split", owner).await;
    let service = QueueService::new(pool.clone());
    let now = OffsetDateTime::now_utc();
    let parent = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: None,
            title: "Split goal".to_owned(),
            description: Some("Goal created before split children".to_owned()),
            kind: atrium_core::TaskKind::Implementation,
            priority: 3,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create parent goal");
    let first = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: Some(parent.id),
            title: "Split child one".to_owned(),
            description: None,
            kind: atrium_core::TaskKind::Implementation,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create child one");
    let second = service
        .create_task(&CreateTaskInput {
            required_capabilities: Vec::new(),
            team_id: None,
            project_id: project,
            parent_id: Some(parent.id),
            title: "Split child two".to_owned(),
            description: None,
            kind: atrium_core::TaskKind::Audit,
            priority: 0,
            role_key: None,
            acceptance_criteria: None,
            retry_guidance: None,
            actor: QueueActor::User(owner),
            now,
        })
        .await
        .expect("create child two");
    let mut query = BoardQuery::default();
    query.expanded = vec![atrium_contracts::ids::TaskId::from_uuid(parent.id)];
    let view = load_board_snapshot(&pool, project, &query, ts())
        .await
        .expect("board");
    assert_eq!(
        view.total_count, 1,
        "children never own top-level tabs/counts"
    );
    assert_eq!(view.items.len(), 1);
    let card = &view.items[0];
    assert_eq!(card.id.as_uuid(), parent.id);
    assert!(card.is_goal);
    assert!(card.expanded);
    assert_eq!(card.tab, atrium_contracts::board::BoardTab::Backlog);
    assert_eq!(
        card.derived_status,
        Some(atrium_contracts::domain::TaskStatus::Backlog)
    );
    assert_eq!(card.child_count, 2);
    let children: Vec<Uuid> = card
        .children
        .iter()
        .map(|child| child.id.as_uuid())
        .collect();
    assert_eq!(children, vec![first.id, second.id]);

    // Moving a child active keeps the parent goal in In progress.
    sqlx::query("UPDATE tasks SET status = 'running' WHERE id = $1")
        .bind(first.id)
        .execute(&pool)
        .await
        .expect("mark child running");
    let view = load_board_snapshot(&pool, project, &query, ts())
        .await
        .expect("board active");
    assert_eq!(view.total_count, 1);
    assert_eq!(view.counts.in_progress, 1);
    assert_eq!(view.counts.queued, 0);
    assert_eq!(
        view.items[0].tab,
        atrium_contracts::board::BoardTab::InProgress
    );
    assert_eq!(view.items[0].active_child_count, 1);

    // Closing both children without an accepted parent cannot project Done.
    sqlx::query("UPDATE tasks SET status = 'done' WHERE id = ANY($1)")
        .bind(vec![first.id, second.id])
        .execute(&pool)
        .await
        .expect("complete children");
    let view = load_board_snapshot(&pool, project, &query, ts())
        .await
        .expect("board done");
    assert_eq!(view.total_count, 1);
    assert_eq!(view.counts.done, 0);
    assert_eq!(view.items[0].tab, atrium_contracts::board::BoardTab::Failed);
    assert_eq!(
        view.items[0].derived_status,
        Some(atrium_contracts::domain::TaskStatus::Blocked)
    );
    db.cleanup().await.expect("cleanup");
}

#[tokio::test]
async fn board_filters_match_pure_projection_and_paginate_without_gaps() {
    let Some(db) =
        migrated_test_db_or_skip("board_filters_match_pure_projection_and_paginate_without_gaps")
            .await
    else {
        return;
    };
    let pool = db.pool().clone();
    let owner = seed_account(&pool, "board-parity@example.test", "owner").await;
    let project = seed_project(&pool, "board-parity", owner).await;
    let other_project = seed_project(&pool, "board-parity-other", owner).await;

    let goal = fixed_uuid(300);
    let child_a = fixed_uuid(301);
    let child_b = fixed_uuid(302);
    let leaf_ids = [
        fixed_uuid(310),
        fixed_uuid(311),
        fixed_uuid(312),
        fixed_uuid(313),
        fixed_uuid(314),
        fixed_uuid(315),
        fixed_uuid(316),
    ];
    insert_task(
        &pool,
        project,
        goal,
        None,
        "Goal 100% done_now",
        "goal desc",
        "backlog",
        "implementation",
        6,
        5_000,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        child_a,
        Some(goal),
        "child checkout",
        "",
        "running",
        "implementation",
        0,
        5_100,
        None,
    )
    .await;
    insert_task(
        &pool,
        project,
        child_b,
        Some(goal),
        "child other",
        "100% done_now",
        "done",
        "audit",
        0,
        5_200,
        None,
    )
    .await;
    let titles = [
        ("CHECKOUT 100% done_now", "literal"),
        ("Checkout second", "Checkout description"),
        ("plain one", "hidden_CHECKOUT_word"),
        ("blocked task", "blocked desc"),
        ("cancelled task", "checkout cancelled"),
        ("done task", "done desc"),
        ("ready task", "ready desc"),
    ];
    let statuses = [
        "ready",
        "backlog",
        "blocked",
        "cancelled",
        "done",
        "ready",
        "backlog",
    ];
    let kinds = [
        "implementation",
        "audit",
        "implementation",
        "visual_task",
        "implementation",
        "audit",
        "design_study",
    ];
    let priorities = [5, 5, 5, 0, 0, 0, -1];
    for (index, id) in leaf_ids.iter().enumerate() {
        let base_created = 4_000 - i64::try_from(index).unwrap() * 500;
        // Two tasks share timestamp 3_000 to exercise the id tie-breaker.
        let created = if index == 0 || index == 1 {
            3_000
        } else {
            base_created
        };
        insert_task(
            &pool,
            project,
            *id,
            None,
            titles[index].0,
            titles[index].1,
            statuses[index],
            kinds[index],
            priorities[index],
            created,
            if statuses[index] == "blocked" {
                Some("Needs a human.")
            } else {
                None
            },
        )
        .await;
    }
    let other_task = fixed_uuid(399);
    insert_task(
        &pool,
        other_project,
        other_task,
        None,
        "CHECKOUT other",
        "",
        "ready",
        "implementation",
        0,
        9_000,
        None,
    )
    .await;

    let mut cases = Vec::new();
    let mut default = BoardQuery::default();
    default.expanded = vec![atrium_contracts::ids::TaskId::from_uuid(goal)];
    cases.push(default);
    cases.push(BoardQuery {
        q: Some("  checkout ".to_owned()),
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        q: Some("%".to_owned()),
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        q: Some("_".to_owned()),
        include_cancelled: true,
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        status: vec![atrium_contracts::domain::TaskStatus::Ready],
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        kind: vec![atrium_contracts::domain::TaskKind::Audit],
        include_cancelled: true,
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        priority: Some(5),
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        tab: Some(atrium_contracts::board::BoardTab::Cancelled),
        include_cancelled: true,
        ..BoardQuery::default()
    });
    cases.push(BoardQuery {
        priority: Some(5),
        q: Some("checkout".to_owned()),
        expanded: vec![atrium_contracts::ids::TaskId::from_uuid(goal)],
        ..BoardQuery::default()
    });

    for query in &cases {
        let view = load_board_snapshot(&pool, project, query, ts())
            .await
            .expect("snapshot");
        let tasks = core_tasks_from_db(&pool, project).await;
        let meta = atrium_core::board::BoardSnapshotMeta {
            project_id: atrium_core::ProjectId::from(project),
            revision: view.revision,
            as_of_seq: view.as_of_seq,
        };
        let pure = atrium_core::board::project_board(&tasks, &core_query(query), meta);
        assert_matches_pure(&view, &pure);
        assert!(view.counts.is_consistent());
        assert_eq!(view.total_count, view.counts.total);
        if let Some(tab) = query.tab {
            assert_eq!(
                u32::try_from(view.items.len()).unwrap(),
                view.counts.count(tab)
            );
            assert!(view.items.iter().all(|card| card.tab == tab));
        }
    }

    // Cursor pagination across pages with limit 2: no duplicates, no gaps, stable counts.
    let full = load_board_snapshot(&pool, project, &BoardQuery::default(), ts())
        .await
        .expect("full");
    assert!(full.items.len() >= 6);
    let full_ids: Vec<Uuid> = full.items.iter().map(|card| card.id.as_uuid()).collect();
    let mut collected = Vec::new();
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let query = BoardQuery {
            limit: Some(2),
            cursor: cursor.clone(),
            ..BoardQuery::default()
        };
        let page = load_board_snapshot(&pool, project, &query, ts())
            .await
            .expect("page");
        assert_eq!(page.counts, full.counts);
        assert_eq!(page.total_count, full.total_count);
        assert!(page.items.len() <= 2);
        assert_eq!(page.has_more, page.next_cursor.is_some());
        for card in &page.items {
            assert!(!collected.contains(&card.id.as_uuid()), "duplicate card");
            collected.push(card.id.as_uuid());
        }
        pages += 1;
        if !page.has_more {
            break;
        }
        cursor = page.next_cursor;
        assert!(pages < 10);
    }
    assert_eq!(collected, full_ids);
    assert_eq!(pages, full.items.len().div_ceil(2));

    // Cursor reuse with different filters is rejected as invalid_cursor.
    let first_page = load_board_snapshot(
        &pool,
        project,
        &BoardQuery {
            limit: Some(1),
            ..BoardQuery::default()
        },
        ts(),
    )
    .await
    .expect("first page");
    let cursor = first_page.next_cursor.expect("next cursor");
    let mismatched = load_board_snapshot(
        &pool,
        project,
        &BoardQuery {
            limit: Some(1),
            cursor: Some(cursor),
            tab: Some(atrium_contracts::board::BoardTab::Done),
            ..BoardQuery::default()
        },
        ts(),
    )
    .await
    .expect_err("cursor filter mismatch");
    assert_eq!(mismatched.code(), ErrorCode::InvalidCursor);
    let malformed = load_board_snapshot(
        &pool,
        project,
        &BoardQuery {
            cursor: Some("not-a-cursor".to_owned()),
            ..BoardQuery::default()
        },
        ts(),
    )
    .await
    .expect_err("malformed cursor");
    assert_eq!(malformed.code(), ErrorCode::InvalidCursor);

    // Default limit applies without cursor.
    let default_limit = load_board_snapshot(&pool, project, &BoardQuery::default(), ts())
        .await
        .expect("default limit");
    assert!(default_limit.items.len() <= DEFAULT_PAGE_LIMIT as usize);
    db.cleanup().await.expect("cleanup");
}
